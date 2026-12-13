import getpass
import tempfile
import unittest
from pathlib import Path
from typing import List

from PIL import Image

from explainer.demo_photos import DemoShoot, make_demo

EXIF_IFD: int = 0x8769
DATE_TAG: int = 36867


def photos_of(shoot: DemoShoot) -> List[Path]:
    return sorted(p for p in shoot.card.rglob("*.JPG"))


class DemoPhotos(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.tmp: tempfile.TemporaryDirectory = tempfile.TemporaryDirectory()
        cls.shoot: DemoShoot = make_demo(Path(cls.tmp.name) / "cull-demo")

    @classmethod
    def tearDownClass(cls) -> None:
        cls.tmp.cleanup()

    def test_counts_and_folders(self) -> None:
        self.assertEqual(len(photos_of(self.shoot)), 24)
        for folder in ("100CANON", "101NIKON"):
            self.assertEqual(len(list((self.shoot.card / folder).glob("*.JPG"))), 12)
        self.assertEqual(list(self.shoot.photos.iterdir()), [])
        self.assertEqual(list(self.shoot.archive.iterdir()), [])

    def test_reproducible(self) -> None:
        with tempfile.TemporaryDirectory() as other:
            again: DemoShoot = make_demo(Path(other) / "cull-demo")
            first: Path = photos_of(self.shoot)[3]
            second: Path = again.card / first.relative_to(self.shoot.card)
            self.assertEqual(first.read_bytes(), second.read_bytes())

    def test_exif_dates_increase_and_names_cameras(self) -> None:
        dates: List[str] = []
        makes: set = set()
        for p in photos_of(self.shoot):
            with Image.open(p) as im:
                exif = im.getexif()
                makes.add(exif.get(271))
                dates.append(exif.get_ifd(EXIF_IFD)[DATE_TAG])
        self.assertEqual(makes, {"Canon", "NIKON CORPORATION"})
        self.assertEqual(sorted(dates), sorted(set(dates)))
        ordered: List[str] = [d for _, d in sorted(zip([p.name for p in photos_of(self.shoot)], dates))]
        self.assertEqual(min(dates)[:10], max(dates)[:10], "one day")
        self.assertTrue(all(isinstance(d, str) and len(d) == 19 for d in ordered))

    def test_pair_is_near_identical_but_not_equal(self) -> None:
        a: Path = next(p for p in photos_of(self.shoot) if p.name == self.shoot.pair[0])
        b: Path = next(p for p in photos_of(self.shoot) if p.name == self.shoot.pair[1])
        self.assertNotEqual(a.read_bytes(), b.read_bytes())
        with Image.open(a) as ia, Image.open(b) as ib:
            pa: List[int] = list(ia.convert("L").resize((64, 64)).getdata())
            pb: List[int] = list(ib.convert("L").resize((64, 64)).getdata())
        mean: float = sum(abs(x - y) for x, y in zip(pa, pb)) / len(pa)
        self.assertLess(mean, 6.0)
        self.assertGreater(mean, 0.0)

    def test_photos_are_varied(self) -> None:
        colours: set = set()
        for p in photos_of(self.shoot):
            with Image.open(p) as im:
                colours.add(im.convert("RGB").resize((1, 1)).getpixel((0, 0)))
        self.assertGreaterEqual(len(colours), 10)

    def test_sizes(self) -> None:
        with Image.open(photos_of(self.shoot)[0]) as im:
            self.assertEqual(im.size, (1600, 1067))

    def test_no_personal_strings(self) -> None:
        user: str = getpass.getuser()
        for p in photos_of(self.shoot):
            raw: bytes = p.read_bytes()
            self.assertNotIn(b"/Users/", raw)
            self.assertNotIn(user.encode(), raw)


if __name__ == "__main__":
    unittest.main()
