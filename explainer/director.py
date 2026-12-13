"""Drive the real Cullinator UI through ten scenes, record the page, and write beats.json.

    python3 -m explainer.director [--headed] [--only SCENE]

Needs a release `cull` (cargo build --release -p cullinator-cli), playwright and pillow. Writes
explainer/out/recording.webm and explainer/out/beats.json. `--only` skips the narration hold for every
other scene, to iterate faster; the full run is what the video is built from.
"""
import argparse
import json
import shutil
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Dict, List

from playwright.sync_api import Page, sync_playwright

from explainer.demo_photos import DemoShoot, make_demo
from explainer.director_core import CURSOR_JS, VIDEO_SIZE, BeatLog, SceneError, scene_length, seed_settings, start_demo_server, step
from explainer.log_config import create_logger
from explainer.scenes import SCENES, load_durations

log = create_logger()

OUT: Path = Path(__file__).resolve().parent / "out"
ROOT: Path = Path(__file__).resolve().parent.parent
DEMO_ROOT: Path = Path("/tmp/cull-demo")
LOCALE: Dict[str, str] = json.loads((ROOT / "app" / "ui" / "locales" / "en.json").read_text())
PACE: float = 0.6        # a human-sized pause between presses so each one can be read on screen
TYPE_DELAY_MS: int = 55
PAUSE: float = 0.8      # silence after each narration: 0.4 s of pause plus the 0.4 s the next scene's crossfade overlaps


def seed_agents(home: Path) -> None:
    """A local-model Assistant config, so the panel shows a model that needs no key (and the fake model answers)."""
    cfg: dict = {
        "_models": {"local": {"model_provider": "ollama", "model_family": "qwen", "model_version": "qwen3",
                              "model_parameters": {"temperature": 0.2}, "provider_auth": {"base_url": "http://localhost:11434"}}},
        "assistant": {"model_id": "local", "prompt": "assistant:latest"},
    }
    (home / "support").mkdir(parents=True, exist_ok=True)
    (home / "support" / "agents.json").write_text(json.dumps(cfg))


def output_dir(only: str | None) -> Path:
    """Where a run writes: --only runs go to their own folder so they cannot overwrite the full recording."""
    return OUT if only is None else OUT / f"only-{only}"


def tr(key: str, **vars: object) -> str:
    """A string from the app's own English catalogue, so selectors follow the copy."""
    text: str = LOCALE[key]
    for name, value in vars.items():
        text = text.replace("{" + name + "}", str(value))
    return text


@dataclass
class Ctx:
    page: Page
    log: BeatLog
    shoot: DemoShoot
    durations: Dict[str, float]
    scene: str = ""


def key(ctx: Ctx, combo: str, label: str = "", silent: bool = False, pace: float = PACE) -> None:
    """Press a key combination like 'Shift+Enter'. Unless silent it is logged so the video can draw its key cap."""
    if label and not silent:
        ctx.log.key(combo.split("+"), label)
    ctx.page.keyboard.press(combo)
    ctx.page.wait_for_timeout(int(pace * 1000))


def glide(ctx: Ctx, selector: str, label: str, nth: int = 0) -> None:
    """Move the visible cursor to an element, then click it, logging the click."""
    loc = ctx.page.locator(selector).nth(nth)
    step(ctx.page, ctx.scene, selector, lambda: None)
    box = loc.bounding_box()
    if box is None:
        raise SceneError(f"{ctx.scene}: {selector} has no box")
    ctx.page.mouse.move(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2, steps=22)
    ctx.page.wait_for_timeout(250)
    ctx.log.click(label)
    loc.click()
    ctx.page.wait_for_timeout(int(PACE * 1000))


def type_into(ctx: Ctx, selector: str, text: str, label: str, commit: str = "Tab") -> None:
    """Click a field, type into it like a person, then commit with Tab or Enter."""
    loc = ctx.page.locator(selector).first
    step(ctx.page, ctx.scene, selector, lambda: None)
    box = loc.bounding_box()
    if box is not None:
        ctx.page.mouse.move(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2, steps=18)
    loc.click()
    loc.fill("")
    ctx.log.type_(label)
    ctx.page.keyboard.type(text, delay=TYPE_DELAY_MS)
    ctx.page.wait_for_timeout(300)
    ctx.page.keyboard.press(commit)
    ctx.page.wait_for_timeout(int(PACE * 1000))


def wait(ctx: Ctx, selector: str, timeout_ms: int = 15000) -> None:
    step(ctx.page, ctx.scene, selector, lambda: None, timeout_ms=timeout_ms)


def to_first_photo(ctx: Ctx, moves: int = 0) -> None:
    """Home, then `moves` steps right: puts the cursor on a known photo without cluttering the key caps."""
    key(ctx, "Home", silent=True, pace=0.25)
    for _ in range(moves):
        key(ctx, "ArrowRight", silent=True, pace=0.15)


