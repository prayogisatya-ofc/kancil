#!/bin/sh
# Pasang Kancil untuk user ini saja, tanpa sudo.
# Lepas lagi dengan: ./pasang.sh --lepas
set -e
cd "$(dirname "$0")"
bin="$HOME/.local/bin/kancil"
ikon="$HOME/.local/share/icons/hicolor/256x256/apps/kancil.png"
menu="$HOME/.local/share/applications/kancil.desktop"
if [ "${1:-}" = "--lepas" ]; then
  rm -f "$bin" "$ikon" "$menu"
  echo "Kancil sudah dilepas. Collection dan pengaturan tidak dihapus."
  exit 0
fi
install -Dm755 kancil "$bin"
install -Dm644 kancil.png "$ikon"
install -Dm644 kancil.desktop "$menu"
sed -i "s|^Exec=.*|Exec=\"$bin\" %f|" "$menu"
echo "Terpasang. Buka lewat menu aplikasi, atau jalankan: $bin"
