//! Pure crypto + file helpers of the PopBro vault. No Tauri types in here, so
//! this file can be unit-tested on any host (see the tests at the bottom).
//!
//! Choices:
//! * KDF: Argon2id (m = 64 MiB, t = 3, p = 1), 16-byte random salt, 32-byte key.
//!   Parameters are stored in vault.json so they can be raised later.
//! * AEAD: AES-256-GCM. Every Windows x64 CPU PopBro targets has AES-NI +
//!   CLMUL, so GCM is the fastest option for multi-hundred-MB profile archives,
//!   and it is constant-time there. Its 96-bit nonce is the usual worry; we never
//!   pick nonces at random per chunk: each encrypted file gets a fresh random
//!   64-bit prefix and chunks use prefix || u32 counter, so nonces never repeat
//!   inside a file and the cross-file collision bound (2^32 encryptions under
//!   one key) is far beyond what a browser vault does. Password changes rotate
//!   the key anyway.
//! * Streaming format (own STREAM-style construction, cf. Hoang/Reyhanitabar/
//!   Rogaway/Vizár "online AE"):
//!   ```text
//!   header : MAGIC (8) || nonce prefix (8)
//!   chunk i: u32 BE (bit31 = final flag, bits0..30 = ciphertext length) || ct
//!   nonce_i = prefix || i (u32 BE)
//!   aad_i   = MAGIC || i (u32 BE) || final flag (u8)
//!   ```
//!   Reordering/dropping chunks breaks the counter in nonce+AAD, cutting off the
//!   end is detected because the final flag is authenticated and required, and
//!   data after the final chunk is rejected.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub type Key = Zeroizing<[u8; 32]>;

pub const CHUNK_SIZE: usize = 1024 * 1024;
const TAG_LEN: usize = 16;
const MAGIC: &[u8; 8] = b"PBENC\x00\x01\x00";
const FINAL_BIT: u32 = 1 << 31;
const VERIFIER_PLAINTEXT: &[u8] = b"PopBro vault verifier v1";

pub const DEFAULT_M_COST: u32 = 65536; // KiB = 64 MiB
pub const DEFAULT_T_COST: u32 = 3;
pub const DEFAULT_P_COST: u32 = 1;

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    OsRng.fill_bytes(&mut b);
    b
}

/* ------------------------------------------------------------------ KDF */

pub fn derive_key(password: &str, salt: &[u8], m: u32, t: u32, p: u32) -> Result<Key, String> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(m, t, p, Some(32)).map_err(|e| e.to_string())?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|e| e.to_string())?;
    Ok(key)
}

/// Contents of vault.json. Nothing in here is secret.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct VaultFile {
    pub version: u32,
    pub kdf: String,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    /// base64, 16 random bytes
    pub salt: String,
    /// base64(nonce(12) || AES-256-GCM(key, VERIFIER_PLAINTEXT))
    pub verifier: String,
}

impl VaultFile {
    /// New vault (fresh salt) for `password`, with explicit KDF cost.
    pub fn create_with(password: &str, m: u32, t: u32, p: u32) -> Result<(Self, Key), String> {
        let salt: [u8; 16] = random();
        let key = derive_key(password, &salt, m, t, p)?;
        let vf = VaultFile {
            version: 1,
            kdf: "argon2id".into(),
            m_cost: m,
            t_cost: t,
            p_cost: p,
            salt: B64.encode(salt),
            verifier: make_verifier(&key)?,
        };
        Ok((vf, key))
    }

    pub fn create(password: &str) -> Result<(Self, Key), String> {
        Self::create_with(password, DEFAULT_M_COST, DEFAULT_T_COST, DEFAULT_P_COST)
    }

    /// Derive the key and check it against the verifier. `None` = wrong password.
    pub fn open(&self, password: &str) -> Result<Option<Key>, String> {
        if self.kdf != "argon2id" || self.version != 1 {
            return Err("Unbekanntes Tresor-Format".into());
        }
        let salt = B64.decode(&self.salt).map_err(|e| e.to_string())?;
        let key = derive_key(password, &salt, self.m_cost, self.t_cost, self.p_cost)?;
        Ok(check_verifier(&key, &self.verifier).then_some(key))
    }
}