# ---- scenes: each returns the seconds its actions took ----

def scene_title(ctx: Ctx) -> None:
    wait(ctx, ".empty")


def scene_import(ctx: Ctx) -> None:
    key(ctx, "Meta+1", "Import")
    wait(ctx, '.railbtn[data-module="import"][aria-current="page"]')
    glide(ctx, f'button:has-text("{tr("import.choose_folder")}")', "Choose a folder")
    type_into(ctx, 'dialog input[type="text"]', str(ctx.shoot.card), "the card folder", commit="Enter")
    wait(ctx, "table.keys")  # the camera table appears once the card is read
    type_into(ctx, f'input[aria-label="{tr("import.dest")}"]', str(ctx.shoot.photos), "destination")
    type_into(ctx, 'label:has-text("%s") input' % tr("import.subfolder"), "{year}/{date}", "folder pattern")
    wait(ctx, ".btn.primary.big:not([disabled])")
    glide(ctx, ".btn.primary.big", "Import")
    glide(ctx, f'button:has-text("{tr("import.open_in_cull")}")', "Open in Cull")
    wait(ctx, ".tile")


def scene_grid(ctx: Ctx) -> None:
    to_first_photo(ctx)
    for _ in range(3):
        key(ctx, "ArrowRight", "next", pace=0.45)
    key(ctx, "ArrowDown", "down", pace=0.5)
    key(ctx, "Enter", "open")
    wait(ctx, "#viewer")
    key(ctx, "G", "grid")
    wait(ctx, ".tile")


def scene_marks(ctx: Ctx) -> None:
    to_first_photo(ctx, moves=8)  # away from the first photos (the Assistant scene dumps the unmarked early ones) and from the compare pair
    for combo, label in (("A", "keep"), ("D", "dump"), ("S", "skip")):
        key(ctx, combo, label, pace=0.5)
        key(ctx, "ArrowRight", silent=True, pace=0.3)
    key(ctx, "3", "3 stars")
    glide(ctx, f'#left button:has-text("{tr("filter.status.keep")}")', "Keep filter")
    wait(ctx, "#scope .chip")
    ctx.page.wait_for_timeout(900)
    glide(ctx, "#scope .chip button, #scope .chip [role=button]", "clear the filter")


def scene_compare(ctx: Ctx) -> None:
    to_first_photo(ctx, moves=5)
    key(ctx, "C", "compare")
    wait(ctx, ".pane:nth-of-type(2)")  # two panes: a real compare, not a stale viewer
    key(ctx, "=", "zoom in", pace=0.9)
    key(ctx, "F", "other photo")
    key(ctx, "Shift+Enter", "keep the winner", pace=1.0)
    key(ctx, "G", "grid")
    wait(ctx, ".tile")


def scene_superimpose(ctx: Ctx) -> None:
    to_first_photo(ctx, moves=5)
    key(ctx, "O", "superimpose")
    wait(ctx, ".pane.super")
    key(ctx, "X", "flip", pace=0.8)
    key(ctx, "X", "flip", pace=0.8)
    key(ctx, "G", "grid")
    wait(ctx, ".tile")


def drag_slider(ctx: Ctx, selector: str, label: str, fraction: float) -> None:
    """Move a range input by clicking its track at `fraction` of the way along, then prove its value changed."""
    wait(ctx, selector)
    loc = ctx.page.locator(selector).first
    before: str = loc.input_value()
    box = loc.bounding_box()
    if box is None:
        raise SceneError(f"{ctx.scene}: {selector} has no box")
    ctx.page.mouse.move(box["x"] + box["width"] * 0.5, box["y"] + box["height"] / 2, steps=14)
    ctx.log.click(label)
    ctx.page.mouse.click(box["x"] + box["width"] * fraction, box["y"] + box["height"] / 2)
    ctx.page.wait_for_timeout(int(PACE * 1000))
    if loc.input_value() == before:
        raise SceneError(f"{ctx.scene}: {selector} did not change (still {before})")


def scene_edits(ctx: Ctx) -> None:
    to_first_photo(ctx, moves=9)
    key(ctx, "Enter", "open")
    wait(ctx, "#viewer")
    glide(ctx, f'button.disclosure:has-text("{tr("inspector.edits")}")', "Quick edits")
    drag_slider(ctx, f'input[type="range"][aria-label="{tr("edit.exposure")}"]', "exposure", 0.68)
    glide(ctx, f'button.btn:text-is("{tr("edit.crop")}")', "crop")
    drag_slider(ctx, f'input[type="range"][aria-label="{tr("crop.straighten")}"]', "straighten", 0.62)
    glide(ctx, f'button:has-text("{tr("crop.apply")}")', "apply the crop")
    key(ctx, "G", "grid")
    wait(ctx, ".tile")


