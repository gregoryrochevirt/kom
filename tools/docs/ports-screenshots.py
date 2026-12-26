"""Captures de la page Ports (docs/ports.html, composant Ports v2) pour le README : docs/screenshots/ports-en-light.png
et ports-fr-dark.png (1440 px, Chromium sans écran, Playwright ; PLAYWRIGHT_CHROMIUM=<chemin> accepté).
Usage : python tools/docs/ports-screenshots.py"""
import os
from playwright.sync_api import sync_playwright
ICI = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
src, out = os.path.join(ICI, "docs", "ports.html"), os.path.join(ICI, "docs", "screenshots")
with sync_playwright() as p:
    b = p.chromium.launch(executable_path=os.environ.get("PLAYWRIGHT_CHROMIUM") or None)
    for lang, theme, name in (("en", "clair", "ports-en-light"), ("fr", "sombre", "ports-fr-dark")):
        pg = b.new_page(viewport={"width": 1440, "height": 900})
        pg.goto("file://" + src)
        pg.click(f'[data-lg="{lang}"]')
        pg.click(f'[data-th="{theme}"]')
        pg.screenshot(path=f"{out}/{name}.png", full_page=True)
        pg.close()
    b.close()
