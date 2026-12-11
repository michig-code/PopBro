# PopBro bauen

## Windows (nativ)

1. Rust (stable, MSVC-Toolchain) via https://rustup.rs
2. Node.js 20+
3. Visual Studio Build Tools mit "Desktop development with C++"
4. `npm install && npm run build`

Der Installer liegt danach unter `src-tauri/target/release/bundle/nsis/PopBro_<version>_x64-setup.exe`.

## Linux -> Windows (Cross-Build)

```
sudo apt-get install -y nsis lld llvm clang
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
scripts/build-windows.sh
```

`cargo-xwin` laedt beim ersten Lauf das MSVC-CRT/Windows-SDK von Microsoft (`aka.ms`, `download.visualstudio.microsoft.com`) und nutzt `clang-cl`. Ergebnis: `dist-installer/PopBro_<version>_x64-setup.exe`.

## Der Installer

Eine `.exe` mit Startseite: **Installieren** (pro Benutzer, Startmenue/Desktop), **Deinstallieren** (nur wenn installiert) oder **Portable starten** (Ordner waehlen, Standard `Desktop\PopBro Portable`; legt `PopBro.exe`, `popbro.portable` und `PopBro-Data` an, keine Registry/Verknuepfungen). Vorlage: `src-tauri/installer/installer.nsi` (Kopie der Tauri-2.13-Vorlage mit PopBro-Aenderungen, markiert mit `Pop`). Sprachen: Englisch/Deutsch (nach Systemsprache).
