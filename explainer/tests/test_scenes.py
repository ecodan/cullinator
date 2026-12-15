import json
import re
import tempfile
import unittest
from pathlib import Path
from typing import Dict, List

from explainer.scenes import SCENES, load_durations, read_script

SCRIPT: Path = Path(__file__).resolve().parent.parent / "script.txt"


class Scenes(unittest.TestCase):
    def test_script_has_ten_scenes_in_order(self) -> None:
        script: Dict[str, str] = read_script(SCRIPT)
        self.assertEqual(list(script), SCENES)
        self.assertEqual(len(SCENES), 10)

    def test_word_count_is_sane(self) -> None:
        script: Dict[str, str] = read_script(SCRIPT)
        counts: List[int] = [len(text.split()) for text in script.values()]
        self.assertTrue(200 <= sum(counts) <= 280, counts)
        self.assertTrue(all(12 <= c <= 60 for c in counts), counts)

    def test_script_has_nothing_the_voice_misreads(self) -> None:
        text: str = SCRIPT.read_text()
        self.assertNotIn("/", text)
        self.assertNotIn("Shift+", text)
        self.assertIsNone(re.search(r"\d", text), "spell numbers as words")

    def test_read_script_rejects_wrong_count(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path: Path = Path(tmp) / "s.txt"
            path.write_text("\n\n".join(f"scene {i}" for i in range(9)))
            with self.assertRaises(ValueError):
                read_script(path)

    def test_load_durations_rejects_missing_scene(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path: Path = Path(tmp) / "durations.json"
            path.write_text(json.dumps({s: 5.0 for s in SCENES[:-1]}))
            with self.assertRaises(ValueError):
                load_durations(path)

    def test_load_durations_reads_all_scenes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path: Path = Path(tmp) / "durations.json"
            path.write_text(json.dumps({s: 5.5 for s in SCENES}))
            self.assertEqual(load_durations(path), {s: 5.5 for s in SCENES})


if __name__ == "__main__":
    unittest.main()
