"""Every library that the packaged programs load must be in the package or
be part of Windows itself. A developer PC and a CI runner have the Visual C++
runtime; a user's PC may not.

    python check_imports.py FOLDER"""
import os
import re
import sys
from pathlib import Path

import pefile

folder = Path(sys.argv[1])
own = {p.name.lower() for p in folder.iterdir()}
system = Path(os.environ["SystemRoot"]) / "System32"
extra = re.compile(r"^(vcruntime|msvcp|concrt|vcomp|mfc)\d", re.I)
# comes with the graphics driver; only allowed when the program starts without it
OPTIONAL = {"vulkan-1.dll"}
bad = []
for p in sorted(folder.iterdir()):
    if p.suffix.lower() not in (".exe", ".dll"):
        continue
    pe = pefile.PE(str(p), fast_load=True)
    pe.parse_data_directories(directories=[
        pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],
        pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"],
    ])
    names = {e.dll.decode().lower() for k in ("DIRECTORY_ENTRY_IMPORT", "DIRECTORY_ENTRY_DELAY_IMPORT") for e in getattr(pe, k, [])}
    print(f"{p.name}: {' '.join(sorted(names))}")
    delayed = {e.dll.decode().lower() for e in getattr(pe, "DIRECTORY_ENTRY_DELAY_IMPORT", [])}
    for n in names - own - (OPTIONAL & delayed):
        if extra.match(n) or not (n.startswith("api-ms-win-") or (system / n).exists()):
            bad.append(f"{p.name} needs {n}")
if bad:
    sys.exit("missing from the package:\n" + "\n".join(bad))
print("ok: nothing outside the package and Windows")
