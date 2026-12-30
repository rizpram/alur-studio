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
    p = subprocess.Popen([app, "--transcribe-offline", model, sound, where], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                         env={**os.environ, "GGML_VK_DISABLE_COOPMAT2": "1"})
    try:
        out = p.communicate(timeout=420)[0]
    except subprocess.TimeoutExpired:
        p.kill()
        out = p.communicate()[0]
        print(f"{where}: did not finish in time", flush=True)
    lines = [json.loads(x) for x in out.decode().splitlines()]
    code = p.returncode
    words = next((x["words"] for x in lines if "words" in x), [])
    text = " ".join(w[2] for w in words)
    ok = "tumpah di atas tanggul" in text and all(a[1] <= b[0] for a, b in zip(words, words[1:]))
    good += ok
    print([x for x in lines if not {"words", "progress"} & set(x)])
    print(f"{where}: exit {code}, {time.time() - start:.0f} s, {'ok' if ok else lines[-1:]}: {text}", flush=True)
# the editor falls back to the processor when the graphics card gives up
sys.exit(0 if good and ok else 1)
