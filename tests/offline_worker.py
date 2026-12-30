"""Start the app the way the editor does for an offline transcript, on the
graphics card if there is one and then on the processor, and check the words.

    python3 offline_worker.py <app> <model> <sound>
"""
import json
import os
import subprocess
import sys
import time

app, model, sound = sys.argv[1:4]
if os.name == "nt":
    app += ".exe"
good = 0
for where in ("gpu", "cpu"):
    start = time.time()
    p = subprocess.Popen([app, "--transcribe-offline", model, sound, where], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    lines = [json.loads(x) for x in p.stdout.read().decode().splitlines()]
    code = p.wait()
    words = next((x["words"] for x in lines if "words" in x), [])
    text = " ".join(w[2] for w in words)
    ok = "tumpah di atas tanggul" in text and all(a[1] <= b[0] for a, b in zip(words, words[1:]))
    good += ok
    print(f"{where}: exit {code}, {time.time() - start:.0f} s, {'ok' if ok else lines[-1:]}: {text}", flush=True)
# the editor falls back to the processor when the graphics card gives up
sys.exit(0 if good and ok else 1)
