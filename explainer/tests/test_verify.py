import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from explainer.verify import VideoInfo, durations_match, forbidden_strings, probe

FFPROBE: dict = {
    "streams": [
        {"codec_type": "video", "width": 1280, "height": 720, "r_frame_rate": "30/1", "duration": "91.700000"},
        {"codec_type": "audio", "duration": "91.690000"},
    ],
    "format": {"duration": "91.700000"},
}


class Forbidden(unittest.TestCase):
    def test_forbidden_strings_finds_each_needle(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            a, b, c = (Path(tmp) / n for n in ("a.json", "b.html", "c.txt"))
            a.write_text('{"path": "/Users/someone/x"}')
            b.write_text("<p>hello Dan, welcome</p>")
            c.write_text("jane was here")
            found = forbidden_strings([a, b, c], ["/Users/", "dan", "jane"])
            self.assertEqual(len(found), 3)
            self.assertTrue(any("a.json" in f and "/Users/" in f for f in found))
            self.assertTrue(any("b.html" in f and "dan" in f for f in found))

    def test_forbidden_strings_clean_returns_empty(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            f = Path(tmp) / "ok.html"
            f.write_text("a standard abundant /tmp/cull-demo/Photos page")  # 'dan' only inside other words is fine
            self.assertEqual(forbidden_strings([f], ["/Users/", "dan"]), [])


class Probe(unittest.TestCase):
    def test_probe_parses_ffprobe_json(self) -> None:
        done = subprocess.CompletedProcess(args=[], returncode=0, stdout=json.dumps(FFPROBE), stderr="")
        with mock.patch("explainer.verify.subprocess.run", return_value=done):
            info = probe(Path("x.mp4"))
        self.assertEqual(info, VideoInfo(width=1280, height=720, fps=30.0, duration=91.7, audio_duration=91.69))

    def test_probe_without_audio_reports_none(self) -> None:
        data = {**FFPROBE, "streams": FFPROBE["streams"][:1]}
        done = subprocess.CompletedProcess(args=[], returncode=0, stdout=json.dumps(data), stderr="")
        with mock.patch("explainer.verify.subprocess.run", return_value=done):
            self.assertIsNone(probe(Path("x.mp4")).audio_duration)


class Durations(unittest.TestCase):
    def test_duration_check_allows_point_three_seconds(self) -> None:
        self.assertTrue(durations_match(91.7, 91.4))
        self.assertTrue(durations_match(91.4, 91.7))
        self.assertFalse(durations_match(91.7, 91.3))


if __name__ == "__main__":
    unittest.main()
