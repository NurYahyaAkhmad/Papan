# Papan

Whiteboard interaktif untuk desktop Windows. Catat ide, gambar dengan kuas, dan kelola daftar tugas langsung di atas wallpaper, di belakang ikon desktop dan jendela aplikasi.

**Windows 10 x64 · Rust · Penyimpanan SQLite lokal**

## Mulai

1. Unduh **Papan.exe** dari [Releases](https://github.com/NurYahyaAkhmad/Papan/releases) atau rilis ZIP yang menyertainya.
2. Simpan ke folder yang bisa ditulis, lalu jalankan **Papan.exe**.
3. Tekan **Win+D**. Gunakan **Teks** untuk mencatat atau **Kuas** untuk menggambar. Klik kanan ikon Papan untuk menambah gambar, membuat daftar, atau mengganti latar.

Seret dari desktop kosong untuk memilih beberapa objek. Jika ikon Windows ikut terpilih, gunakan **klik kanan objek → Hapus dari Papan**. Tombol Delete saat desktop memiliki fokus berlaku untuk file Windows.

[Panduan penggunaan dan pemulihan data](Panduan.md)

## Build dari kode sumber

Gunakan Windows x64 dengan Rust stable melalui rustup serta Visual Studio Build Tools dengan komponen Desktop development with C++ dan Windows SDK. SQLite dikompilasi dari dependensi bundled.

~~~powershell
cargo test --release --locked
cargo build --release --locked
~~~

Hasil build ada di **target/release/papan.exe**. Salin ke folder aplikasi sebelum menjalankan agar data tetap terpisah dari hasil build. Rilis 0.3.0 diuji dengan toolchain Rust GNU x64 dan Zig untuk kompilasi C.

## Peringatan SmartScreen

Rilis ini belum ditandatangani, sehingga Windows mungkin menampilkan peringatan SmartScreen saat pertama kali menjalankan **Papan.exe**. Klik **Info selengkapnya**, lalu **Jalankan tetap saja**. Verifikasi SHA-256 dari `SHA256SUMS` pada rilis yang sama sebelum menjalankan berkas yang diunduh dari sumber lain.

## Lisensi

MIT. Lihat [LICENSE](LICENSE).

## Penyimpanan dan batasan

Papan membuat folder Data di samping aplikasi. Catatan, gambar dan cadangan tersimpan lokal tanpa enkripsi aplikasi. Tutup aplikasi dan cadangkan folder Data sebelum memperbarui. Jangan unggah folder ini ke Git.

Integrasi desktop diuji pada Windows 10 22H2 dengan satu layar utama. Struktur Explorer dapat berbeda di versi Windows lain. Jika lapisan desktop tidak tersedia, jalankan **Papan.exe --preview** untuk membuka mode jendela. Aplikasi tidak mengganti pengaturan wallpaper Windows.
