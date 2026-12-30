#!/bin/sh
# Buat paket .deb dari target/release/kancil.
# Pakai: packaging/buat-deb.sh [file-keluaran.deb]
set -eu
umask 022
cd "$(dirname "$0")/.."
bin=target/release/kancil
[ -x "$bin" ] || { echo "Belum ada $bin. Jalankan dulu: cargo build --release" >&2; exit 1; }
versi=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
keluar=${1:-target/kancil_${versi}_${arch}.deb}
r=$(mktemp -d)
trap 'rm -rf "$r"' EXIT
lisensi=${LISENSI:-}
[ -n "$lisensi" ] || { lisensi="$r.txt"; trap 'rm -rf "$r" "$r.txt"' EXIT; python3 scripts/licenses.py "$lisensi"; }
chmod 755 "$r"

install -Dm755 "$bin" "$r/usr/bin/kancil"
install -Dm644 packaging/kancil.desktop "$r/usr/share/applications/kancil.desktop"
for s in 16 24 32 48 64 128 256 512; do
  install -Dm644 "assets/icons/$s.png" "$r/usr/share/icons/hicolor/${s}x${s}/apps/kancil.png"
done
install -Dm644 assets/icons/kancil.svg "$r/usr/share/icons/hicolor/scalable/apps/kancil.svg"

doc="$r/usr/share/doc/kancil"
install -d "$doc"
{ cat LICENSE; echo; cat "$lisensi"; } > "$doc/copyright"
printf 'kancil (%s) stable; urgency=low\n\n  * Lihat https://github.com/prayogisatya-ofc/kancil/releases\n\n -- Kancil <noreply@localhost>  %s\n' "$versi" "$(LC_ALL=C date -R)" | gzip -9n > "$doc/changelog.gz"
install -m644 docs/user-guide.md "$doc/user-guide.md"
chmod 644 "$doc/copyright" "$doc/changelog.gz"

install -d "$r/DEBIAN"
cat > "$r/DEBIAN/control" <<C
Package: kancil
Version: $versi
Architecture: $arch
Maintainer: ${MAINTAINER:-Kancil <noreply@localhost>}
Installed-Size: $(du -k -s "$r/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libgl1, libegl1, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxrender1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-egl1, libfontconfig1, libdbus-1-3
Recommends: git, ca-certificates, xdg-desktop-portal, xdg-desktop-portal-gtk | xdg-desktop-portal-backend
Homepage: https://github.com/prayogisatya-ofc/kancil
Section: devel
Priority: optional
Description: API client ringan untuk collection Bruno
 Kancil membuka, mengubah, dan menjalankan collection Bruno (.bru dan
 OpenCollection YAML), lengkap dengan environment, script, dan test.
 .
 Semua perintah Git sehari-hari tersedia lewat tampilan aplikasi: commit,
 push, pull, branch, stash, dan penyelesaian konflik.
C
( cd "$r" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums )
chmod 644 "$r/DEBIAN/control" "$r/DEBIAN/md5sums"
dpkg-deb --root-owner-group -Zxz --build "$r" "$keluar"