impl VaultFile {
    /// True if `key` is this vault's key.
    pub fn verifier_matches(&self, key: &Key) -> bool {
        check_verifier(key, &self.verifier)
    }
}

pub fn make_verifier(key: &Key) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key.as_ref()).map_err(|e| e.to_string())?;
    let nonce: [u8; 12] = random();
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), VERIFIER_PLAINTEXT)
        .map_err(|e| e.to_string())?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(B64.encode(out))
}

pub fn check_verifier(key: &Key, verifier: &str) -> bool {
    let Ok(raw) = B64.decode(verifier) else { return false };
    if raw.len() < 12 + TAG_LEN {
        return false;
    }
    let Ok(cipher) = Aes256Gcm::new_from_slice(key.as_ref()) else { return false };
    match cipher.decrypt(Nonce::from_slice(&raw[..12]), &raw[12..]) {
        // tag check already is constant time; the plaintext is a public constant
        Ok(pt) => pt == VERIFIER_PLAINTEXT,
        Err(_) => false,
    }
}

/* ------------------------------------------------------- chunked stream */

fn chunk_nonce(prefix: &[u8; 8], counter: u32) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(prefix);
    n[8..].copy_from_slice(&counter.to_be_bytes());
    n
}

fn chunk_aad(counter: u32, last: bool) -> [u8; 13] {
    let mut a = [0u8; 13];
    a[..8].copy_from_slice(MAGIC);
    a[8..12].copy_from_slice(&counter.to_be_bytes());
    a[12] = last as u8;
    a
}

/// `Write` adapter that encrypts everything written to it. Call `finish()`!
/// Dropping without `finish` leaves a stream without final chunk, which the
/// reader rejects as truncated (fail-safe).
pub struct EncryptWriter<W: Write> {
    inner: W,
    cipher: Aes256Gcm,
    prefix: [u8; 8],
    counter: u32,
    buf: Zeroizing<Vec<u8>>,
}

impl<W: Write> EncryptWriter<W> {
    pub fn new(mut inner: W, key: &Key) -> io::Result<Self> {
        let cipher = Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| invalid("key"))?;
        let prefix: [u8; 8] = random();
        inner.write_all(MAGIC)?;
        inner.write_all(&prefix)?;
        Ok(Self {
            inner,
            cipher,
            prefix,
            counter: 0,
            buf: Zeroizing::new(Vec::with_capacity(CHUNK_SIZE + 1)),
        })
    }

    fn emit(&mut self, len: usize, last: bool) -> io::Result<()> {
        let nonce = chunk_nonce(&self.prefix, self.counter);
        let aad = chunk_aad(self.counter, last);
        let ct = self
            .cipher
            .encrypt(Nonce::from_slice(&nonce), Payload { msg: &self.buf[..len], aad: &aad })
            .map_err(|_| invalid("encrypt"))?;
        let mut hdr = ct.len() as u32;
        if last {
            hdr |= FINAL_BIT;
        }
        self.inner.write_all(&hdr.to_be_bytes())?;
        self.inner.write_all(&ct)?;
        self.buf.drain(..len);
        self.counter = self
            .counter
            .checked_add(1)
            .ok_or_else(|| invalid("stream too long"))?;
        Ok(())
    }

    /// Writes the final (authenticated "last") chunk and returns the sink.
    pub fn finish(mut self) -> io::Result<W> {
        let n = self.buf.len();
        self.emit(n, true)?;
        self.inner.flush()?;
        // move the sink out; buf (Zeroizing) is wiped on drop
        let EncryptWriter { inner, .. } = self;
        Ok(inner)
    }
}

