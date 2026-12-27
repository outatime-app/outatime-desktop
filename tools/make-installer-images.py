"""Draws the pictures of the installer (installer/wizard-*.bmp) from the logo in assets/svg.

Needs Pillow and Microsoft Edge:  python tools/make-installer-images.py
Inno Setup picks the size closest to the screen's scaling: 100, 150 and 200 %.
"""
import pathlib
import subprocess
import tempfile

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
MARK = (ROOT / "assets/svg/mark.svg").as_uri()
FONT = (ROOT / "assets/fonts/RacingSansOne-Regular.ttf").as_uri()

# The picture beside the last page: the arrows of the logo over large blue ones, on the dark blue.
FIRST, SECOND = "M15 17L30 32L15 47", "M34 17L49 32L34 47"
SIDE = f"""<style>@font-face {{ font-family: Racing; src: url({FONT}) }}
body {{ margin: 0; background: #0F1B2D; overflow: hidden }}
svg {{ position: absolute; left: 0; top: 0 }}
b {{ position: absolute; left: 18px; top: 278px; font: 21px/1.2 Racing; color: #fff }}</style>
<svg width="164" height="314" fill="none" stroke-width="8.5" stroke-linecap="round" stroke-linejoin="round">
<path d="{FIRST}{SECOND}" stroke="#3D4FC4" transform="translate(92 131) scale(5) translate(-32 -32)"/>
<g transform="translate(52 131) scale(1.7) translate(-32 -32)"><path d="{FIRST}" stroke="#FFC233"/><path d="{SECOND}" stroke="#FFFFFF"/></g></svg><b>OUTATIME</b>"""
# The small one at the top of the other pages, which are white.
CORNER = f'<style>body {{ margin: 0; background: #fff }} img {{ position: absolute; left: 4px; top: 4px; width: 47px }}</style><img src="{MARK}">'


def draw(html: str, width: int, height: int, name: str) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        page, shot = pathlib.Path(tmp, "p.html"), pathlib.Path(tmp, "p.png")
        page.write_text("<!DOCTYPE html>" + html, encoding="utf8")
        for scale in (100, 150, 200):
            # A window has a smallest size, so the picture is cut out of a larger one.
            subprocess.run([EDGE, "--headless", "--disable-gpu", "--hide-scrollbars", f"--user-data-dir={tmp}/profile", "--allow-file-access-from-files",
                            f"--force-device-scale-factor={scale / 100}", "--window-size=700,700", f"--screenshot={shot}", page.as_uri()], check=True, capture_output=True, timeout=60)
            size = (round(width * scale / 100), round(height * scale / 100))
            Image.open(shot).convert("RGB").crop((0, 0, *size)).save(ROOT / "installer" / f"{name}-{scale}.bmp")


if __name__ == "__main__":
    draw(SIDE, 164, 314, "wizard-side")
    draw(CORNER, 55, 55, "wizard-corner")
