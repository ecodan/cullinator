"""The ten scenes, the narration script and the narration lengths that pace the footage."""
import json
from pathlib import Path
from typing import Dict, List

SCENES: List[str] = ["title", "import", "grid", "marks", "compare", "superimpose", "edits", "assistant", "organize", "closing"]


def read_script(path: Path) -> Dict[str, str]:
    """The narration, one blank-line separated paragraph per scene, keyed by scene id in SCENES order."""
    paragraphs: List[str] = [p.strip() for p in path.read_text().split("\n\n") if p.strip()]
    if len(paragraphs) != len(SCENES):
        raise ValueError(f"{path} has {len(paragraphs)} paragraphs; expected {len(SCENES)} (one per scene)")
    return dict(zip(SCENES, paragraphs))


def load_durations(path: Path) -> Dict[str, float]:
    """Seconds of narration per scene, as written by tts.sh. Every scene must be present."""
    data: Dict[str, float] = {k: float(v) for k, v in json.loads(path.read_text()).items()}
    missing: List[str] = [s for s in SCENES if s not in data]
    if missing:
        raise ValueError(f"{path} lacks durations for: {', '.join(missing)}")
    return {s: data[s] for s in SCENES}


def main() -> None:
    """`python3 -m explainer.scenes --split DIR` writes one <scene>.txt per scene for the TTS step."""
    import argparse
    ap: argparse.ArgumentParser = argparse.ArgumentParser(description=main.__doc__)
    ap.add_argument("--split", required=True, type=Path)
    ap.add_argument("--script", type=Path, default=Path(__file__).with_name("script.txt"))
    args: argparse.Namespace = ap.parse_args()
    args.split.mkdir(parents=True, exist_ok=True)
    for scene, text in read_script(args.script).items():
        (args.split / f"{scene}.txt").write_text(text + "\n")


if __name__ == "__main__":
    main()