def scene_assistant(ctx: Ctx) -> None:
    key(ctx, "Meta+j", "Assistant")
    area = f'textarea[aria-label="{tr("assistant.placeholder")}"]'
    wait(ctx, area)
    type_into(ctx, area, "dump everything unmarked from before nine", "ask the Assistant", commit="Escape")
    glide(ctx, f'button:has-text("{tr("assistant.send")}")', "Send")
    glide(ctx, f'button:has-text("{tr("assistant.proposal.apply")}")', "Apply", nth=0)
    wait(ctx, f'button:has-text("{tr("assistant.proposal.undo")}")')
    key(ctx, "Meta+j", "close the Assistant")


def scene_organize(ctx: Ctx) -> None:
    key(ctx, "Meta+3", "Organize")
    wait(ctx, ".lane")
    glide(ctx, f'.lane:has-text("{tr("organize.lane.keep")}")', "Keep photos")
    type_into(ctx, f'input[aria-label="{tr("organize.folder")}"]', str(ctx.shoot.archive), "archive folder")
    wait(ctx, ".btn.primary.big:not([disabled])")
    glide(ctx, ".btn.primary.big", "Review and organize")
    glide(ctx, f'dialog button:has-text("{tr("organize.confirm.go")}")', "Organize")
    glide(ctx, f'button:has-text("{tr("organize.undo")}")', "Undo")


def scene_closing(ctx: Ctx) -> None:
    key(ctx, "Meta+2", "Cull")
    wait(ctx, ".tile")


SCENE_FUNCS: Dict[str, Callable[[Ctx], None]] = {s: globals()[f"scene_{s}"] for s in SCENES}


def run(headed: bool, only: str | None, durations: Dict[str, float]) -> None:
    if DEMO_ROOT.exists():
        shutil.rmtree(DEMO_ROOT)
    shoot: DemoShoot = make_demo(DEMO_ROOT)
    out: Path = output_dir(only)
    out.mkdir(parents=True, exist_ok=True)
    work: Path = Path(tempfile.mkdtemp(prefix="explainer-home-"))
    seed_settings(work / "home", {})
    seed_agents(work / "home")
    trash: Path = DEMO_ROOT / "Trash"
    trash.mkdir(exist_ok=True)
    proc, url = start_demo_server(None, work / "home", trash=trash, fake_model=Path(__file__).with_name("fake_model.json"))
    video_dir: Path = work / "video"
    try:
        with sync_playwright() as p:
            # Playwright's bundled Chromium: video of an installed Chrome loses the bottom 89 px of every frame.
            browser = p.chromium.launch(headless=not headed)
            context = browser.new_context(viewport={"width": VIDEO_SIZE[0], "height": VIDEO_SIZE[1]},
                                          record_video_dir=str(video_dir), record_video_size={"width": VIDEO_SIZE[0], "height": VIDEO_SIZE[1]})
            context.add_init_script(CURSOR_JS)
            page: Page = context.new_page()
            started: float = time.monotonic()  # the video's clock starts when the page is created
            errors: List[str] = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.on("console", lambda m: errors.append(m.text) if m.type == "error" and "favicon" not in m.location.get("url", "") else None)
            beats: BeatLog = BeatLog(lambda: time.monotonic() - started)
            page.goto(url)
            page.wait_for_selector(".empty", timeout=20000)
            ctx: Ctx = Ctx(page=page, log=beats, shoot=shoot, durations=durations)
            for scene in SCENES:
                ctx.scene = scene
                log.info("scene %s", scene)
                beats.begin(scene)
                t0: float = time.monotonic()
                try:
                    SCENE_FUNCS[scene](ctx)
                except Exception as exc:  # noqa: BLE001 - any failure must name its scene
                    page.screenshot(path=str(out / f"debug-{scene}.png"))  # what the screen looked like when it failed
                    if isinstance(exc, SceneError):
                        raise
                    raise SceneError(f"{scene}: {type(exc).__name__}: {str(exc).splitlines()[0]}") from exc
                actions: float = time.monotonic() - t0
                hold: float = scene_length(durations[scene], actions, pad=PAUSE) - actions if only in (None, scene) else 0.0
                if hold > 0:
                    page.wait_for_timeout(int(hold * 1000))
                beats.end()
            video_path: str = page.video.path()
            context.close()
            browser.close()
            if errors:
                raise SceneError("console errors during the recording: " + "; ".join(errors[:3]))
        shutil.copy(video_path, out / "recording.webm")
        (out / "beats.json").write_text(json.dumps(beats.to_json(), indent=1))
        log.info("wrote %s and %s", out / "recording.webm", out / "beats.json")
    finally:
        proc.terminate()
        proc.wait(timeout=10)
        shutil.rmtree(work, ignore_errors=True)


def main() -> None:
    ap: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--headed", action="store_true")
    ap.add_argument("--only", choices=SCENES, help="hold the narration length for this scene only (faster iteration)")
    args: argparse.Namespace = ap.parse_args()
    run(args.headed, args.only, load_durations(OUT / "durations.json"))


if __name__ == "__main__":
    main()
