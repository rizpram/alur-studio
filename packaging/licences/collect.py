"""Write the licence folder that goes into the installer.

    python collect.py OUT --ffmpeg-program PATH --ffmpeg-source TEXT_FILE [--ffmpeg-licence FILE ...]

GPL section 6: whoever gets the binary must be able to get the matching
source, so SUMBER-KODE.txt names the exact commit and FFmpeg build."""
import argparse
import json
import os
import shutil
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[2]
a = argparse.ArgumentParser()
a.add_argument("out", type=Path)
a.add_argument("--ffmpeg-program", required=True)
a.add_argument("--ffmpeg-source", required=True, type=Path)
a.add_argument("--ffmpeg-licence", nargs="*", default=[], type=Path)
a = a.parse_args()
a.out.mkdir(parents=True, exist_ok=True)

shutil.copy(root / "LICENSE", a.out / "GPL-3.0.txt")
for where in ("alur-app/ui", "alur-media"):
    for f in (root / "crates" / where / "fonts").glob("OFL*.txt"):
        shutil.copy(f, a.out / f"HURUF-{where.split('/')[0]}-{f.name}")
# whisper.cpp comes inside the whisper-rs-sys crate, under its own licence
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1"], cwd=root, text=True, encoding="utf-8"))
for p in meta["packages"]:
    if p["name"] == "whisper-rs-sys":
        shutil.copy(Path(p["manifest_path"]).parent / "whisper.cpp/LICENSE", a.out / "whisper.cpp-LICENSE.txt")
for f in a.ffmpeg_licence:
    shutil.copy(f, a.out / f.name)

commit = os.environ.get("ALUR_COMMIT") or subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
version = subprocess.check_output([a.ffmpeg_program, "-hide_banner", "-version"], text=True, encoding="utf-8")
if "--enable-gpl" not in version or "--enable-nonfree" in version:
    raise SystemExit("this FFmpeg build does not fit the licence decision (ADR-0003):\n" + version)

(a.out / "SUMBER-KODE.txt").write_text(f"""Alur Studio adalah perangkat lunak bebas dengan lisensi GPL versi 3 atau lebih baru
(lihat GPL-3.0.txt). Tidak ada jaminan. Kode sumber lengkap untuk versi ini:

  https://github.com/rizpram/alur-studio/tree/{commit}
  https://github.com/rizpram/alur-studio/archive/{commit}.zip

Skrip pembuat installer ada di folder packaging/ dan .github/workflows/package.yml
di dalam kode yang sama.

FFmpeg
------
Aplikasi ini memakai FFmpeg (https://ffmpeg.org) dengan lisensi GPL versi 3,
tanpa perubahan dari kami.

{a.ffmpeg_source.read_text(encoding="utf-8").strip()}

{version.strip()}
""", encoding="utf-8")

about = os.environ.get("CARGO_ABOUT", "cargo-about")
subprocess.check_call([about, "generate", "--locked", "--fail", "-c", str(root / "packaging/licences/about.toml"),
                       "-m", str(root / "crates/alur-app/Cargo.toml"), "-o", str(a.out / "PUSTAKA-RUST.txt"),
                       str(root / "packaging/licences/about.hbs")], cwd=root)
size = (a.out / "PUSTAKA-RUST.txt").stat().st_size
if size < 50_000:
    raise SystemExit(f"licence list is suspiciously small: {size} bytes")
print("licences:", sorted(p.name for p in a.out.iterdir()))
