#!/usr/bin/env bash
# Builds the release files into dist/: .deb and .tar.gz for Linux x64, and
# licences and checksums. Give the path of a built kancil.exe to get the
# installer and the .zip for Windows x64 as well. That needs makensis.
set -euo pipefail
cd "$(dirname "$0")/.."
exe=${1:-}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=dist; rm -rf "$out"; mkdir -p "$out"
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cargo build --release --locked
python3 scripts/licenses.py "$out/THIRD_PARTY_LICENSES.txt"

LISENSI="$out/THIRD_PARTY_LICENSES.txt" packaging/buat-deb.sh "$out/kancil_${version}_amd64.deb"
t="$work/kancil-$version"; mkdir "$t"
cp target/release/kancil packaging/kancil.desktop packaging/pasang.sh LICENSE docs/user-guide.md "$out/THIRD_PARTY_LICENSES.txt" "$t"
cp assets/icons/256.png "$t/kancil.png"
tar -C "$work" --owner=0 --group=0 -czf "$out/kancil-$version-linux-x64.tar.gz" "kancil-$version"

if [ -n "$exe" ]; then
  z="$work/win"; mkdir "$z"
  cp "$exe" "$z/kancil.exe"; cp LICENSE docs/user-guide.md "$out/THIRD_PARTY_LICENSES.txt" "$z"
  python3 -c 'import shutil,sys; shutil.make_archive(sys.argv[1],"zip",sys.argv[2])' "$out/kancil-$version-windows-x64-portable" "$z"
  makensis -V2 -DVERSI="$version" -DISI="$z" -DKELUAR="$PWD/$out/kancil-$version-windows-x64-installer.exe" packaging/pemasang.nsi
fi
(cd "$out" && sha256sum -- * > "$work/SUMS" && mv "$work/SUMS" SHA256SUMS && cat SHA256SUMS && ls -l)