impl<W: Write> Write for EncryptWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(data);
        // Only emit a full chunk once we know more data follows, so the
        // final chunk is always produced by finish().
        while self.buf.len() > CHUNK_SIZE {
            self.emit(CHUNK_SIZE, false)?;
        }
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// `Read` adapter that decrypts + authenticates. Returns `Ok(0)` only after
/// the authenticated final chunk was seen and the source is at EOF; any
/// truncation, reordering, tampering or trailing data yields an error.
pub struct DecryptReader<R: Read> {
    inner: R,
    cipher: Aes256Gcm,
    prefix: [u8; 8],
    counter: u32,
    buf: Zeroizing<Vec<u8>>,
    pos: usize,
    done: bool,
}

impl<R: Read> DecryptReader<R> {
    pub fn new(mut inner: R, key: &Key) -> io::Result<Self> {
        let cipher = Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| invalid("key"))?;
        let mut hdr = [0u8; 16];
        inner.read_exact(&mut hdr).map_err(|_| invalid("not a PopBro vault file"))?;
        if &hdr[..8] != MAGIC {
            return Err(invalid("not a PopBro vault file"));
        }
        let mut prefix = [0u8; 8];
        prefix.copy_from_slice(&hdr[8..]);
        Ok(Self {
            inner,
            cipher,
            prefix,
            counter: 0,
            buf: Zeroizing::new(Vec::new()),
            pos: 0,
            done: false,
        })
    }

    fn next_chunk(&mut self) -> io::Result<()> {
        let mut len = [0u8; 4];
        self.inner
            .read_exact(&mut len)
            .map_err(|_| invalid("encrypted data truncated"))?;
        let len = u32::from_be_bytes(len);
        let last = len & FINAL_BIT != 0;
        let ct_len = (len & !FINAL_BIT) as usize;
        if !(TAG_LEN..=CHUNK_SIZE + TAG_LEN).contains(&ct_len) {
            return Err(invalid("corrupt chunk length"));
        }
        let mut ct = vec![0u8; ct_len];
        self.inner
            .read_exact(&mut ct)
            .map_err(|_| invalid("encrypted data truncated"))?;
        let nonce = chunk_nonce(&self.prefix, self.counter);
        let aad = chunk_aad(self.counter, last);
        let pt = self
            .cipher
            .decrypt(Nonce::from_slice(&nonce), Payload { msg: &ct, aad: &aad })
            .map_err(|_| invalid("authentication failed (wrong key or tampered data)"))?;
        self.buf = Zeroizing::new(pt);
        self.pos = 0;
        self.counter = self
            .counter
            .checked_add(1)
            .ok_or_else(|| invalid("stream too long"))?;
        if last {
            let mut probe = [0u8; 1];
            if self.inner.read(&mut probe)? != 0 {
                return Err(invalid("trailing data after final chunk"));
            }
            self.done = true;
        }
        Ok(())
    }
}

