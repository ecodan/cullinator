#!/usr/bin/env python3
"""Browser smoke test for the Studio UI.

Starts `cull serve` on a small synthetic shoot with an isolated home (real settings and photos
are never touched), drives it with Playwright in headless Chrome, and checks the behaviours that
broke during development: view switching, marks, the Library drawer, the two flows, Escape
layering, Enter/Space on focused buttons, filter chips, and console errors.

    pip install playwright   # once; uses your installed Chrome, else Playwright's Chromium
    cargo build --release -p cullinator-cli
    python3 scripts/ui-smoke.py [--headed] [--keep-shots DIR]

Exit code 0 when every check passes. The desktop window (WebKit) is not covered; see the PR notes.
"""
import argparse
import re
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Callable, List, Tuple

from PIL import Image
from playwright.sync_api import Page, Playwright, sync_playwright

ROOT: Path = Path(__file__).resolve().parent.parent
CULL: Path = ROOT / "target" / "release" / "cull"
FOLDERS: Tuple[str, str] = ("100CANON", "101NIKON")
PER_FOLDER: int = 6

results: List[Tuple[str, bool, str]] = []


def make_shoot(root: Path) -> None:
    """Twelve small JPEGs in two camera folders; distinct colours so tiles differ."""
    n: int = 0
    for folder in FOLDERS:
        (root / folder).mkdir(parents=True)
        for _ in range(PER_FOLDER):
            n += 1
            Image.new("RGB", (900, 600), ((n * 53) % 256, (n * 97) % 256, (n * 29) % 256)).save(root / folder / f"IMG_{n:04d}.JPG", quality=80)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def start_server(shoot: Path, home: Path) -> Tuple[subprocess.Popen, str]:
    if not CULL.exists():
        sys.exit(f"{CULL} not found; run: cargo build --release -p cullinator-cli")
    env: dict = {"CULLINATOR_HOME": str(home), "CULLINATOR_NO_ANALYSIS": "1", "PATH": "/usr/bin:/bin"}
    proc: subprocess.Popen = subprocess.Popen(
        [str(CULL), "serve", str(shoot), "--port", str(free_port())], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    assert proc.stdout is not None
    deadline: float = time.time() + 30
    while time.time() < deadline:
        line: str = proc.stdout.readline()
        m = re.search(r"http://127\.0\.0\.1:\d+/\?token=\S+", line)
        if m:
            return proc, m.group(0)
        if proc.poll() is not None:
            break
    proc.kill()
    sys.exit("cull serve did not print its URL")


def check(name: str, fn: Callable[[], None]) -> None:
    try:
        fn()
        results.append((name, True, ""))
    except Exception as e:  # noqa: BLE001 - a failed check is reported, not raised
        results.append((name, False, str(e).strip().splitlines()[0] if str(e).strip() else type(e).__name__))


def expect(cond: bool, message: str) -> None:
    if not cond:
        raise AssertionError(message)


def launch(p: Playwright, headed: bool):
    try:
        return p.chromium.launch(channel="chrome", headless=not headed)
    except Exception:  # noqa: BLE001 - no installed Chrome: fall back to Playwright's Chromium
        return p.chromium.launch(headless=not headed)


def view_of(page: Page) -> str:
    """The Cull view: the pressed button in the layout switch."""
    return page.evaluate("""() => {
      const b = document.querySelector('.seg [aria-pressed="true"]');
      return b ? b.textContent.trim() : '';
    }""")


def wait_view(page: Page, name: str) -> None:
    page.wait_for_function(
        "n => { const b = document.querySelector('.seg [aria-pressed=\"true\"]'); return b && b.textContent.trim() === n; }", arg=name, timeout=4000)


def left_mode(page: Page) -> str:
    cls: str = page.get_attribute("#left", "class") or ""
    for mode in ("floating", "pinned"):
        if mode in cls.split():
            return mode
    return "closed"


def press(page: Page, key: str) -> None:
    page.keyboard.press(key)
    page.wait_for_timeout(120)


def run(page: Page, url: str, shots: Path | None) -> None:
    errors: List[str] = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: errors.append(m.text) if m.type == "error" and "favicon" not in m.location.get("url", "") else None)
    page.set_viewport_size({"width": 1440, "height": 900})
    page.goto(url)
    page.wait_for_selector(".tile", timeout=15000)
    page.wait_for_timeout(500)

    def shot(name: str) -> None:
        if shots:
            page.screenshot(path=str(shots / f"{name}.png"))

    check("frame: rail has Import/Cull/Organize, grid shows all photos",
          lambda: expect(page.locator("#rail .railbtn").count() >= 3 and page.locator(".tile").count() == len(FOLDERS) * PER_FOLDER,
                         f"rail={page.locator('#rail .railbtn').count()} tiles={page.locator('.tile').count()}"))
    check("grid flow starts with the Library pinned", lambda: expect(left_mode(page) == "pinned", left_mode(page)))
    shot("01-grid")

    # Views: Enter opens, G goes to the grid, C compare, O superimpose, Escape steps back.
    page.locator(".tile").first.click()
    def views() -> None:
        press(page, "Enter"); wait_view(page, "Single")
        press(page, "KeyG"); wait_view(page, "Grid")
        press(page, "KeyC"); wait_view(page, "Compare")
        press(page, "Escape"); wait_view(page, "Grid")
        press(page, "KeyO"); wait_view(page, "Superimpose")
        press(page, "Escape"); wait_view(page, "Grid")
    check("views: Enter, G, C, O and Escape", views)

    # Marks.
    def marks() -> None:
        page.locator(".tile").first.click()
        press(page, "KeyA")
        expect(page.locator(".tile .badge.keep").count() == 1, "keep badge missing on the first tile")
        press(page, "ArrowRight"); press(page, "KeyD")
        expect(page.locator(".tile .badge.dump").count() == 1, "dump badge missing")
        press(page, "ArrowLeft"); press(page, "KeyU")
        expect(page.locator(".tile .badge.keep").count() == 0, "U did not clear the mark")
    check("marks: A keeps, D dumps, U clears", marks)

    def pill_without_zero() -> None:
        page.locator(".tile").first.click()
        press(page, "KeyA"); press(page, "Enter"); wait_view(page, "Single")
        shown: bool = page.evaluate("""() => [...document.querySelectorAll('.vpill .vscore')].some(e => e.offsetParent !== null)""")
        expect(not shown, "an unscored photo shows a score in the viewer pill")
        press(page, "KeyU"); press(page, "KeyG"); wait_view(page, "Grid")
    check("viewer pill hides the score of an unscored photo", pill_without_zero)

    # Library: B toggles it; the Library's folder click makes a chip, Clear removes it.
    def library_toggle() -> None:
        press(page, "KeyB")
        expect(left_mode(page) == "closed", f"B left the Library {left_mode(page)}")
        press(page, "KeyB")
        expect(left_mode(page) == "pinned", f"B did not bring back the pinned Library ({left_mode(page)})")
    check("Library: B closes and reopens it", library_toggle)

    def chips() -> None:
        total: int = page.locator(".tile").count()
        page.locator("#left").get_by_text(FOLDERS[0], exact=False).first.click()
        page.wait_for_timeout(400)
        expect(page.locator("#scope .chip").count() >= 1, "no chip after choosing a folder")
        expect(page.locator(".tile").count() == PER_FOLDER, f"{page.locator('.tile').count()} tiles in the folder, want {PER_FOLDER}")
        shot("02-folder-chip")
        page.locator("#scope .chip button, #scope .chip [role=button]").first.click()
        page.wait_for_timeout(400)
        expect(page.locator("#scope .chip").count() == 0, "chip still there after its x")
        expect(page.locator(".tile").count() == total, f"{page.locator('.tile').count()} tiles after removing the chip, want {total}")
    check("filters: a folder makes a chip; its x restores every photo", chips)

    # Flow menu: ArrowDown + Enter chooses Darkroom, which starts in Single with the Library unpinned.
    def to_darkroom() -> None:
        page.locator(".flowbtn").click()
        page.wait_for_selector('[role="menuitem"]', timeout=2000)
        press(page, "ArrowDown")
        press(page, "Enter")
        wait_view(page, "Single")
        expect("Darkroom" in (page.locator(".flowbtn").inner_text()), "flow button does not say Darkroom")
        expect(left_mode(page) == "closed", f"Darkroom should start with the Library closed, got {left_mode(page)}")
    check("flow menu: keyboard picks Darkroom (Single view, Library away)", to_darkroom)
    shot("03-darkroom")

    def g_goes_to_grid() -> None:
        press(page, "KeyG"); wait_view(page, "Grid")
        press(page, "Enter"); wait_view(page, "Single")
    check("Darkroom: G always goes to the grid", g_goes_to_grid)

    # Escape layers: an open menu closes first, then the floating Library, then it steps back a view.
    def escape_layers() -> None:
        press(page, "KeyB")
        expect(left_mode(page) == "floating", f"B in Darkroom should float the Library, got {left_mode(page)}")
        page.locator(".flowbtn").click()
        page.wait_for_selector('[role="menuitem"]', timeout=2000)
        press(page, "Escape")
        expect(page.locator('[role="menuitem"]').count() == 0, "menu still open after the first Escape")
        expect(left_mode(page) == "floating", "the first Escape closed the Library too")
        press(page, "Escape")
        expect(left_mode(page) == "closed", "the second Escape did not close the Library")
        expect(view_of(page) == "Single", f"Escape stepped back a view too early ({view_of(page)})")
    check("Escape closes the menu, then the floating Library, then steps back", escape_layers)

    def space_on_button() -> None:
        wait_view(page, "Single")
        page.locator('.seg button', has_text="Compare").focus()
        press(page, "Space")
        wait_view(page, "Compare")
    check("Space on a focused view button presses it (not 'open photo')", space_on_button)

    def back_to_grid_flow() -> None:
        page.locator(".flowbtn").click()
        page.wait_for_selector('[role="menuitem"]', timeout=2000)
        page.locator('[role="menuitem"]').first.click()
        page.wait_for_timeout(300)
        expect("Grid" in page.locator(".flowbtn").inner_text(), "did not return to the Grid flow")
    check("flow menu: mouse picks Grid again", back_to_grid_flow)

    # Other screens render and come back.
    def screens() -> None:
        for label in ("Import", "Organize"):
            page.locator("#rail .railbtn", has_text=label).first.click()
            page.wait_for_timeout(300)
            expect(page.locator("#main").inner_text().strip() != "", f"{label} screen is empty")
        page.locator("#rail .railbtn", has_text="Cull").first.click()
        page.wait_for_selector(".seg", timeout=4000)
        expect(view_of(page) != "", "Cull came back without its layout switch")
    check("rail: Import and Organize render, Cull comes back", screens)

    check("no console or page errors", lambda: expect(not errors, "; ".join(errors[:3])))


def main() -> int:
    ap: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--headed", action="store_true", help="show the browser")
    ap.add_argument("--keep-shots", metavar="DIR", help="write a few screenshots here")
    args: argparse.Namespace = ap.parse_args()
    shots: Path | None = Path(args.keep_shots) if args.keep_shots else None
    if shots:
        shots.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="cullinator-smoke-") as tmp:
        base: Path = Path(tmp)
        make_shoot(base / "shoot")
        (base / "home").mkdir()
        proc, url = start_server(base / "shoot", base / "home")
        try:
            with sync_playwright() as p:
                browser = launch(p, args.headed)
                try:
                    run(browser.new_page(), url, shots)
                finally:
                    browser.close()
        finally:
            proc.terminate()
            proc.wait(timeout=10)
    width: int = max(len(n) for n, _, _ in results)
    for name, ok, why in results:
        print(f"{'PASS' if ok else 'FAIL'}  {name.ljust(width)}{'' if ok else '  ' + why}")
    failed: int = sum(1 for _, ok, _ in results if not ok)
    print(f"\n{len(results) - failed}/{len(results)} checks passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
