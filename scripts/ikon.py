#!/usr/bin/env python3
"""Buat assets/icons.ttf dan src/ui/icons.rs dari Tabler Icons.

Pakai:
    npm pack @tabler/icons-webfont && tar xzf tabler-icons-webfont-*.tgz
    pip install fonttools
    scripts/ikon.py package

Hanya ikon di bawah ini yang ikut, supaya aplikasinya tetap kecil.
"""
import json, re, subprocess, sys
from pathlib import Path

NAMA = """
adjustments-horizontal alert-circle alert-triangle align-left archive arrow-back-up arrow-down arrow-up
arrows-diagonal arrows-diagonal-minimize-2 arrows-shuffle box braces brand-github brush bug check cherry
chevron-down chevron-right chevron-up circle-check circle-x clock cloud-upload copy device-floppy
dots dots-vertical download external-link eye eye-off file file-plus file-text folder
folder-open folder-plus git-branch git-compare git-fork git-merge history key layout-columns layout-rows link
list lock lock-open minus moon note pencil player-play player-stop plus refresh rotate search send settings
shield-check sitemap sun switch-horizontal tag terminal-2 trash upload user variable world x
""".split()

paket, akar = Path(sys.argv[1]), Path(__file__).resolve().parent.parent
css = (paket / "dist/tabler-icons-300-outline.css").read_text()
kode = dict(re.findall(r'\.ti-([a-z0-9-]+):before\s*{\s*content:\s*"\\([0-9a-f]+)"', css))
hilang = [n for n in NAMA if n not in kode]
if hilang:
    sys.exit("Tidak ada di paket ini: " + ", ".join(hilang))
# tanda "jangan diluruskan otomatis", supaya bentuk ikon tidak berubah di ukuran kecil
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables.ttProgram import Program


def tanpa_hint(berkas):
    f = TTFont(berkas)
    f["prep"] = newTable("prep")
    f["prep"].program = Program()
    f["prep"].program.fromAssembly(["PUSHW[ ]", "511", "SCANCTRL[ ]", "PUSHB[ ]", "4", "SCANTYPE[ ]"])
    f["maxp"].maxStackElements = max(getattr(f["maxp"], "maxStackElements", 0), 1)
    f.save(berkas)


versi = json.loads((paket / "package.json").read_text())["version"]
subprocess.run([sys.executable, "-m", "fontTools.subset", str(paket / "dist/fonts/tabler-icons-300-outline.ttf"),
    "--unicodes=" + ",".join(kode[n] for n in NAMA), "--no-hinting", "--desubroutinize", "--layout-features=",
    "--name-IDs=0,1,2,13", f"--output-file={akar / 'assets/icons.ttf'}"], check=True)
tanpa_hint(akar / "assets/icons.ttf")
baris = [f"// Dibuat oleh scripts/ikon.py dari Tabler Icons {versi} (MIT). Jangan diubah dengan tangan."]
baris += [f'pub const {n.upper().replace("-", "_")}: &str = "\\u{{{kode[n]}}}";' for n in NAMA]
(akar / "src/ui/icons.rs").write_text("\n".join(baris) + "\n")
(akar / "assets/licenses/Tabler-Icons-MIT.txt").write_text((paket / "LICENSE").read_text())
