import json, os, re, subprocess, sys
from PIL import Image

CHROME = r"C:/Users/Alsbania/AppData/Local/ms-playwright/chromium-1243/chrome-win64/chrome.exe"
BASE = "file:///E:/dsh%20project/english/sh-vocab/design-demos/master.html"
OUT = r"E:/dsh project/english/sh-vocab/design-demos/.shots"
FLAGS = ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars"]


def run(args, timeout=60):
    return subprocess.run([CHROME] + FLAGS + args, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=timeout)


def probe(hash_, win="900,1000"):
    r = run(["--window-size=" + win, "--force-device-scale-factor=2",
             "--virtual-time-budget=1500", "--dump-dom", BASE + "#probe=" + hash_])
    m = re.search(r"<title>PROBE (\{.*?\})</title>", r.stdout or "")
    if not m:
        raise SystemExit("probe failed: " + (r.stdout or r.stderr)[:400])
    return json.loads(m.group(1))


def shot(hash_, name, win="900,1000"):
    info = probe(hash_, win)
    png = os.path.join(OUT, name + ".png")
    r = run(["--window-size=" + win, "--force-device-scale-factor=2",
             "--virtual-time-budget=1500", "--screenshot=" + png, BASE + "#probe=" + hash_])
    if not os.path.exists(png):
        raise SystemExit("no png: " + (r.stderr or "")[:400])
    im = Image.open(png)
    scale = im.size[0] / info["vw"]          # png px per CSS px
    l, t, w, h = [float(x) for x in info["stage"].split(",")]
    box = (round(l * scale), round(t * scale),
           round((l + w) * scale), round((t + h) * scale))
    im.crop(box).resize((780, 1688), Image.LANCZOS).save(png)
    print(name, info, "->", os.path.getsize(png), "bytes")


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for h in (sys.argv[1:] or ["home", "card", "card-back", "wrong"]):
        shot(h, h)
