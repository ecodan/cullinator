import json
import tempfile
import unittest

from explainer.director import OUT, output_dir
from pathlib import Path
from typing import Iterator, List

from playwright.sync_api import TimeoutError as PlaywrightTimeout

from explainer.director_core import BeatLog, SceneError, scene_length, seed_settings, step


def fake_clock(values: List[float]):
    it: Iterator[float] = iter(values)
    return lambda: next(it)


class StubPage:
    def __init__(self, fail: bool) -> None:
        self.fail: bool = fail
        self.waited: List[str] = []

    def wait_for_selector(self, selector: str, timeout: int = 0) -> None:
        self.waited.append(selector)
        if self.fail:
            raise PlaywrightTimeout("timeout")


class BeatLogTests(unittest.TestCase):
    def test_beatlog_orders_scenes_and_times_beats(self) -> None:
        log: BeatLog = BeatLog(fake_clock([0.0, 1.5, 3.0]))
        log.begin("grid")
        log.key(["Enter"], "open")
        log.end()
        data: dict = log.to_json()
        self.assertEqual(data["size"], [1280, 720])
        self.assertEqual(data["scenes"], [{"id": "grid", "start": 0.0, "end": 3.0,
                                           "beats": [{"t": 1.5, "kind": "key", "keys": ["Enter"], "label": "open"}]}])

    def test_click_and_type_beats_have_no_keys(self) -> None:
        log: BeatLog = BeatLog(fake_clock([0.0, 0.5, 0.9, 1.0]))
        log.begin("import")
        log.click("Open in Cull")
        log.type_("path")
        log.end()
        beats: list = log.to_json()["scenes"][0]["beats"]
        self.assertEqual([(b["kind"], b["keys"], b["label"]) for b in beats], [("click", [], "Open in Cull"), ("type", [], "path")])

    def test_begin_twice_raises(self) -> None:
        log: BeatLog = BeatLog(fake_clock([0.0, 1.0]))
        log.begin("a")
        with self.assertRaises(RuntimeError):
            log.begin("b")

    def test_end_without_begin_raises(self) -> None:
        with self.assertRaises(RuntimeError):
            BeatLog(fake_clock([0.0])).end()

    def test_beat_outside_a_scene_raises(self) -> None:
        with self.assertRaises(RuntimeError):
            BeatLog(fake_clock([0.0])).key(["A"], "keep")


class HelperTests(unittest.TestCase):
    def test_scene_length_takes_the_longer_and_pads(self) -> None:
        self.assertAlmostEqual(scene_length(10.0, 6.0), 10.4)
        self.assertAlmostEqual(scene_length(4.0, 9.0), 9.4)

    def test_step_runs_the_action_after_the_selector_appears(self) -> None:
        page: StubPage = StubPage(fail=False)
        ran: List[str] = []
        step(page, "marks", ".tile", lambda: ran.append("did"))
        self.assertEqual((page.waited, ran), ([".tile"], ["did"]))

    def test_step_names_scene_and_selector_on_timeout(self) -> None:
        page: StubPage = StubPage(fail=True)
        ran: List[str] = []
        with self.assertRaises(SceneError) as ctx:
            step(page, "compare", ".pane", lambda: ran.append("did"))
        self.assertIn("compare", str(ctx.exception))
        self.assertIn(".pane", str(ctx.exception))
        self.assertEqual(ran, [], "the action must not run when its target is missing")

    def test_seed_settings_always_suppresses_the_tour(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            seed_settings(Path(tmp), {"theme": "dark", "tour_seen": False})
            data: dict = json.loads((Path(tmp) / "support" / "settings.json").read_text())
        self.assertTrue(data["tour_seen"] and data["cull_hint_seen"])
        self.assertEqual(data["theme"], "dark")


if __name__ == "__main__":
    unittest.main()


class OnlyOutput(unittest.TestCase):
    def test_only_runs_write_to_their_own_folder(self) -> None:
        self.assertEqual(output_dir(None), OUT)
        self.assertEqual(output_dir("grid"), OUT / "only-grid")
