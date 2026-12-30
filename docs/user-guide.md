# Panduan Kancil

## Mulai

- **Punya collection Bruno?** Klik `Buka collection` dan pilih folder yang berisi `bruno.json` atau `opencollection.yml`. File dibaca dan ditulis di tempatnya, jadi folder yang sama tetap bisa dibuka di Bruno. Bagian yang tidak kamu ubah ditulis persis seperti semula.
- **Punya ekspor JSON?** `Impor JSON` menerima file dari Bruno dan Postman (v2.0 dan v2.1).
- **Mulai dari nol?** Klik `Buat baru`.

Berpindah collection lewat namanya di kiri atas. Di menu yang sama ada ekspor ke JSON Bruno.

## Membuat dan mengirim request

Tekan `Ctrl N`, pilih HTTP atau GraphQL, isi nama dan URL. `Opsi` dipakai kalau mau memilih folder lain atau nama file sendiri.

Di kolom URL kamu juga bisa menempel perintah cURL. Isinya langsung diubah jadi request.

Saat mengisi header, ketik beberapa huruf dan pilih dari daftar dengan panah lalu `Enter`. Isi yang lazim untuk header itu muncul setelahnya. Header dan isi buatan sendiri tinggal diketik, lalu lanjut dengan `Tab`.

## Variabel

- Ketik `{` di URL, header, atau isian lain untuk melihat daftar variabel, lalu `Enter`.
- Arahkan mouse ke `{{nama}}` untuk melihat isinya. Isinya bisa langsung diganti di kotak itu: `Enter` menyimpan, `Esc` membatalkan.
- Di kanan atas kotak tertulis tempat variabelnya disimpan: environment, collection, folder, atau request. Variabel yang belum ada akan dibuat di environment yang sedang dipakai.
- Garis bawah merah berarti variabelnya belum ada atau belum diisi.

**Rahasia.** Di halaman environment (`Ctrl E`), klik gembok supaya isi variabel tidak ditulis ke file collection. Hanya namanya yang ikut ter-push. Isinya disimpan sebagai teks biasa di folder pengaturan komputer ini.

## Git dan GitHub

Klik kotak di kiri bawah, atau `Ctrl G`.

- **Perubahan** untuk memilih file atau sebagian isinya, menulis pesan, lalu commit dan push.
- **Riwayat** untuk melihat commit, membuat branch, membatalkan, atau mundur ke satu titik.
- **Branch**, **Stash**, **Tag**, dan **Remote** untuk mengelola masing-masing.
- **Perintah** untuk yang jarang dipakai seperti `bisect` dan `worktree`, juga kolom untuk menulis perintah Git sendiri.

Sebelum dijalankan, setiap form menampilkan perintah Git yang dipakai. Kalau pull menghasilkan konflik, pilih versi mana yang dipertahankan di layar Perubahan.

Fitur ini butuh [Git](https://git-scm.com) yang sudah terpasang.

## Script dan test

Script pre-request, post-response, test dengan `expect`, dan assert berjalan seperti di Bruno. `require` mengenal crypto-js, lodash, moment, ajv, tv4, axios, uuid, nanoid, dan file `.js` di dalam collection. Klik kanan sebuah folder untuk menjalankan semua request di dalamnya.

## Pintasan

| Tombol | Fungsi |
|---|---|
| `Ctrl K` | Cari request atau perintah |
| `Ctrl Enter` | Kirim |
| `Ctrl S` | Simpan |
| `Ctrl N` | Request baru |
| `Ctrl G` | Git |
| `Ctrl E` | Environment |
| `Ctrl F` | Cari di response |
| `Ctrl W` | Tutup tab |

## Tempat data

| | Linux | Windows |
|---|---|---|
| Collection | Folder yang kamu pilih | Folder yang kamu pilih |
| Pengaturan, isi rahasia, token Git | `~/.config/kancil` | `%APPDATA%\kancil` |

Melepas Kancil tidak menghapus keduanya.
