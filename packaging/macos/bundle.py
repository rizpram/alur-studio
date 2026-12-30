"""Put FFmpeg into a Tauri .app, sign it ad hoc and make a .dmg.

    python3 bundle.py APP LICENCES OUT.dmg

Copies every non-system library that the programs load, from Homebrew, into
Contents/Frameworks and rewrites the references."""
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

app, licences, dmg = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
MIN_OS = (15, 0)
macos, frameworks = app / "Contents/MacOS", app / "Contents/Frameworks"
frameworks.mkdir(exist_ok=True)


def sh(*a):
    return subprocess.run([str(x) for x in a], check=True, capture_output=True, text=True).stdout


def brew(formula):
    return Path(sh("brew", "--prefix", formula).strip())


def deps(f):
    own = sh("otool", "-D", f).splitlines()[1:]
    return [n for n in re.findall(r"^\t(.+?) \(compat", sh("otool", "-L", f), re.M) if n not in own]


def rpaths(f):
    return re.findall(r"cmd LC_RPATH\n.*\n\s+path (.+?) \(offset", sh("otool", "-l", f))


def is_system(n):
    return n.startswith(("/usr/lib/", "/System/"))


def locate(name, origin, program):
    """The file that a load command of `origin` (its original place) means."""
    def fill(s):
        return s.replace("@loader_path", str(origin.parent)).replace("@executable_path", str(program.parent))
    tries = [fill(name)]
    if name.startswith("@rpath/"):
        tries = [f"{fill(r)}/{name[7:]}" for r in rpaths(origin)] + [f"{origin.parent}/{name[7:]}", f"/opt/homebrew/lib/{name[7:]}"]
    for t in tries:
        if Path(t).exists():
            return Path(t).resolve()
    raise SystemExit(f"{origin}: cannot find {name}")


for tool in ("ffmpeg", "ffprobe"):
    shutil.copy(brew("ffmpeg") / "bin" / tool, macos / tool)

placed = {}  # name in Frameworks -> original file
work = [(p, p if p.name.startswith("alur") else (brew("ffmpeg") / "bin" / p.name).resolve()) for p in sorted(macos.iterdir())]


def place(original, name):
    if name in placed:
        if placed[name] != original:
            raise SystemExit(f"two libraries named {name}: {placed[name]} and {original}")
        return
    placed[name] = original
    copy = frameworks / name
    shutil.copy(original, copy)
    work.append((copy, original))


while work:
    copy, original = work.pop()
    copy.chmod(0o755)
    args = []
    for n in deps(copy):
        if is_system(n):
            continue
        name = Path(n).name
        place(locate(n, original, original), name)
        args += ["-change", n, f"@executable_path/../Frameworks/{name}"]
    for r in rpaths(copy):
        args += ["-delete_rpath", r]
    if copy.parent == frameworks:
        args += ["-id", f"@rpath/{copy.name}"]
    if args:
        sh("install_name_tool", *args, copy)
    # sdl2-compat opens SDL3 by name when it is loaded, and aborts without it
    if copy.name.startswith("libSDL2"):
        place((brew("sdl3") / "lib/libSDL3.0.dylib").resolve(), "libSDL3.dylib")

files = sorted(macos.iterdir()) + sorted(frameworks.iterdir())
for f in files:
    left = [n for n in deps(f) if not is_system(n) and not n.startswith("@executable_path/../Frameworks/")]
    if left:
        raise SystemExit(f"{f} still needs {left}")
    m = re.search(r"minos (\d+)\.(\d+)", sh("vtool", "-show-build", f))
    if m and tuple(map(int, m.groups())) > MIN_OS:
        raise SystemExit(f"{f} needs macOS {m[1]}.{m[2]}")
    print(f"{f.stat().st_size / 1e6:7.1f} MB  {f.relative_to(app)}  min macOS {m and m[0][6:]}")

shutil.copytree(licences, app / "Contents/Resources/lisensi", dirs_exist_ok=True)
# Apple Silicon runs nothing without a signature; "-" is one without an identity
for f in files[::-1]:
    sh("codesign", "--force", "--sign", "-", f)
sh("codesign", "--force", "--sign", "-", app)
sh("codesign", "--verify", "--deep", "--strict", app)

with tempfile.TemporaryDirectory() as t:
    t = Path(t)
    sh("ditto", app, t / app.name)
    (t / "Applications").symlink_to("/Applications")
    shutil.copytree(licences, t / "Lisensi")
    shutil.copy(Path(__file__).with_name("Cara membuka.txt"), t)
    dmg.unlink(missing_ok=True)
    sh("hdiutil", "create", "-volname", "Alur Studio", "-srcfolder", t, "-format", "ULFO", "-ov", dmg)
print(f"{dmg}: {dmg.stat().st_size / 1e6:.0f} MB")
