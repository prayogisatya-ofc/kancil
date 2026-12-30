#!/usr/bin/env python3
"""Tulis lisensi semua komponen yang ikut di dalam aplikasi ke satu berkas."""
import json, subprocess, sys
from pathlib import Path

akar = Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version=1", "--locked"], cwd=akar, check=True, capture_output=True, text=True).stdout)
garis = "\n\n" + "-" * 78 + "\n"
isi = ["Kancil dibuat dengan komponen berikut. Masing-masing memakai lisensinya sendiri.\n"]
for f in sorted((akar / "assets/licenses").iterdir()):
    isi.append(f"{garis}{f.stem}\n\n{f.read_text(errors='replace').strip()}")
sudah = {}
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if not p["source"]:
        continue
    d = Path(p["manifest_path"]).parent
    teks = [f.read_text(errors="replace").strip() for f in sorted(d.iterdir()) if f.is_file() and f.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense"))]
    kepala = f"{garis}{p['name']} {p['version']}  ({p['license'] or 'lihat teks'})\n"
    if p.get("repository"):
        kepala += p["repository"] + "\n"
    for t in teks:
        if t in sudah:
            kepala += f"\nTeks lisensinya sama dengan {sudah[t]}.\n"
        else:
            sudah[t] = f"{p['name']} {p['version']}"
            kepala += "\n" + t + "\n"
    isi.append(kepala)
Path(sys.argv[1]).write_text("".join(isi) + "\n")