impl<R: Read> Read for DecryptReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.pos >= self.buf.len() {
            if self.done {
                return Ok(0);
            }
            self.next_chunk()?;
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

pub fn encrypt_bytes(key: &Key, data: &[u8]) -> io::Result<Vec<u8>> {
    let mut w = EncryptWriter::new(Vec::new(), key)?;
    w.write_all(data)?;
    w.finish()
}

pub fn decrypt_bytes(key: &Key, data: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut r = DecryptReader::new(data, key)?;
    let mut out = Zeroizing::new(Vec::new());
    r.read_to_end(&mut out)?;
    Ok(out)
}

/* ------------------------------------------------------------ file ops */

fn tmp_path(path: &Path, ext: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

/// Write `path` atomically: write `<path>.tmp`, fsync, rename over the target
/// (on Windows `fs::rename` uses MoveFileEx(REPLACE_EXISTING)).
pub fn atomic_write<F>(path: &Path, f: F) -> io::Result<()>
where
    F: FnOnce(&mut File) -> io::Result<()>,
{
    let tmp = tmp_path(path, ".tmp");
    let res = (|| {
        let mut file = File::create(&tmp)?;
        f(&mut file)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Directory names never archived: pure caches, rebuilt by WebView2 anyway.
pub const SKIP_DIRS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "GrShaderCache",
    "ShaderCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GraphiteDawnCache",
    "Crashpad",
    "component_crx_cache",
];

fn add_dir<W: Write>(
    b: &mut tar::Builder<W>,
    base: &Path,
    rel: &Path,
    lenient: bool,
) -> io::Result<()> {
    for entry in fs::read_dir(base.join(rel))? {
        let entry = entry?;
        let name = entry.file_name();
        let rel_child = rel.join(&name);
        let path = entry.path();
        let ft = entry.file_type()?;
        if ft.is_dir() {
            if SKIP_DIRS.iter().any(|s| name == *s) {
                continue;
            }
            b.append_dir(&rel_child, &path)?;
            add_dir(b, base, &rel_child, lenient)?;
        } else if ft.is_file() {
            match File::open(&path) {
                Ok(mut f) => b.append_file(&rel_child, &mut f)?,
                // last attempt: a file WebView2 still holds (lock files etc.)
                // is skipped rather than losing the whole profile
                Err(_) if lenient => continue,
                Err(e) => return Err(e),
            }
        }
        // symlinks / reparse points are ignored on purpose
    }
    Ok(())
}

/// tar `src` (recursively, minus SKIP_DIRS) into `w`.
pub fn archive_dir<W: Write>(src: &Path, w: W, lenient: bool) -> io::Result<W> {
    let mut b = tar::Builder::new(w);
    b.follow_symlinks(false);
    if src.is_dir() {
        add_dir(&mut b, src, Path::new(""), lenient)?;
    }
    b.into_inner()
}

/// Unpack a tar stream into `dest` (tar rejects `..`/absolute paths), then
/// drain the reader so a `DecryptReader` gets to verify the final chunk.
pub fn unpack_into<R: Read>(mut r: R, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    {
        let mut a = tar::Archive::new(&mut r);
        a.set_preserve_permissions(false);
        a.unpack(dest)?;
    }
    io::copy(&mut r, &mut io::sink())?;
    Ok(())
}

/// Encrypt directory `src` into `dest` (atomic).
pub fn seal_dir(key: &Key, src: &Path, dest: &Path, lenient: bool) -> io::Result<()> {
    atomic_write(dest, |f| {
        let enc = EncryptWriter::new(io::BufWriter::new(f), key)?;
        let enc = archive_dir(src, enc, lenient)?;
        enc.finish()?.flush()
    })
}

/// Decrypt `src` into directory `dest`. Unpacks into `<dest>.part` first and
/// renames only after full authentication, so a tampered/truncated file never
/// yields a half-restored profile.
pub fn open_dir(key: &Key, src: &Path, dest: &Path) -> io::Result<()> {
    let part = tmp_path(dest, ".part");
    let _ = fs::remove_dir_all(&part);
    let res = (|| {
        let r = DecryptReader::new(io::BufReader::new(File::open(src)?), key)?;
        unpack_into(r, &part)?;
        fs::rename(&part, dest)
    })();
    if res.is_err() {
        let _ = wipe_dir(&part);
    }
    res
}

/// Re-encrypt an encrypted stream file under a new key (atomic).
pub fn rekey_file(old: &Key, new: &Key, src: &Path, dest: &Path) -> io::Result<()> {
    atomic_write(dest, |f| {
        let mut r = DecryptReader::new(io::BufReader::new(File::open(src)?), old)?;
        let mut w = EncryptWriter::new(io::BufWriter::new(f), new)?;
        io::copy(&mut r, &mut w)?;
        w.finish()?.flush()
    })
}

/// Best-effort secure-ish delete: overwrite every file with zeros, then
/// remove the tree. NOTE: on SSDs (wear levelling, TRIM) and with NTFS
/// journaling / shadow copies the old blocks may survive; this only defeats
/// trivial undelete. Real protection is that plaintext exists only while
/// unlocked; full-disk encryption (BitLocker) is recommended on top.
pub fn wipe_dir(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    fn zero_tree(p: &Path) {
        let Ok(rd) = fs::read_dir(p) else { return };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                zero_tree(&e.path());
            } else if ft.is_file() {
                if let Ok(mut f) = fs::OpenOptions::new().write(true).open(e.path()) {
                    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
                    let zeros = [0u8; 64 * 1024];
                    let mut left = len;
                    while left > 0 {
                        let n = left.min(zeros.len() as u64) as usize;
                        if f.write_all(&zeros[..n]).is_err() {
                            break;
                        }
                        left -= n as u64;
                    }
                    let _ = f.sync_all();
                }
            }
        }
    }
    zero_tree(path);
    fs::remove_dir_all(path)
}

/* ----------------------------------------------------------------- tests */

/* ------------------------------------------------------------------ PIN */

/// pin.json: the vault key, encrypted with a key derived from the PIN and
/// then bound to the Windows account (`protect`, DPAPI). Neither the PIN
/// nor the vault key is stored in the clear.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PinFile {
    pub version: u32,
    pub digits: u32,
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    /// base64, 16 random bytes
    pub salt: String,
    /// base64(protect(nonce(12) || AES-256-GCM(pin_key, vault_key)))
    pub wrapped: String,
    /// wrong PINs in a row (the PIN is dropped at the limit)
    #[serde(default)]
    pub failures: u32,
}

const PIN_AAD: &[u8] = b"PopBro PIN v1";

pub fn valid_pin(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

pub fn pin_wrap(
    pin: &str,
    vault_key: &Key,
    protect: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Result<PinFile, String> {
    if !valid_pin(pin) {
        return Err("PIN muss 4 bis 8 Ziffern haben".into());
    }
    let salt: [u8; 16] = random();
    let (m, t, p) = (DEFAULT_M_COST, DEFAULT_T_COST, DEFAULT_P_COST);
    let pin_key = derive_key(pin, &salt, m, t, p)?;
    let cipher = Aes256Gcm::new_from_slice(pin_key.as_ref()).map_err(|e| e.to_string())?;
    let nonce: [u8; 12] = random();
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: vault_key.as_ref(), aad: PIN_AAD })
        .map_err(|e| e.to_string())?;
    let mut inner = Zeroizing::new(nonce.to_vec());
    inner.extend_from_slice(&ct);
    let bound = protect(&inner).ok_or("Windows-Schutz (DPAPI) nicht verfügbar")?;
    Ok(PinFile {
        version: 1,
        digits: pin.len() as u32,
        m_cost: m,
        t_cost: t,
        p_cost: p,
        salt: B64.encode(salt),
        wrapped: B64.encode(bound),
        failures: 0,
    })
}

/// Ok(None) = wrong PIN. Err = the PIN file can't be used any more
/// (other Windows account, damaged file).
pub fn pin_unwrap(
    pf: &PinFile,
    pin: &str,
    unprotect: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Result<Option<Key>, String> {
    if pf.version != 1 {
        return Err("Unbekanntes PIN-Format".into());
    }
    let bound = B64.decode(&pf.wrapped).map_err(|e| e.to_string())?;
    let inner = Zeroizing::new(unprotect(&bound).ok_or("PIN gehört zu einem anderen Windows-Konto")?);
    if inner.len() < 12 + 32 + TAG_LEN {
        return Err("PIN-Datei beschädigt".into());
    }
    if !valid_pin(pin) {
        return Ok(None);
    }
    let salt = B64.decode(&pf.salt).map_err(|e| e.to_string())?;
    let pin_key = derive_key(pin, &salt, pf.m_cost, pf.t_cost, pf.p_cost)?;
    let cipher = Aes256Gcm::new_from_slice(pin_key.as_ref()).map_err(|e| e.to_string())?;
    let Ok(pt) = cipher.decrypt(Nonce::from_slice(&inner[..12]), Payload { msg: &inner[12..], aad: PIN_AAD }) else {
        return Ok(None);
    };
    let pt = Zeroizing::new(pt);
    if pt.len() != 32 {
        return Err("PIN-Datei beschädigt".into());
    }
    let mut key = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&pt);
    Ok(Some(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Cheap KDF params for tests; one test also covers the real defaults.
    const M: u32 = 1024;
    const T: u32 = 1;
    const P: u32 = 1;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("popbro-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn key(b: u8) -> Key {
        Zeroizing::new([b; 32])
    }

    #[test]
    fn kdf_is_deterministic_and_salt_dependent() {
        let a = derive_key("correct horse", b"0123456789abcdef", M, T, P).unwrap();
        let b = derive_key("correct horse", b"0123456789abcdef", M, T, P).unwrap();
        let c = derive_key("correct horse", b"fedcba9876543210", M, T, P).unwrap();
        let d = derive_key("correct horsf", b"0123456789abcdef", M, T, P).unwrap();
        assert_eq!(*a, *b);
        assert_ne!(*a, *c);
        assert_ne!(*a, *d);
    }

    #[test]
    fn kdf_default_params_work() {
        let (vf, k) = VaultFile::create("geheimes-passwort").unwrap();
        assert_eq!((vf.m_cost, vf.t_cost, vf.p_cost), (65536, 3, 1));
        assert_eq!(B64.decode(&vf.salt).unwrap().len(), 16);
        assert_eq!(*vf.open("geheimes-passwort").unwrap().unwrap(), *k);
    }

    #[test]
    fn verifier_rejects_wrong_password() {
        let (vf, k) = VaultFile::create_with("richtiges-pw", M, T, P).unwrap();
        let json = serde_json::to_string(&vf).unwrap();
        let vf: VaultFile = serde_json::from_str(&json).unwrap();
        assert_eq!(*vf.open("richtiges-pw").unwrap().unwrap(), *k);
        assert!(vf.open("falsches-pw").unwrap().is_none());
        assert!(vf.open("").unwrap().is_none());
        assert!(!check_verifier(&key(7), &vf.verifier));
        assert!(!check_verifier(&k, "kaputt!!"));
    }

    #[test]
    fn stream_roundtrip_various_sizes() {
        let k = key(1);
        for size in [0, 1, 4096, CHUNK_SIZE - 1, CHUNK_SIZE, CHUNK_SIZE + 1, 3 * CHUNK_SIZE + 17] {
            let data: Vec<u8> = (0..size).map(|i| (i * 31 % 251) as u8).collect();
            let ct = encrypt_bytes(&k, &data).unwrap();
            assert_ne!(&ct[16.min(ct.len())..], &data[..], "size {size}");
            assert_eq!(&*decrypt_bytes(&k, &ct).unwrap(), &data, "size {size}");
        }
    }

    #[test]
    fn stream_detects_wrong_key_tamper_truncation_reorder() {
        let k = key(2);
        let data: Vec<u8> = (0..(2 * CHUNK_SIZE + 100)).map(|i| i as u8).collect();
        let ct = encrypt_bytes(&k, &data).unwrap();

        // wrong key
        assert!(decrypt_bytes(&key(3), &ct).is_err());

        // bit flip in every region
        for pos in [3, 12, 17, 30, CHUNK_SIZE, ct.len() - 1] {
            let mut t = ct.clone();
            t[pos] ^= 0x40;
            assert!(decrypt_bytes(&k, &t).is_err(), "flip at {pos}");
        }

        // truncation: at chunk boundaries (whole chunks dropped) and mid-chunk
        let chunk_full = 4 + CHUNK_SIZE + TAG_LEN;
        for cut in [16, 16 + chunk_full, 16 + 2 * chunk_full, ct.len() - 1, 20] {
            assert!(decrypt_bytes(&k, &ct[..cut]).is_err(), "cut at {cut}");
        }

        // trailing garbage
        let mut t = ct.clone();
        t.push(0);
        assert!(decrypt_bytes(&k, &t).is_err());

        // swap chunk 0 and 1
        let mut t = ct[..16].to_vec();
        t.extend_from_slice(&ct[16 + chunk_full..16 + 2 * chunk_full]);
        t.extend_from_slice(&ct[16..16 + chunk_full]);
        t.extend_from_slice(&ct[16 + 2 * chunk_full..]);
        assert!(decrypt_bytes(&k, &t).is_err());

        // turning a non-final chunk into a "final" one (flag flip) fails auth
        let mut t = ct[..16 + chunk_full].to_vec();
        t[16] |= 0x80;
        assert!(decrypt_bytes(&k, &t).is_err());
    }

    #[test]
    fn tar_roundtrip_encrypted_dir() {
        let base = tmpdir("tar");
        let src = base.join("profile");
        fs::create_dir_all(src.join("EBWebView/Default/Local Storage")).unwrap();
        fs::create_dir_all(src.join("EBWebView/Default/Cache")).unwrap();
        fs::write(src.join("EBWebView/Default/Cookies"), b"cookie-data").unwrap();
        fs::write(src.join("EBWebView/Default/Local Storage/leveldb.log"), vec![9u8; 3 * CHUNK_SIZE / 2]).unwrap();
        fs::write(src.join("EBWebView/Default/Cache/data_0"), b"skip me").unwrap();
        fs::write(src.join("top.txt"), b"").unwrap();

        let k = key(4);
        let enc = base.join("profile.enc");
        seal_dir(&k, &src, &enc, false).unwrap();
        assert!(!base.join("profile.enc.tmp").exists());

        let out = base.join("restored");
        open_dir(&k, &enc, &out).unwrap();
        assert_eq!(fs::read(out.join("EBWebView/Default/Cookies")).unwrap(), b"cookie-data");
        assert_eq!(
            fs::read(out.join("EBWebView/Default/Local Storage/leveldb.log")).unwrap(),
            vec![9u8; 3 * CHUNK_SIZE / 2]
        );
        assert!(out.join("top.txt").is_file());
        assert!(!out.join("EBWebView/Default/Cache").exists(), "cache dirs are skipped");

        // wrong key / truncated file: nothing restored, no leftovers
        let out2 = base.join("restored2");
        assert!(open_dir(&key(5), &enc, &out2).is_err());
        let bytes = fs::read(&enc).unwrap();
        fs::write(base.join("cut.enc"), &bytes[..bytes.len() - 40]).unwrap();
        assert!(open_dir(&k, &base.join("cut.enc"), &out2).is_err());
        assert!(!out2.exists() && !base.join("restored2.part").exists());

        // rekey keeps content, old key no longer works
        let k2 = key(6);
        let enc2 = base.join("profile2.enc");
        rekey_file(&k, &k2, &enc, &enc2).unwrap();
        assert!(open_dir(&k, &enc2, &base.join("x")).is_err());
        open_dir(&k2, &enc2, &base.join("y")).unwrap();
        assert_eq!(fs::read(base.join("y/EBWebView/Default/Cookies")).unwrap(), b"cookie-data");

        wipe_dir(&src).unwrap();
        assert!(!src.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn atomic_write_replaces() {
        let base = tmpdir("atomic");
        let p = base.join("store.enc");
        atomic_write(&p, |f| f.write_all(b"one")).unwrap();
        atomic_write(&p, |f| f.write_all(b"two")).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert!(atomic_write(&p, |_| Err(io::Error::other("boom"))).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert!(!base.join("store.enc.tmp").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn pin_roundtrip() {
        let key: Key = Zeroizing::new([7u8; 32]);
        let xor = |d: &[u8]| Some(d.iter().map(|b| b ^ 0x5a).collect::<Vec<u8>>());
        let pf = pin_wrap("123456", &key, xor).unwrap();
        assert_eq!(pf.digits, 6);
        assert!(!pf.wrapped.contains(&B64.encode([7u8; 32])));
        assert_eq!(*pin_unwrap(&pf, "123456", xor).unwrap().unwrap(), [7u8; 32]);
        assert!(pin_unwrap(&pf, "123457", xor).unwrap().is_none());
        assert!(pin_unwrap(&pf, "12ab", xor).unwrap().is_none());
        assert!(pin_unwrap(&pf, "123456", |_| None).is_err());
        assert!(pin_wrap("12", &key, xor).is_err());
        assert!(pin_wrap("12345678", &key, xor).is_ok());
        assert!(!valid_pin("123456789"));
    }
}
