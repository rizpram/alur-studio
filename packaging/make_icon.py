"""Draw the placeholder app icon: two clips of a timeline and the playhead,
in the colours of DESIGN.md. Run with Pillow installed; the results are
committed, so a build does not need this."""
from pathlib import Path

from PIL import Image, ImageDraw

out = Path(__file__).resolve().parent.parent / "crates/alur-app/icons"
S = 4
im = Image.new("RGBA", (1024 * S, 1024 * S), (0, 0, 0, 0))
d = ImageDraw.Draw(im)


def box(x0, y0, x1, y1, r, fill):
    d.rounded_rectangle([v * S for v in (x0, y0, x1, y1)], r * S, fill=fill)


# macOS icons keep a margin of about 100 px around the plate
box(100, 100, 924, 924, 184, "#232323")
box(196, 316, 600, 488, 28, "#7896b4")
box(424, 536, 828, 708, 28, "#6f9a82")
box(490, 212, 534, 812, 22, "#f2b233")
im = im.resize((1024, 1024), Image.LANCZOS)

im.resize((512, 512), Image.LANCZOS).save(out / "icon.png")
im.save(out / "icon.icns")
# Windows icons use the full square
full = im.crop((84, 84, 940, 940)).resize((256, 256), Image.LANCZOS)
full.save(out / "icon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
