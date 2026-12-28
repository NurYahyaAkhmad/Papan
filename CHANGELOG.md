# Changelog

## 0.3.0

- Whiteboard desktop Windows: catatan, daftar tugas, kuas, dan gambar di atas wallpaper.
- Penyimpanan SQLite lokal dengan revisi cadangan dan cadangan harian.
- Seleksi bersama ikon Windows dan menu klik kanan.

## Unreleased

- Perbaiki dokumentasi unduhan: rilis menyertakan `Papan.exe`, ZIP, dan `SHA256SUMS`.
- Tambahkan CI (fmt, clippy, test, build) dan workflow rilis.
- Tambahkan `--help`; `--dump` hanya berjalan bersama `--diagnostic`.
- Bersihkan gambar yatim dari `images` saat simpan dan `VACUUM` bila ada yang dihapus.
- Salin hanya wilayah yang berubah pada `WM_PAINT`.
- Checklist pengujian Windows 11 dan multi-monitor.
