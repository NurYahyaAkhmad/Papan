# Kontribusi

## Prasyarat

Windows 10 x64, Rust stable melalui rustup, Visual Studio Build Tools dengan
Desktop development with C++ dan Windows SDK. SQLite dikompilasi dari
dependensi bundled.

## Sebelum membuka pull request

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

Jalankan di Windows 10 22H2 dengan satu monitor, lalu catat hasil checklist
di `Panduan.md` bila perubahan menyentuh lapisan desktop.

## Aturan

- Jangan unggah folder `Data/`, `TestData/`, atau berkas `*.sqlite*`.
- Jaga dependensi tetap minimal; usulkan crate baru beserta alasannya.
- Perilaku baru harus punya tes di `src/board_tests.rs` atau `src/storage.rs`.
- Dokumen pengguna berbahasa Indonesia. Jangan klaim dukungan Windows 11 atau
  multi-monitor sebelum diuji.
