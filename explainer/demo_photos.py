"""A synthetic shoot for the explainer video: 24 scene-like JPEGs, no real photos, reproducible.

    python3 -m explainer.demo_photos --out /tmp/cull-demo
"""
import argparse
import math
import random
from dataclasses import dataclass
from pathlib import Path
from typing import List, Tuple

from PIL import Image, ImageDraw, ImageEnhance, ImageFilter

from explainer.log_config import create_logger

log = create_logger()

SIZE: Tuple[int, int] = (1600, 1067)
FOLDERS: Tuple[Tuple[str, str, str, str], ...] = (
    ("100CANON", "Canon", "Canon EOS R6", "IMG_{n}.JPG"),
    ("101NIKON", "NIKON CORPORATION", "NIKON Z 6", "DSC_{n}.JPG"),
)
PER_FOLDER: int = 12
FIRST_MINUTE: int = 8 * 60 + 10
LAST_MINUTE: int = 17 * 60 + 40
EXIF_IFD: int = 0x8769
DATE_TAG: int = 36867
# (sky top, horizon) at morning, midday, evening.
SKIES: Tuple[Tuple[Tuple[int, int, int], Tuple[int, int, int]], ...] = (
    ((92, 120, 170), (244, 190, 160)),
    ((58, 120, 196), (170, 212, 240)),
    ((60, 54, 112), (250, 150, 84)),
)


@dataclass
class DemoShoot:
    card: Path
    photos: Path
    archive: Path
    pair: Tuple[str, str]


def lerp(a: Tuple[int, int, int], b: Tuple[int, int, int], t: float) -> Tuple[int, int, int]:
    return (int(a[0] + (b[0] - a[0]) * t), int(a[1] + (b[1] - a[1]) * t), int(a[2] + (b[2] - a[2]) * t))


def sky_for(day_fraction: float) -> Tuple[Tuple[int, int, int], Tuple[int, int, int]]:
    """Blend the three keyframe skies by the time of day (0 = first shot, 1 = last)."""
    if day_fraction < 0.5:
        t: float = day_fraction / 0.5
        a, b = SKIES[0], SKIES[1]
    else:
        t = (day_fraction - 0.5) / 0.5
        a, b = SKIES[1], SKIES[2]
    return lerp(a[0], b[0], t), lerp(a[1], b[1], t)


def draw_scene(seed: int, day_fraction: float, variant: int = 0) -> Image.Image:
    """One scene: gradient sky, sun, layered hills, a water band. `variant` 1 is a near-twin of 0."""
    rnd: random.Random = random.Random(seed)
    w, h = SIZE
    top, horizon = sky_for(day_fraction)
    img: Image.Image = Image.new("RGB", SIZE)
    d: ImageDraw.ImageDraw = ImageDraw.Draw(img)
    water_y: int = int(h * rnd.uniform(0.70, 0.80))
    for y in range(water_y):
        d.line([(0, y), (w, y)], fill=lerp(top, horizon, y / water_y))
    sun_x: float = w * rnd.uniform(0.2, 0.8) + 8 * variant
    sun_r: int = rnd.randint(46, 96)
    sun_y: float = water_y * rnd.uniform(0.35, 0.8)
    d.ellipse([sun_x - sun_r, sun_y - sun_r, sun_x + sun_r, sun_y + sun_r], fill=lerp(horizon, (255, 246, 220), 0.7))
    for layer in range(3):
        base: float = water_y - (3 - layer) * rnd.uniform(40, 90)
        amp: float = rnd.uniform(30, 90)
        freq: float = rnd.uniform(1.2, 3.4)
        phase: float = rnd.uniform(0, 6.28) + 0.01 * variant
        shade: float = 0.25 + 0.2 * layer
        colour: Tuple[int, int, int] = lerp((24, 30, 44), horizon, shade)
        pts: List[Tuple[float, float]] = [(x, base + amp * math.sin(freq * x / w * 6.28 + phase)) for x in range(0, w + 8, 8)]
        d.polygon(pts + [(w, water_y), (0, water_y)], fill=colour)
    sea: Tuple[int, int, int] = lerp(top, (14, 24, 40), 0.55)
    d.rectangle([0, water_y, w, h], fill=sea)
    for _ in range(46):
        y: int = rnd.randint(water_y + 6, h - 6)
        x: int = rnd.randint(0, w)
        streak: int = rnd.randint(40, 220)
        d.line([(x, y), (x + streak, y)], fill=lerp(sea, horizon, rnd.uniform(0.15, 0.5)), width=rnd.randint(1, 3))
    for _ in range(rnd.randint(0, 4)):
        bx: float = rnd.uniform(0.1, 0.9) * w
        by: float = rnd.uniform(0.15, 0.4) * water_y
        d.arc([bx, by, bx + 26, by + 14], 200, 340, fill=(20, 22, 28), width=3)
    if variant:
        img = ImageEnhance.Brightness(img).enhance(0.97).filter(ImageFilter.GaussianBlur(1.4))
    return img


def exif_for(make: str, model: str, stamp: str) -> Image.Exif:
    exif: Image.Exif = Image.Exif()
    exif[271] = make
    exif[272] = model
    exif.get_ifd(EXIF_IFD)[DATE_TAG] = stamp
    return exif


def stamp_for(index: int, total: int) -> str:
    minute: int = FIRST_MINUTE + round(index * (LAST_MINUTE - FIRST_MINUTE) / (total - 1))
    return f"2026:12:12 {minute // 60:02d}:{minute % 60:02d}:{(index * 7) % 60:02d}"


def make_demo(root: Path) -> DemoShoot:
    """Write the card (two camera folders), and empty `photos` and `archive` folders under root."""
    card: Path = root / "Card"
    photos: Path = root / "Photos"
    archive: Path = root / "Archive"
    for folder in (photos, archive):
        folder.mkdir(parents=True, exist_ok=True)
    total: int = PER_FOLDER * len(FOLDERS)
    pair_names: List[str] = []
    for f, (folder, make, model, pattern) in enumerate(FOLDERS):
        out: Path = card / folder
        out.mkdir(parents=True, exist_ok=True)
        for i in range(PER_FOLDER):
            index: int = f * PER_FOLDER + i
            number: str = f"{4101 + i}" if f == 0 else f"{2201 + i}"
            name: str = pattern.format(n=number)
            is_twin: bool = f == 0 and i in (5, 6)
            scene: Image.Image = draw_scene(seed=1000 + (index - (1 if is_twin and i == 6 else 0)), day_fraction=index / (total - 1),
                                            variant=1 if is_twin and i == 6 else 0)
            scene.save(out / name, "JPEG", quality=88, exif=exif_for(make, model, stamp_for(index, total)))
            if is_twin:
                pair_names.append(name)
    log.info("demo shoot written to %s", root)
    return DemoShoot(card=card, photos=photos, archive=archive, pair=(pair_names[0], pair_names[1]))


def main() -> None:
    ap: argparse.ArgumentParser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True, type=Path, help="folder to create (for example /tmp/cull-demo)")
    args: argparse.Namespace = ap.parse_args()
    shoot: DemoShoot = make_demo(args.out)
    print(shoot.card, shoot.photos, shoot.archive)


if __name__ == "__main__":
    main()
