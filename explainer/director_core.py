"""What the director needs besides the scenes: the beats log, a step helper that fails loudly, the demo server."""
import json
import re
import socket
import subprocess
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Callable, List, Literal, Tuple

from playwright.sync_api import TimeoutError as PlaywrightTimeout

from explainer.log_config import create_logger

log = create_logger()

ROOT: Path = Path(__file__).resolve().parent.parent
CULL: Path = ROOT / "target" / "release" / "cull"
VIDEO_SIZE: Tuple[int, int] = (1280, 720)


class SceneError(RuntimeError):
    """A scene could not do what it set out to: the message names the scene and the selector."""


@dataclass
class Beat:
    t: float
    kind: Literal["key", "click", "type"]
    keys: List[str]
    label: str


@dataclass
class SceneLog:
    id: str
    start: float
    end: float = 0.0
    beats: List[Beat] = field(default_factory=list)


class BeatLog:
    """Scene boundaries and the keys and clicks inside them, in seconds since the recording began.

    `clock` returns that time; the director passes one based on when the page video started.
    """

    def __init__(self, clock: Callable[[], float]) -> None:
        self._clock: Callable[[], float] = clock
        self._scenes: List[SceneLog] = []
        self._open: SceneLog | None = None

    def begin(self, scene_id: str) -> None:
        if self._open is not None:
            raise RuntimeError(f"scene {self._open.id!r} is still open; cannot begin {scene_id!r}")
        self._open = SceneLog(id=scene_id, start=self._clock())

    def end(self) -> None:
        if self._open is None:
            raise RuntimeError("no scene is open")
        self._open.end = self._clock()
        self._scenes.append(self._open)
        self._open = None

    def _add(self, kind: Literal["key", "click", "type"], keys: List[str], label: str) -> None:
        if self._open is None:
            raise RuntimeError("a beat outside a scene")
        self._open.beats.append(Beat(t=self._clock(), kind=kind, keys=keys, label=label))

    def key(self, keys: List[str], label: str) -> None:
        self._add("key", keys, label)

    def click(self, label: str) -> None:
        self._add("click", [], label)

    def type_(self, label: str) -> None:
        self._add("type", [], label)

    def to_json(self) -> dict:
        return {"size": list(VIDEO_SIZE), "scenes": [asdict(s) for s in self._scenes]}


def scene_length(audio: float, actions: float, pad: float = 0.4) -> float:
    """A scene lasts as long as its narration or its actions, whichever is longer, plus a short pause."""
    return max(audio, actions) + pad


def step(page, scene: str, selector: str, action: Callable[[], None], timeout_ms: int = 5000) -> None:
    """Wait for `selector`, then run `action`. A missing selector is an error naming the scene, never a guess."""
    try:
        page.wait_for_selector(selector, timeout=timeout_ms)
    except PlaywrightTimeout as exc:
        raise SceneError(f"{scene}: {selector} not found") from exc
    action()


def seed_settings(home: Path, extra: dict) -> None:
    """Settings for the demo home. The first-run tour is always off so no pop-up is recorded."""
    (home / "support").mkdir(parents=True, exist_ok=True)
    settings: dict = {**extra, "tour_seen": True, "cull_hint_seen": True}
    (home / "support" / "settings.json").write_text(json.dumps(settings))


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def start_demo_server(shoot: Path | None, home: Path, trash: Path | None = None, fake_model: Path | None = None) -> Tuple[subprocess.Popen, str]:
    """Start `cull serve` in an isolated home and return it with its URL (token included)."""
    if not CULL.exists():
        raise SceneError(f"{CULL} not found; run: cargo build --release -p cullinator-cli")
    env: dict = {"CULLINATOR_HOME": str(home), "CULLINATOR_NO_ANALYSIS": "1", "PATH": "/usr/bin:/bin"}
    if trash is not None:
        env["CULLINATOR_TRASH_DIR"] = str(trash)
    if fake_model is not None:
        env["CULLINATOR_FAKE_MODEL"] = str(fake_model)
    proc: subprocess.Popen = subprocess.Popen(
        [str(CULL), "serve", *([str(shoot)] if shoot else []), "--port", str(free_port())],
        env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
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
    raise SceneError("cull serve did not print its URL")


# A small accent-coloured dot that follows the mouse, so clicks are visible in the recording.
CURSOR_JS: str = """
(() => {
  const dot = document.createElement('div');
  dot.style.cssText = 'position:fixed;z-index:2147483647;width:14px;height:14px;margin:-7px 0 0 -7px;border-radius:50%;'
    + 'background:rgba(143,192,255,0.85);box-shadow:0 0 0 2px rgba(16,18,22,0.6);pointer-events:none;left:-40px;top:-40px;';
  const add = () => document.body && document.body.appendChild(dot);
  document.addEventListener('DOMContentLoaded', add);
  window.addEventListener('mousemove', (e) => { dot.style.left = e.clientX + 'px'; dot.style.top = e.clientY + 'px'; }, true);
})();
"""
