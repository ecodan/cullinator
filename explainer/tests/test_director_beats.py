"""Runs the real director against the release `cull` and checks what it recorded.

The full run takes about two minutes. Set EXPLAINER_REUSE=1 to check the files already in explainer/out.
"""
import getpass
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from typing import Dict, List

from explainer.director_core import CULL
from explainer.scenes import SCENES, load_durations

OUT: Path = Path(__file__).resolve().parent.parent / "out"
ROOT: Path = Path(__file__).resolve().parent.parent.parent


@unittest.skipUnless(CULL.exists(), f"{CULL} is missing: cargo build --release -p cullinator-cli")
@unittest.skipUnless((OUT / "durations.json").exists(), "run explainer/tts.sh first (durations.json is missing)")
class DirectorBeats(unittest.TestCase):
    beats: dict
    durations: Dict[str, float]

    @classmethod
    def setUpClass(cls) -> None:
        if not os.environ.get("EXPLAINER_REUSE"):
            subprocess.run([sys.executable, "-m", "explainer.director"], cwd=ROOT, check=True)
        cls.beats = json.loads((OUT / "beats.json").read_text())
        cls.durations = load_durations(OUT / "durations.json")

    def scene(self, scene_id: str) -> dict:
        return next(s for s in self.beats["scenes"] if s["id"] == scene_id)

    def keys_in(self, scene_id: str) -> List[List[str]]:
        return [b["keys"] for b in self.scene(scene_id)["beats"] if b["kind"] == "key"]

    def test_every_scene_logs_an_entry(self) -> None:
        self.assertEqual([s["id"] for s in self.beats["scenes"]], SCENES)
        for s in self.beats["scenes"]:
            self.assertGreater(s["end"], s["start"], s["id"])

    def test_key_scenes_log_their_keys(self) -> None:
        for combo in (["A"], ["D"], ["S"]):
            self.assertIn(combo, self.keys_in("marks"))
        self.assertIn(["C"], self.keys_in("compare"))
        self.assertIn(["Shift", "Enter"], self.keys_in("compare"))
        self.assertIn(["O"], self.keys_in("superimpose"))

    def test_scene_length_covers_the_audio(self) -> None:
        for s in self.beats["scenes"]:
            self.assertGreaterEqual(s["end"] - s["start"], self.durations[s["id"]], s["id"])

    def test_scenes_are_contiguous(self) -> None:
        scenes: List[dict] = self.beats["scenes"]
        for a, b in zip(scenes, scenes[1:]):
            self.assertLess(abs(b["start"] - a["end"]), 0.2, f"{a['id']} -> {b['id']}")

    def test_edits_scene_straightens_and_changes_exposure(self) -> None:
        labels = [b["label"] for b in self.scene("edits")["beats"]]
        self.assertIn("straighten", labels)
        self.assertIn("exposure", labels)

    def test_narration_ends_a_full_pause_before_the_scene_does(self) -> None:
        for s in self.beats["scenes"]:
            self.assertGreaterEqual(s["end"] - s["start"], self.durations[s["id"]] + 0.8 - 0.05, s["id"])

    def test_beats_clock_matches_the_video_clock(self) -> None:
        """The last scene must end inside the footage: a clock that starts before the video makes every beat late."""
        probe = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(OUT / "recording.webm")],
                               capture_output=True, text=True, check=True)
        self.assertLessEqual(self.beats["scenes"][-1]["end"], float(probe.stdout) + 0.1)

    def test_no_personal_strings_in_beats(self) -> None:
        text: str = json.dumps(self.beats)
        self.assertNotIn("/Users/", text)
        self.assertNotIn(getpass.getuser(), text)

    def test_recording_is_1280x720(self) -> None:
        probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height", "-of", "csv=p=0",
                                str(OUT / "recording.webm")], capture_output=True, text=True, check=True)
        self.assertEqual(probe.stdout.strip(), "1280,720")


if __name__ == "__main__":
    unittest.main()
