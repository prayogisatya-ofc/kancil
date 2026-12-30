<img src="design/logo/kancil-ikon.png" alt="Ikon Kancil" width="96">

# Kancil

API client ringan yang membaca dan menulis collection [Bruno](https://www.usebruno.com), di Linux dan Windows. Semua perintah Git ada tombolnya, jadi collection gampang disimpan di GitHub. Tanpa akun, tanpa telemetri. Unduh di halaman [Releases](https://github.com/prayogisatya-ofc/kancil/releases/latest), lalu baca [panduan pakainya](docs/user-guide.md).

![Kancil mengirim request dan menampilkan response](docs/images/request.png)

![Riwayat commit dan perubahan di Kancil](docs/images/git.png)

| Sistem | Unduh | Cara memasang |
|---|---|---|
| Ubuntu 22.04, Debian 12, Mint 21, atau lebih baru | `kancil_VERSI_amd64.deb` | Klik dua kali, atau `sudo apt install ./kancil_VERSI_amd64.deb` |
| Linux lain | `kancil-VERSI-linux-x64.tar.gz` | Ekstrak, lalu jalankan `./pasang.sh` |
| Windows 10 dan 11 | `kancil-VERSI-windows-x64-installer.exe` | Jalankan, tidak perlu akun admin |
| Windows, tanpa memasang | `kancil-VERSI-windows-x64-portable.zip` | Ekstrak, lalu buka `kancil.exe` |

---

A lightweight desktop API client for Bruno collections, for Linux and Windows. Rust and [egui](https://github.com/emilk/egui), no web view. It reads and writes `.bru` and OpenCollection YAML files in place, runs Bruno scripts and tests, and has a button for every Git command you need in a day. No account, no telemetry, no network traffic except to the servers you call and to your own Git remotes.

It is not affiliated with Bruno. See [known limitations](docs/known-limitations.md) for what is missing and what has not been tested yet.

## Build

Rust stable. On Linux nothing else is needed at build time.

```sh
cargo build --release
```

All release files, written to `dist/`. The Windows files need a `kancil.exe` built on Windows, and `makensis`:

```sh
scripts/package.sh path/to/kancil.exe
```

## Test

```sh
cargo test
```

Some tests send requests to a local server and are skipped when `KANCIL_SERVER` is not set.

## Documents

- [User guide, in Indonesian](docs/user-guide.md)
- [Known limitations](docs/known-limitations.md)
- [Changelog](CHANGELOG.md) and [how to release](docs/releasing.md)

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE). The shipped components have their own licences, listed in `THIRD_PARTY_LICENSES.txt`, which `scripts/package.sh` generates. The fonts Plus Jakarta Sans and Commit Mono are under the SIL Open Font License 1.1, the icons are [Tabler Icons](https://tabler.io/icons) under MIT.
