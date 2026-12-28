# Papan 0.3 | Whiteboard desktop Windows

Buka **Papan.exe** lalu tekan **Win+D** untuk melihat desktop. Tiga ikon yang tersisa adalah **Pilih**, **Teks**, dan **Kuas**. Posisi lama ketiganya dipertahankan. Klik kanan salah satu ikon atau objek Papan untuk membuka menu. Klik kanan area kosong dalam mode biasa tetap membuka menu Windows.

## Seleksi langsung dari desktop

Seret dari area kosong desktop seperti saat memilih beberapa file. Kotak Windows ikut menandai objek dan ikon alat Papan yang tersentuh. Kamu tidak perlu mengaktifkan **Pilih** dahulu. Klik area kosong untuk melepas pilihan.

**Kalau ikon Windows ikut terpilih, Delete berlaku untuk file Windows.** Untuk menghapus hanya isi Papan, klik kanan salah satu objek Papan terpilih lalu pilih **Hapus dari Papan**. Jika ada beberapa objek, menu menampilkan jumlah yang akan dihapus. Ikon alat tidak bisa dihapus.

Kotak seleksi digunakan bersama. Setelah itu, menyeret objek Papan memindahkan bagian Papan yang dipilih. Menyeret ikon asli tetap mengikuti aturan Windows. Posisi ikon alat mengikuti kisi desktop.

## Seleksi khusus Papan

Klik **Pilih** untuk membatasi kotak seleksi ke Papan. Gunakan juga mode ini bila seleksi otomatis tidak tersedia. Klik **Pilih** lagi atau tekan **Esc** untuk kembali ke seleksi desktop.

- Seret dari area kosong untuk menandai objek. Tahan **Shift** sebelum menyeret untuk memilih hanya coretan. Klik kanan ikon alat lalu **Pilih semua coretan** untuk memilih semua garis.
- **Ctrl+klik** menambah atau mengurangi satu pilihan. Saat Papan aktif dan kamu tidak mengetik, **Ctrl+A** memilih seluruh isi papan, termasuk daftar tugas. **Ctrl+Shift+A** hanya memilih coretan.
- **Delete** menghapus isi terpilih saat Papan memiliki fokus. **Ctrl+Z** mengembalikan kelompok yang dihapus dalam satu langkah. Untuk memastikan hanya isi Papan yang terhapus, gunakan menu klik kanan pada objek Papan.

## Menu klik kanan

| Perintah | Fungsi |
| --- | --- |
| Daftar baru | Ketik judul daftar dan tekan Enter. |
| Tambah gambar | Pilih gambar PNG atau JPEG. |
| Urungkan dan Ulangi | Batalkan atau ulangi perubahan. Menu yang belum bisa dipakai berwarna abu-abu. |
| Hapus dari Papan | Hapus satu objek atau seluruh pilihan Papan. Klik kanan anggota kelompok agar pilihan tetap utuh. Klik kanan objek lain untuk mengganti sasaran. |
| Latar | Beralih antara latar terang Papan dan wallpaper Windows. Tampilan yang dipilih tersimpan saat keluar. |

Panel tugas tetap buram di kedua latar. Papan memakai gambar latar yang diberikan Windows tanpa mengubah pengaturan wallpaper. Wallpaper video dari aplikasi lain belum didukung.

## Langsung pakai

| Keperluan | Cara |
| --- | --- |
| Menambah tugas | Klik **+ Tambah tugas**, ketik, lalu Enter. Klik kotak untuk mencentang atau membuka kembali tugas. |
| Membuat catatan | Klik **Teks** dan langsung ketik. Sebelum mengetik, kamu boleh klik lokasi lain. **Shift+Enter** membuat baris baru. Enter mengakhiri suntingan. |
| Menyunting | Klik dua kali teks, judul daftar atau isi tugas. Gunakan Ctrl+A untuk mengganti seluruh teks, panah kiri dan kanan untuk memindahkan kursor, serta Esc untuk membatalkan suntingan. |
| Menghapus satu tugas | Klik dua kali isi tugas, lalu Ctrl+A, Backspace dan Enter. Menu **Hapus dari Papan** menghapus seluruh objek yang dipilih, termasuk seluruh daftar. |
| Menggambar | Klik **Kuas**. Pilih warna atau ketebalan di bawah tengah layar, lalu tahan tombol kiri dan seret di kanvas. Tekan Esc untuk selesai atau klik **Pilih** untuk menyeleksi hasilnya. |
| Menambah gambar | Klik kanan ikon alat lalu **Tambah gambar** dan pilih PNG/JPEG, atau klik **Pilih** lalu Ctrl+V untuk menempel gambar dari clipboard. Pilih gambar dan seret sudut kanan bawah untuk mengatur ukuran. |
| Merapikan | Seret ikon alat satu per satu atau berkelompok. Untuk daftar, seret judulnya. Klik kanan ikon alat dan pilih **Rapikan ikon alat** untuk mengatur ulang posisi. |
| Menutup | Klik kanan ikon alat lalu pilih **Keluar dari Papan**. Semua elemen Papan hilang dari desktop. Isi dan posisinya muncul lagi saat Papan dibuka. |
| Membuat daftar lain | Klik kanan ikon alat lalu **Daftar baru**, ketik judul, lalu Enter. |
| Membatalkan | Klik kanan ikon alat lalu **Urungkan** atau **Ulangi**. Ctrl+Z, Ctrl+Y dan Delete bekerja saat papan memiliki fokus dan kamu sedang tidak menyunting teks. Riwayat ini berlaku selama sesi berjalan. |
| Menjalankan otomatis | Klik kanan ikon alat lalu centang **Mulai saat masuk Windows**. Ulangi untuk menonaktifkan. Fitur ini awalnya nonaktif. Folder aplikasi harus tersedia ketika masuk Windows. |

