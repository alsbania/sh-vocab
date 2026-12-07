#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""本地构建：等价的 trunk build（cargo + wasm-bindgen + 组装 dist）。

为什么不用 trunk：这台 Windows 机器的用户目录 ACL 有问题，
trunk 在 `%USERPROFILE%` 下建缓存目录被拒（os error 5），换 HOME 又会让它找不到项目目录。
CI（ubuntu）上照旧走 `trunk build`，这个脚本只服务本地。

用法：
    python tools/build_local.py            # release（慢，产物小）
    python tools/build_local.py --debug    # debug（快，产物大）
然后 `python tools/build_local.py --serve` 起 http://localhost:8080
"""
import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
WB = ROOT / "tools" / "bin" / "wasm-bindgen.exe"


def run(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd))
    return subprocess.run(cmd, cwd=ROOT, check=True, **kw)


def cargo_build(debug: bool):
    profile = "debug" if debug else "release"
    run(["cargo", "build", "--target", "wasm32-unknown-unknown", "--profile", profile])


def wasm_bindgen(debug: bool):
    profile = "debug" if debug else "release"
    wasm = ROOT / "target" / "wasm32-unknown-unknown" / profile / "sh-vocab.wasm"
    if not wasm.exists():
        sys.exit(f"找不到 {wasm}，先跑 cargo build")
    out = DIST / "pkg"
    out.mkdir(parents=True, exist_ok=True)
    run([str(WB), str(wasm), "--out-dir", str(out), "--target", "web", "--no-typescript"])


def assemble(debug: bool):
    # index.html：把 trunk 的 data-trunk 指令换成真实引用
    html = (ROOT / "index.html").read_text(encoding="utf-8")
    lines = []
    for line in html.splitlines():
        if "data-trunk" in line:
            if 'rel="css"' in line:
                lines.append('  <link rel="stylesheet" href="main.css" />')
            continue
        lines.append(line)
    html = "\n".join(lines)
    html = html.replace(
        "</body>",
        '  <script type="module">\n'
        '    import init from "./pkg/sh-vocab.js";\n'
        '    init();\n'
        "  </script>\n</body>",
    )
    (DIST / "index.html").write_text(html, encoding="utf-8")

    shutil.copy2(ROOT / "style" / "main.css", DIST / "main.css")
    for name in ("manifest.webmanifest", "sw.js", "icon-192.png", "icon-512.png"):
        shutil.copy2(ROOT / "static" / name, DIST / name)

    target = DIST / "data"
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(ROOT / "data", target)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--debug", action="store_true")
    ap.add_argument("--serve", action="store_true", help="构建后起本地服务器")
    ap.add_argument("--port", type=int, default=8080)
    args = ap.parse_args()

    if not WB.exists():
        sys.exit(f"缺少 {WB}（wasm-bindgen CLI 0.2.130）")

    cargo_build(args.debug)
    wasm_bindgen(args.debug)
    assemble(args.debug)
    total = sum(f.stat().st_size for f in DIST.rglob("*") if f.is_file())
    print(f"dist/ 就绪，共 {total/1024/1024:.1f} MB")

    if args.serve:
        run([sys.executable, "-m", "http.server", str(args.port), "--directory", str(DIST)])


if __name__ == "__main__":
    main()
