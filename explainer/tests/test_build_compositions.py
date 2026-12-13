import re
import tempfile
import unittest
from pathlib import Path
from typing import Dict, List

from explainer.scenes import SCENES
from explainer.video.build_compositions import words_cache_path, align_to_script, build, caption_groups, hold_captions, keycap_label, keycap_windows, scene_windows


class KeycapLabel(unittest.TestCase):
    def test_keycap_label(self) -> None:
        self.assertEqual(keycap_label(["Meta", "1"]), "⌘1")
        self.assertEqual(keycap_label(["Shift", "Enter"]), "⇧↩")
        self.assertEqual(keycap_label(["Enter"]), "↩")
        for arrow, glyph in (("ArrowRight", "→"), ("ArrowLeft", "←"), ("ArrowUp", "↑"), ("ArrowDown", "↓")):
            self.assertEqual(keycap_label([arrow]), glyph)
        self.assertEqual(keycap_label(["Escape"]), "esc")
        self.assertEqual(keycap_label(["a"]), "A")
        self.assertEqual(keycap_label(["Space"]), "␣")


def fixture_beats() -> dict:
    return {"size": [1280, 720], "scenes": [
        {"id": "grid", "start": 10.0, "end": 16.0, "beats": [
            {"t": 11.0, "kind": "key", "keys": ["ArrowRight"], "label": "next"},
            {"t": 12.0, "kind": "key", "keys": ["Home"], "label": ""},
            {"t": 13.5, "kind": "click", "keys": [], "label": "Import"}]},
    ]}


class SceneWindows(unittest.TestCase):
    def test_scene_windows_use_scene_relative_times_and_skip_unlabelled_beats(self) -> None:
        windows = scene_windows(fixture_beats())
        self.assertEqual(len(windows), 1)
        w = windows[0]
        self.assertEqual((w["id"], w["start"], w["end"]), ("grid", 10.0, 16.0))
        self.assertEqual(w["keycaps"], [{"t": 1.0, "label": "→", "text": "next"}])


class CaptionGroups(unittest.TestCase):
    def test_caption_groups_break_on_gap_and_length(self) -> None:
        words: List[dict] = []
        t = 0.0
        for i in range(9):
            if i == 7:
                t += 0.8
            words.append({"text": f"w{i}", "start": t, "end": t + 0.3})
            t += 0.35
        groups = caption_groups(words)
        self.assertEqual(len(groups), 3)
        self.assertTrue(all(len(g["text"].split()) <= 6 for g in groups))
        self.assertEqual([g["text"] for g in groups], ["w0 w1 w2 w3 w4 w5", "w6", "w7 w8"])  # length cap, then the 0.8 s gap
        self.assertEqual(groups[0]["start"], 0.0)


class Timing(unittest.TestCase):
    def test_keycaps_end_when_the_next_press_starts(self) -> None:
        caps = [{"t": 1.0, "label": "→", "text": ""}, {"t": 1.4, "label": "→", "text": ""}, {"t": 5.0, "label": "G", "text": ""}]
        self.assertEqual(keycap_windows(caps), [[1.0, 1.4], [1.4, 2.3], [5.0, 5.9]])

    def test_captions_are_held_to_reading_time_but_not_into_the_next_line(self) -> None:
        groups = [{"text": "one two three", "start": 0.0, "end": 0.6}, {"text": "four five", "start": 1.0, "end": 1.4}]
        held = hold_captions(groups, total=10.0)
        self.assertAlmostEqual(held[0]["end"], 0.97)   # wants 1.4 s but the next line starts at 1.0
        self.assertAlmostEqual(held[1]["end"], 1.0 + 0.5 + 0.6)


class Pauses(unittest.TestCase):
    def test_a_pause_separates_each_narration_from_the_next(self) -> None:
        beats = {"size": [1280, 720], "scenes": [{"id": s, "start": i * 5.0, "end": i * 5.0 + 4.4, "beats": []} for i, s in enumerate(SCENES)]}
        words = {s: [{"text": "hi", "start": 0.1, "end": 0.3}] for s in SCENES}
        durations = {s: 4.0 for s in SCENES}
        with tempfile.TemporaryDirectory() as tmp:
            build(Path(tmp), beats, words, durations)
            index = (Path(tmp) / "index.html").read_text()
        starts = [float(x) for x in re.findall(r'data-composition-src="[^"]+" data-start="([\d.]+)"', index)]
        for a, b in zip(starts, starts[1:]):
            self.assertGreaterEqual(b - (a + 4.0), 0.4 - 1e-6)  # next narration starts 0.4 s after this one ends


class WordsCache(unittest.TestCase):
    def test_cache_path_changes_when_the_narration_audio_changes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            wav = Path(tmp) / "a.wav"
            wav.write_bytes(b"one")
            first = words_cache_path(Path(tmp), "a", wav)
            wav.write_bytes(b"two")
            self.assertNotEqual(first, words_cache_path(Path(tmp), "a", wav))


class AlignToScript(unittest.TestCase):
    def test_script_spelling_replaces_asr_text_when_counts_match(self) -> None:
        asr = [{"text": "culinator", "start": 0.0, "end": 0.4}, {"text": "opens", "start": 0.5, "end": 0.9}]
        self.assertEqual([w["text"] for w in align_to_script(asr, "Cullinator opens")], ["Cullinator", "opens"])

    def test_a_glued_word_is_split_across_its_time_span(self) -> None:
        asr = [{"text": "Press", "start": 0.0, "end": 0.4}, {"text": "Cto", "start": 0.4, "end": 0.7}, {"text": "compare", "start": 0.7, "end": 1.2}]
        out = align_to_script(asr, "Press C to compare")
        self.assertEqual([w["text"] for w in out], ["Press", "C", "to", "compare"])
        self.assertAlmostEqual(out[1]["start"], 0.4)
        self.assertAlmostEqual(out[2]["end"], 0.7)
        self.assertLess(out[1]["end"], out[2]["end"])


class Build(unittest.TestCase):
    def test_build_writes_a_composition_per_scene(self) -> None:
        beats = {"size": [1280, 720], "scenes": [
            {"id": s, "start": i * 5.0, "end": i * 5.0 + 5.0, "beats": [{"t": i * 5.0 + 1, "kind": "key", "keys": ["G"], "label": "grid"}]}
            for i, s in enumerate(SCENES)]}
        words: Dict[str, List[dict]] = {s: [{"text": "hello", "start": 0.2, "end": 0.6}, {"text": "there", "start": 0.7, "end": 1.1}] for s in SCENES}
        durations: Dict[str, float] = {s: 4.0 for s in SCENES}
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            build(out, beats, words, durations)
            files = sorted(p.name for p in (out / "compositions").glob("scene-*.html"))
            self.assertEqual(files, sorted(f"scene-{s}.html" for s in SCENES))
            for f in files:
                self.assertIn("data-composition-id", (out / "compositions" / f).read_text())
            index = (out / "index.html").read_text()
            self.assertIn('data-width="1280"', index)
            self.assertEqual(index.count("data-composition-src"), 10)
            self.assertIn("Press ? on any screen for help", (out / "compositions" / "scene-closing.html").read_text())


if __name__ == "__main__":
    unittest.main()