## Berkas dan pemulihan

- **Papan.exe** berisi aplikasi dan aset tampilannya. Tidak perlu memasang Rust untuk menjalankan EXE yang sudah dibangun.
- **Data\papan.sqlite3** memuat catatan, tugas, sapuan, posisi ikon dan salinan gambar. Data disimpan lokal tanpa enkripsi aplikasi. Perubahan teks disimpan berkala saat mengetik dan saat selesai. Jika muncul pemberitahuan gagal simpan, pertahankan aplikasi tetap terbuka dan periksa ruang disk.
- **Data\backups** berisi hingga tiga cadangan harian. Papan membuat cadangan ketika dijalankan ulang pada hari yang berbeda jika sudah ada basis data. Salin folder Data secara berkala ke drive lain. Gambar yang dihapus dari papan dapat tetap ada dalam basis data dan cadangan.
- Untuk memulihkan, tutup Papan, salin seluruh folder Data ke lokasi aman, lalu salin cadangan pilihan sebagai Data\papan.sqlite3. Pertahankan salinan lama sampai isi berhasil diperiksa.
- Lihat README.md untuk petunjuk build dari kode sumber.

## Jika desktop bermasalah

Tekan **Win+R** dan masukkan lokasi lengkap Papan.exe diikuti opsi yang sesuai.

| Perintah | Hasil |
| --- | --- |
| Papan.exe --exit | Menutup Papan saat ikon alat sulit dijangkau. |
| Papan.exe --reset-layout | Mengembalikan letak alat ke sel kosong dan merapikan objek yang tertutup. |
| Papan.exe --preview | Menjalankan papan dalam jendela biasa jika lapisan desktop tidak tersedia. Tutup instans lain lebih dahulu. Mode ini memakai data yang sama. |
| Papan.exe --help | Menampilkan daftar opsi di dialog. |
| Papan.exe --diagnostic | Memakai folder `TestData` terpisah dan menyimpan `error.txt` bila startup gagal. |
| Papan.exe --diagnostic --dump | Menyimpan tangkapan layar papan (`papan.png`) dan `status.txt` ke folder `TestData`. `--dump` tanpa `--diagnostic` diabaikan agar tangkapan layar tidak ditulis ke data nyata. |

Versi ini ditujukan untuk Windows 10 22H2 pada satu layar utama. Jika Explorer baru dimulai, Papan akan meminta Windows menyiapkan lapisan wallpaper dan menunggu posisi ikon terbaca. Pembukaan setelah Explorer dimulai ulang telah diuji di PC ini. Jika resolusi layar berubah dan Papan berhenti, jalankan kembali Papan.exe. Pengujian belum mencakup login ulang, banyak monitor atau perubahan Explorer saat Papan sedang dipakai.

## Checklist pengujian multi-monitor dan Windows 11

- [ ] Windows 11 24H2, satu monitor: jalankan, gambar, simpan, tutup, buka kembali.
- [ ] Dua monitor: papan hanya tampil pada monitor utama; ubah monitor utama lalu jalankan ulang.
- [ ] Ubah resolusi saat Papan berjalan: papan berhenti dengan pesan, tidak crash.
- [ ] Login ulang Windows: ikon alat muncul kembali, data utuh.
- [ ] Restart Explorer saat Papan berjalan: papan meminta lapisan desktop dan pulih.
- [ ] Pindahkan jendela ke monitor kedua dan kembali: posisi objek tidak hilang.
- [ ] Periksa `Data\papan.sqlite3` dan `Data\backups` setelah setiap skenario.

Catatan dibatasi 54 karakter per baris dan tugas 46 karakter. Gunakan Shift+Enter atau objek baru untuk teks panjang. Batas impor berkas adalah 24 MB dan 32 megapiksel. Batas gambar dari clipboard adalah 10 megapiksel. Pratinjau gambar diperkecil hingga maksimum 1.400 × 1.000 piksel.

