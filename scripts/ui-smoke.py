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
import json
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


def start_server(shoot: Path | None, home: Path) -> Tuple[subprocess.Popen, str]:
    if not CULL.exists():
        sys.exit(f"{CULL} not found; run: cargo build --release -p cullinator-cli")
    env: dict = {"CULLINATOR_HOME": str(home), "CULLINATOR_NO_ANALYSIS": "1", "PATH": "/usr/bin:/bin"}
    proc: subprocess.Popen = subprocess.Popen(
        [str(CULL), "serve", *([str(shoot)] if shoot else []), "--port", str(free_port())], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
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

    # Help: the manual as an overlay.
    def help_title() -> str:
        page.wait_for_selector(".help-win", timeout=4000)
        page.wait_for_function("document.querySelector('#help-title') && document.querySelector('#help-title').textContent !== 'Help'", timeout=4000)
        return page.inner_text("#help-title")

    def help_follows_screen() -> None:
        page.locator("#rail .railbtn", has_text="Cull").first.click()
        page.wait_for_selector(".seg", timeout=4000)
        press(page, "g")
        page.wait_for_selector(".tile", timeout=4000)
        page.locator(".tile").first.click()
        press(page, "Shift+?")
        expect(help_title() == "3. Culling", help_title())
        press(page, "Escape")
        press(page, "c")
        press(page, "Shift+?")
        expect(help_title() == "Compare", help_title())
        press(page, "Escape")
        press(page, "g")
    check("help: ? opens Help on the current screen's section", help_follows_screen)

    def help_pane_buttons() -> None:
        for label, title in (("Import", "2. Import"), ("Organize", "5. Organize")):
            page.locator("#rail .railbtn", has_text=label).first.click()
            page.wait_for_timeout(300)
            page.locator("[data-help-pane]").first.click()
            expect(help_title() == title, f"{label}: {help_title()}")
            press(page, "Escape")
        page.locator("#rail .railbtn", has_text="Cull").first.click()
        page.wait_for_selector(".seg", timeout=4000)
    check("help: a pane ? opens its chapter", help_pane_buttons)

    def help_search_and_link() -> None:
        press(page, "Shift+?")
        help_title()
        page.fill(".help-search", "sidecar")
        page.wait_for_selector(".help-hit", timeout=4000)
        expect(page.locator(".help-hit").count() >= 3, "search found too little")
        page.locator(".help-ch", has_text="3. Culling").first.click()
        page.wait_for_selector(".help-body a[href^='help:']", timeout=4000)
        before = page.inner_text("#help-title")
        page.locator(".help-body a[href^='help:']").first.click()
        page.wait_for_function("(b) => document.querySelector('#help-title').textContent !== b", arg=before, timeout=4000)
        press(page, "Escape")
    check("help: search finds a phrase and a link navigates", help_search_and_link)

    def help_escape_restores_focus() -> None:
        page.locator("#rail [data-help-open]").focus()
        press(page, "Enter")
        page.wait_for_selector(".help-win", timeout=4000)
        press(page, "Escape")
        expect(page.locator(".help").count() == 0, "Help stayed open")
        expect(page.evaluate("document.activeElement && document.activeElement.hasAttribute('data-help-open')"), "focus did not return to the Help button")
    check("help: Esc closes and focus returns", help_escape_restores_focus)

    def question_mark_in_text_field() -> None:
        page.locator("#rail .railbtn", has_text="Settings").first.click()
        page.wait_for_timeout(300)
        box = page.locator("#main input[type=search], #main input[type=text]").first
        box.click()
        page.keyboard.type("?")
        expect(page.locator(".help").count() == 0, "? in a text box opened Help")
        expect(box.input_value() == "?", box.input_value())
        page.locator("#rail .railbtn", has_text="Cull").first.click()
        page.wait_for_selector(".seg", timeout=4000)
    check("help: ? typed in a text box does not open Help", question_mark_in_text_field)

    def agents_switch() -> None:
        page.locator("#rail .railbtn", has_text="Settings").first.click()
        page.wait_for_selector("#settings-agents", timeout=4000)
        box = page.locator("#settings-agents input[type=checkbox]")
        expect(not box.is_checked(), "agents may change things on a fresh install")
        box.check()
        page.wait_for_timeout(300)
        page.locator("#rail .railbtn", has_text="Cull").first.click()
        page.wait_for_selector(".seg", timeout=4000)
        page.locator("#rail .railbtn", has_text="Settings").first.click()
        page.wait_for_selector("#settings-agents", timeout=4000)
        expect(page.locator("#settings-agents input[type=checkbox]").is_checked(), "the switch did not stay on")
        page.locator("#settings-agents input[type=checkbox]").uncheck()
        page.wait_for_timeout(300)
        page.locator("#rail .railbtn", has_text="Cull").first.click()
        page.wait_for_selector(".seg", timeout=4000)
    check("settings: the outside-agents switch starts off and can be turned on and off", agents_switch)

    def help_both_themes() -> None:
        for theme in ("dark", "light"):
            page.evaluate(f"document.documentElement.dataset.theme = '{theme}'")
            press(page, "Shift+?")
            help_title()
            expect(page.evaluate("getComputedStyle(document.querySelector('.help-win')).backgroundColor") != "rgba(0, 0, 0, 0)", f"{theme}: transparent window")
            shot(f"help-{theme}")
            press(page, "Escape")
    check("help: readable in both themes", help_both_themes)

    def help_review_fixes() -> None:
        # One overlay however fast Help is asked for (the index load must not race).
        page.evaluate("() => { const b = document.querySelector('[data-help-open]'); b.click(); b.click(); b.click(); }")
        page.wait_for_selector(".help-win", timeout=4000)
        page.wait_for_timeout(500)
        expect(page.locator(".help").count() == 1, f"{page.locator('.help').count()} Help overlays")
        # Toasts stay above Help and are not made inert by it.
        z = page.evaluate("[+getComputedStyle(document.querySelector('#toasts')).zIndex, +getComputedStyle(document.querySelector('.help')).zIndex, document.querySelector('#toasts').inert]")
        expect(z[0] > z[1] and z[2] is False, f"toasts z={z[0]} help z={z[1]} inert={z[2]}")
        # The video button reports success when the browser opened the tab.
        with page.expect_popup(timeout=4000):
            page.locator(".help-video").click()
        page.wait_for_timeout(300)
        expect(page.locator("#toasts .toast.error, #toasts [class*=error]").count() == 0, "a failure toast appeared though the tab opened")
        press(page, "Escape")
        # ? while a menu is open does nothing (the menu keeps its keys).
        page.locator(".flowbtn").click()
        page.wait_for_selector("[role=menu]", timeout=4000)
        press(page, "Shift+?")
        expect(page.locator(".help").count() == 0, "Help opened over an open menu")
        press(page, "Escape")
    check("help: one overlay, toasts visible, video opens a tab, ? ignored over a menu", help_review_fixes)

    # Docs: the shortcuts chapter must list every key the app registers by default.
    # Actions that are deliberately not in the chapter go here, each with its reason.
    UNDOCUMENTED = {
        "coach.close": "the tour pop-up's Esc; covered by the general Esc row",
        "help.close": "Help's Esc; covered by the general Esc row",
        "menu.close": "a menu's Esc; covered by the general Esc row",
        "library.close": "the floating Library's Esc; covered by the general Esc row",
        "menu.activate": "Enter or Space inside a menu; covered by the menu sentence",
        "menu.next": "Down inside a menu; covered by the menu sentence",
        "menu.prev": "Up inside a menu; covered by the menu sentence",
    }
    KEY_NAMES = {
        "ArrowRight": "Right arrow", "ArrowLeft": "Left arrow", "ArrowDown": "Down arrow", "ArrowUp": "Up arrow",
        "PageDown": "Page Down", "PageUp": "Page Up", "Escape": "Esc", "Meta": "Cmd",
    }

    def manual_key(combo: str) -> str:
        """The app's 'Shift+Meta+C' in the manual's wording: modifiers as in the chapter, Meta as Cmd."""
        parts: List[str] = combo.split("+") if not combo.endswith("++") else combo[:-2].split("+") + ["+"]
        if len(parts) == 2 and parts[0] == "Shift" and len(parts[1]) == 1 and not parts[1].isalnum():
            return parts[1]  # "Shift+?" is just "?" to a reader
        return "+".join(KEY_NAMES.get(x, x) for x in parts)

    def shortcuts_are_documented() -> None:
        found = page.evaluate("""async () => {
            const { listActions } = await import('/core/actions.js');
            const { call } = await import('/core/backend.js');
            const chapter = await call('help_page', { id: '08-keyboard-shortcuts' });
            const text = new DOMParser().parseFromString(chapter.html, 'text/html').body.textContent;
            return { text, actions: listActions().map((a) => ({ id: a.id, keys: a.keys || [] })) };
        }""")
        text = found["text"].lower()
        missing: List[str] = []
        for a in found["actions"]:
            if a["id"] in UNDOCUMENTED or not a["keys"]:
                continue
            # The chapter writes the five score keys as one range, "1 to 5".
            if a["id"].startswith("score.") and a["id"] != "score.clear" and "1 to 5" in text:
                continue
            if not any(manual_key(k).lower() in text for k in a["keys"]):
                missing.append(f'{a["id"]} ({", ".join(a["keys"])})')
        expect(not missing, "not in chapter 8: " + "; ".join(missing))
    check("docs: every registered shortcut is in the shortcuts chapter", shortcuts_are_documented)

    check("no console or page errors", lambda: expect(not errors, "; ".join(errors[:3])))


def seed_settings(home: Path, settings: dict) -> None:
    """Write the settings file before the server starts. The tour flags decide whether a pop-up shows."""
    (home / "support").mkdir(parents=True, exist_ok=True)
    (home / "support" / "settings.json").write_text(json.dumps(settings))


def coach_title(page: Page) -> str:
    loc = page.locator(".coach-pop .coach-title")
    return loc.inner_text() if loc.count() else ""


def run_first_launch(p: Playwright, headed: bool, base: Path) -> None:
    """The tour and the culling hint, on three fresh homes: nothing open, a folder open, an upgrader."""
    def fresh(name: str, settings: dict | None, shoot: Path | None):
        home: Path = base / name
        home.mkdir()
        if settings is not None:
            seed_settings(home, settings)
        return start_server(shoot, home)

    browser = launch(p, headed)
    procs: List[subprocess.Popen] = []
    try:
        # 1. No folder open: four steps, the last on the empty Cull page.
        proc, url = fresh("home-empty", None, None)
        procs.append(proc)
        page: Page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.goto(url)
        page.wait_for_selector(".coach-pop", timeout=15000)

        def tour_steps() -> None:
            want = [("Import", '[data-module="import"]'), ("Cull", '[data-module="cull"]'),
                    ("Organize", '[data-module="organize"]'), ("Start here", '[data-tour="start"]')]
            for i, (title, target) in enumerate(want):
                expect(coach_title(page) == title or coach_title(page).endswith(title), f"step {i + 1} shows {title!r}, got {coach_title(page)!r}")
                ring = page.locator(".coach-ring").bounding_box()
                tgt = page.locator(target).first.bounding_box()
                expect(ring is not None and tgt is not None and ring["x"] <= tgt["x"] + tgt["width"] and tgt["x"] <= ring["x"] + ring["width"]
                       and ring["y"] <= tgt["y"] + tgt["height"] and tgt["y"] <= ring["y"] + ring["height"], f"the ring does not sit on {target}")
                if i < len(want) - 1:
                    page.click(".coach-pop .btn.primary")
                    page.wait_for_timeout(100)
        check("tour: four pop-ups, each ringing its real control, ending on the empty Cull page", tour_steps)

        def tour_is_modal() -> None:
            page.goto(url)
            page.wait_for_selector(".coach-pop", timeout=15000)
            # The empty-state buttons only work in the last step: a click on one during step 1 does nothing.
            box = page.locator('[data-tour="start"] button').first.bounding_box()
            expect(box is not None, "the empty state has no buttons")
            page.mouse.click(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
            page.wait_for_timeout(200)
            expect(coach_title(page) == "Import", f"a click under the scrim ended step 1 ({coach_title(page)!r})")
            # Tab must stay inside the pop-up, so Enter after Tab can't press a rail button.
            for _ in range(4):
                page.keyboard.press("Tab")
            page.keyboard.press("Enter")
            page.wait_for_timeout(200)
            expect(page.locator('.railbtn[aria-current="page"]').get_attribute("data-module") == "cull", "Tab then Enter switched module under the pop-up")
        check("tour: Tab stays in the pop-up and clicks under it do nothing before the last step", tour_is_modal)

        def escape_ends_it() -> None:
            page.keyboard.press("Escape")
            page.wait_for_timeout(200)
            expect(page.locator(".coach-pop").count() == 0, "Escape left the pop-up open")
            page.reload()
            page.wait_for_selector(".empty", timeout=15000)
            page.wait_for_timeout(600)
            expect(page.locator(".coach-pop").count() == 0, "the tour came back after a reload")
        check("tour: Escape ends it for good", escape_ends_it)
        page.close()

        # 1b. On the last step the empty-state buttons work: pressing one ends the tour and acts.
        proc, url = fresh("home-empty-click", None, None)
        procs.append(proc)
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.goto(url)
        page.wait_for_selector(".coach-pop", timeout=15000)

        def last_step_click_through() -> None:
            for _ in range(3):
                page.click(".coach-pop .btn.primary")
                page.wait_for_timeout(100)
            expect(coach_title(page) == "Start here", f"expected the last step, got {coach_title(page)!r}")
            page.mouse.click(*[page.locator('[data-tour="start"] button').nth(1).bounding_box()[k] + page.locator('[data-tour="start"] button').nth(1).bounding_box()[d] / 2 for k, d in (("x", "width"), ("y", "height"))])
            page.wait_for_timeout(300)
            expect(page.locator(".coach-pop").count() == 0, "the tour stayed up after pressing Import from a card")
            expect(page.locator('.railbtn[aria-current="page"]').get_attribute("data-module") == "import", "Import from a card did not open Import")
        check("tour: on the last step, Import from a card ends the tour and opens Import", last_step_click_through)
        page.close()

        # 2. A folder open: three steps, keys are held back, then the culling hint, once.
        shoot: Path = base / "shoot-first"
        make_shoot(shoot)
        proc, url = fresh("home-folder", None, shoot)
        procs.append(proc)
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.goto(url)
        page.wait_for_selector(".coach-pop", timeout=15000)

        def keys_are_held() -> None:
            before: str = left_mode(page)
            marks_before: str = page.evaluate("() => document.querySelectorAll('.badge').length.toString()")
            for key in ("b", "a", "d", "ArrowRight"):
                page.keyboard.press(key)
            page.wait_for_timeout(200)
            expect(left_mode(page) == before, "B moved the Library under the pop-up")
            expect(page.evaluate("() => document.querySelectorAll('.badge').length.toString()") == marks_before, "A or D marked a photo under the pop-up")
        check("tour: keys do not reach the photos underneath", keys_are_held)

        def hint_once() -> None:
            for _ in range(3):
                page.click(".coach-pop .btn.primary")
                page.wait_for_timeout(150)
            page.wait_for_function("() => document.querySelector('.coach-title')?.textContent === 'Culling basics'", timeout=4000)
            expect(page.locator(".coach-pop .coach-key").count() >= 8, "the hint lists too few keys")
            heights = page.evaluate("() => [...document.querySelectorAll('.coach-keys')].map((r) => r.getBoundingClientRect().height)")
            expect(max(heights) < 32, f"a row of keys wraps onto a second line: {heights}")
            page.click(".coach-pop .btn.primary")
            page.wait_for_timeout(150)
            expect("flow" in coach_title(page).lower(), f"the second hint should explain the flows, got {coach_title(page)!r}")
            ring = page.locator(".coach-ring").bounding_box()
            flow = page.locator(".flowbtn").bounding_box()
            expect(ring is not None and flow is not None and abs(ring["x"] - flow["x"]) < 12, "the second hint does not ring the flow button")
            page.click(".coach-pop .btn.primary")
            page.wait_for_timeout(200)
            expect(page.locator(".coach-pop").count() == 0, "Got it left the hint open")
            page.reload()
            page.wait_for_selector(".tile", timeout=15000)
            page.wait_for_timeout(600)
            expect(page.locator(".coach-pop").count() == 0, "the tour or hint came back after a reload")
        check("hint: the culling hint follows the tour, once", hint_once)

        def replay() -> None:
            page.click('.railbtn:has-text("Settings")')
            page.click("#settings-getting-started .btn")
            page.wait_for_selector(".coach-pop", timeout=4000)
            expect(coach_title(page) == "Import", "the replay did not start at Import")
            page.keyboard.press("Escape")
            page.wait_for_timeout(200)
        check("replay: Settings → Show the tour again starts it", replay)
        page.close()

        # 3. An upgrader: a settings file from before the tour. Nothing is shown.
        proc, url = fresh("home-upgrade", {"theme": "dark"}, base / "shoot-first")
        procs.append(proc)
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.goto(url)
        page.wait_for_selector(".tile", timeout=15000)
        page.wait_for_timeout(800)
        check("upgrade: an older settings file shows no tour and no hint", lambda: expect(page.locator(".coach-pop").count() == 0, "an upgrader was toured"))
        page.close()
    finally:
        browser.close()
        for proc in procs:
            proc.terminate()
            proc.wait(timeout=10)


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
        seed_settings(base / "home", {"tour_seen": True, "cull_hint_seen": True})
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
        with sync_playwright() as p:
            run_first_launch(p, args.headed, base)
    width: int = max(len(n) for n, _, _ in results)
    for name, ok, why in results:
        print(f"{'PASS' if ok else 'FAIL'}  {name.ljust(width)}{'' if ok else '  ' + why}")
    failed: int = sum(1 for _, ok, _ in results if not ok)
    print(f"\n{len(results) - failed}/{len(results)} checks passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
