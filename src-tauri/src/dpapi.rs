//! Windows DPAPI (CryptProtectData / CryptUnprotectData): data bound to the
//! current Windows user account. Used to read other browsers' keys (import)
//! and to bind the PopBro PIN to this Windows login.

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
    }

    /// Copy + wipe + free a DPAPI output buffer.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Option<Vec<u8>> {
        if out.pbData.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }

    pub fn protect(data: &[u8], entropy: Option<&[u8]>) -> Option<Vec<u8>> {
        if data.len() > u32::MAX as usize {
            return None;
        }
        let input = blob(data);
        let ent = entropy.map(blob);
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: blobs point at live slices for the duration of the call.
        unsafe {
            CryptProtectData(
                &input,
                windows::core::w!("PopBro"),
                ent.as_ref().map(|e| e as *const _),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
            .ok()?;
            take(out)
        }
    }

    pub fn unprotect(data: &[u8], entropy: Option<&[u8]>) -> Option<Vec<u8>> {
        if data.is_empty() || data.len() > u32::MAX as usize {
            return None;
        }
        let input = blob(data);
        let ent = entropy.map(blob);
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as above.
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                ent.as_ref().map(|e| e as *const _),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
            .ok()?;
            take(out)
        }
    }
}

#[cfg(windows)]
pub use imp::{protect, unprotect};

#[cfg(not(windows))]
pub fn protect(_data: &[u8], _entropy: Option<&[u8]>) -> Option<Vec<u8>> {
    None
}

#[cfg(not(windows))]
pub fn unprotect(_data: &[u8], _entropy: Option<&[u8]>) -> Option<Vec<u8>> {
    None
}
