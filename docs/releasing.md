# Merilis versi baru

Contohnya memakai versi `1.0.1`.

1. Ganti `version` di `Cargo.toml`, jalankan `cargo build` supaya `Cargo.lock` ikut berubah, tambah bagian `## 1.0.1, TANGGAL` di paling atas `CHANGELOG.md`, lalu push ke `main`. Tunggu workflow `ci` hijau.
2. Di GitHub, buka tab **Actions**, pilih **release**, klik **Run workflow**, isi `1.0.1` (tanpa `v`), lalu jalankan. Workflow ini membuat semua paket, mencoba memasangnya, dan menyiapkan draft.
3. Buka tab **Releases**, klik ikon pensil di draft `Kancil 1.0.1`. Pastikan ada enam file dan catatannya benar.
4. Klik **Publish release**. Tag `v1.0.1` dibuat otomatis.

Angka ketiga naik buat perbaikan (`1.0.1`), angka kedua buat fitur baru (`1.1.0`).

Jangan mengganti file di rilis yang sudah terbit. Kalau ada yang salah, terbitkan nomor berikutnya.
