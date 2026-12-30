# Changelog

## 1.0.0, 2026-12-30

Rilis resmi pertama. Kancil adalah API client ringan untuk collection Bruno, di Linux dan Windows. Gratis, open source, tanpa akun, dan tanpa telemetri.

**Buat pengguna Windows:** aplikasi dan pemasangnya baru diuji lewat Wine, belum di Windows 10 atau 11 asli. Kalau ada yang aneh, laporkan lewat Issues.

- **Baca dan tulis file Bruno.** File `.bru` dan OpenCollection YAML dibuka di tempatnya. Bagian yang tidak kamu ubah ditulis persis seperti semula. Ada juga impor dari Bruno dan Postman.
- **HTTP dan GraphQL** dengan environment, variabel, auth, script, test, dan assert seperti di Bruno.
- **Git lengkap dengan tombol.** Commit, push, pull, branch, stash, tag, riwayat, dan penyelesaian konflik. Perintah yang dijalankan selalu terlihat.
- **Ganti isi variabel di tempat.** Arahkan mouse ke `{{nama}}` di URL, header, atau body, lalu isinya bisa langsung diganti. Rahasia tetap tersembunyi, dan variabel yang belum ada bisa dibuat dari situ.
- **Ketik `{` untuk memilih variabel**, dan ketik nama header untuk melihat saran nama serta isinya.
- **Ringan.** Unduhannya sekitar 4 sampai 6 MB, dan memorinya sekitar 100 MB saat dipakai.
- Tema gelap dan terang.

Yang belum ada, termasuk gRPC dan WebSocket, tercatat di [docs/known-limitations.md](https://github.com/prayogisatya-ofc/kancil/blob/main/docs/known-limitations.md).
