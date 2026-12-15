"""Check the rendered explainer and pull one frame per scene for a human look.

    python3 -m explainer.verify

Exits non-zero if any check fails. Frames go to explainer/out/frames/<scene>.png.
"""
import getpass
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import List, Optional

from explainer.log_config import create_logger
from explainer.scenes import SCENES

log = create_logger()

OUT: Path = Path(__file__).resolve().parent / "out"
VIDEO: Path = Path(__file__).resolve().parent / "video"
TOLERANCE: float = 0.3


@dataclass(frozen=True)
class VideoInfo:
    width: int
    height: int
    fps: float
    duration: float
    audio_duration: Optional[float]


def probe(path: Path) -> VideoInfo:
    """Size, frame rate and the video and audio lengths of a file, from ffprobe."""
    run = subprocess.run(["ffprobe", "-v", "error", "-print_format", "json", "-show_streams", "-show_format", str(path)],
                         capture_output=True, text=True, check=True)
    data: dict = json.loads(run.stdout)
    video: dict = next(s for s in data["streams"] if s["codec_type"] == "video")
    audio: Optional[dict] = next((s for s in data["streams"] if s["codec_type"] == "audio"), None)
    num, den = video["r_frame_rate"].split("/")
    return VideoInfo(width=int(video["width"]), height=int(video["height"]), fps=int(num) / int(den),
                     duration=float(video.get("duration") or data["format"]["duration"]),
                     audio_duration=float(audio["duration"]) if audio and audio.get("duration") else None)


def durations_match(a: float, b: float, tol: float = TOLERANCE) -> bool:
    return abs(a - b) <= tol + 1e-9


def forbidden_strings(paths: List[Path], needles: List[str]) -> List[str]:
    """'<file>: <needle>' for every needle found. Words match whole (so 'dan' is not found in 'standard'); paths match as given."""
    found: List[str] = []
    for p in paths:
        text: str = p.read_text(errors="replace")
        for n in needles:
            pattern: str = rf"\b{re.escape(n)}\b" if n.isalnum() else re.escape(n)
            if re.search(pattern, text, flags=re.IGNORECASE):
                found.append(f"{p.name}: {n}")
    return found


def expected_duration() -> float:
    m = re.search(r'id="main"[^>]*data-duration="([\d.]+)"', (VIDEO / "index.html").read_text())
    if not m:
        raise RuntimeError("no root data-duration in video/index.html")
    return float(m.group(1))


def extract_frames(mp4: Path) -> None:
    index: str = (VIDEO / "index.html").read_text()
    (OUT / "frames").mkdir(exist_ok=True)
    for sid in SCENES:
        m = re.search(rf'id="el-{sid}"[^>]*data-start="([\d.]+)" data-duration="([\d.]+)"', index)
        if not m:
            raise RuntimeError(f"scene {sid} missing from index.html")
        mid: float = float(m.group(1)) + float(m.group(2)) / 2
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-ss", f"{mid:.2f}", "-i", str(mp4), "-frames:v", "1", str(OUT / "frames" / f"{sid}.png")], check=True)


def main() -> int:
    mp4: Path = OUT / "cullinator-overview.mp4"
    failures: List[str] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        log.info("%s %s %s", "PASS" if ok else "FAIL", name, detail)
        if not ok:
            failures.append(name)

    info: VideoInfo = probe(mp4)
    check("size 1280x720", (info.width, info.height) == (1280, 720), f"{info.width}x{info.height}")
    check("30 fps", abs(info.fps - 30.0) < 0.01, str(info.fps))
    want: float = expected_duration()
    check("duration matches the scenes", durations_match(info.duration, want), f"{info.duration:.2f}s vs {want:.2f}s")
    check("has an audio stream", info.audio_duration is not None)
    if info.audio_duration is not None:
        check("audio as long as the video", durations_match(info.audio_duration, info.duration), f"{info.audio_duration:.2f}s")

    files: List[Path] = [OUT / "beats.json", Path(__file__).resolve().parent / "script.txt",
                         *sorted((VIDEO / "compositions").glob("*.html")), VIDEO / "index.html", *sorted((OUT / "words").glob("*.json"))]
    needles: List[str] = ["/Users/", getpass.getuser(), "dan"]
    bad: List[str] = forbidden_strings(files, needles)
    check("no personal strings", not bad, "; ".join(bad))

    extract_frames(mp4)
    log.info("frames in %s: look at them", OUT / "frames")
    if failures:
        log.error("FAILED: %s", ", ".join(failures))
        return 1
    log.info("all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
