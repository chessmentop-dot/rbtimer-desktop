#!/usr/bin/env python3
"""RBTimer Desktop — prepare the desktop UI from the original rbtimer.html.

What it does:
  1. copies the original app to ui/index.html with three patches:
       • Google Fonts <link> tags  -> local fonts/fonts.css (fully offline)
       • PWA service-worker block  -> removed (not applicable inside Tauri)
       • desktop bridge            -> <script src="./bridge.js"> before </body>
  2. downloads the Vazirmatn woff2 subsets and writes fonts/fonts.css locally.

Usage:
  python3 prepare_ui.py <path-to-original-rbtimer.html> <output-ui-dir>
"""
import re
import sys
import pathlib
import urllib.request

UA = {"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
                    "(KHTML, like Gecko) Chrome/120.0 Safari/537.36"}

FONT_LINKS = """  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Vazirmatn:wght@100..900&display=swap">"""

PWA_BLOCK = """/* PWA */
if ('serviceWorker' in navigator && location.protocol !== 'file:') {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('sw.js').catch(err => {
      console.warn('[rbtimer] service worker registration skipped:', err.message);
    });
  });
}"""

BRIDGE_TAG = '<script src="./bridge.js"></script>'


def fetch_fonts(ui: pathlib.Path) -> None:
    fdir = ui / "fonts"
    fdir.mkdir(parents=True, exist_ok=True)
    url = "https://fonts.googleapis.com/css2?family=Vazirmatn:wght@100..900&display=swap"
    css = urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=30).read().decode("utf-8")

    urls: list[str] = []

    def repl(m: re.Match) -> str:
        u = m.group(1)
        if u not in urls:
            urls.append(u)
        return f"url(./vazirmatn-{urls.index(u)}.woff2)"

    local_css = re.sub(r"url\((https://[^)]+\.woff2)\)", repl, css)
    for i, u in enumerate(urls):
        data = urllib.request.urlopen(urllib.request.Request(u, headers=UA), timeout=30).read()
        (fdir / f"vazirmatn-{i}.woff2").write_bytes(data)
    (fdir / "fonts.css").write_text(local_css, encoding="utf-8")
    print(f"fonts: {len(urls)} subset(s) -> {fdir}")


def main() -> None:
    src = pathlib.Path(sys.argv[1])
    ui = pathlib.Path(sys.argv[2])
    ui.mkdir(parents=True, exist_ok=True)

    html = src.read_text(encoding="utf-8")

    assert FONT_LINKS in html, "font link block not found (upstream changed?)"
    html = html.replace(FONT_LINKS, '  <link rel="stylesheet" href="./fonts/fonts.css">')

    marker = "</style>"
    assert marker in html, "closing style tag not found"
    html = html.replace(marker, marker + '\n  <link rel="stylesheet" href="./desktop.css">', 1)

    assert PWA_BLOCK in html, "PWA block not found (upstream changed?)"
    html = html.replace(PWA_BLOCK, "/* [desktop] PWA service worker is not applicable — the Tauri shell handles this */")

    if BRIDGE_TAG not in html:
        marker = "</script>\n</body>"
        assert marker in html, "closing script/body marker not found"
        html = html.replace(marker, "</script>\n\n" + BRIDGE_TAG + "\n</body>", 1)

    (ui / "index.html").write_text(html, encoding="utf-8")
    fetch_fonts(ui)
    print("ui ready:", ui)


if __name__ == "__main__":
    main()
