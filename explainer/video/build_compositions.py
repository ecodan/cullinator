"""Turn beats.json, narration word timings and durations into Hyperframes compositions.

    python3 -m explainer.video.build_compositions

Reads explainer/out/{beats.json,durations.json,audio/*.wav,recording.webm}, transcribes each wav once for word
timings (cached in explainer/out/words/), converts the recording to mp4, and writes explainer/video/index.html and
explainer/video/compositions/scene-<id>.html.
"""
import difflib
import hashlib
import html
import json
import re
import shutil
import subprocess
from pathlib import Path
from typing import Dict, List, TypedDict

from explainer.log_config import create_logger
from explainer.scenes import SCENES, load_durations, read_script

log = create_logger()

HERE: Path = Path(__file__).resolve().parent
OUT: Path = HERE.parent / "out"
WIDTH: int = 1280
HEIGHT: int = 720
CROSSFADE: float = 0.4
KEYCAP_SHOWN: float = 0.9
CHIP_SHOWN: float = 2.5
FONT: str = '-apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", Arial, sans-serif'

# Window geometry: 0.8125 of the recording (1040x585) under a 24 px title bar, captions in the strip below.
WIN_X: int = 120
WIN_Y: int = 12
WIN_W: int = 1040
BAR_H: int = 24
VID_H: int = 585

TITLES: Dict[str, str] = {
    "title": "Cullinator", "import": "1 · Import", "grid": "2 · Cull: the grid", "marks": "2 · Cull: marks and scores",
    "compare": "2 · Cull: compare", "superimpose": "2 · Cull: superimpose", "edits": "2 · Cull: quick edits",
    "assistant": "The Assistant", "organize": "3 · Organize", "closing": "Cullinator",
}
STEPS: List[str] = ["Import", "Cull", "Organize"]
HELP_LINE: str = "Press ? on any screen for help"

KEY_GLYPHS: Dict[str, str] = {
    "Meta": "⌘", "Shift": "⇧", "Alt": "⌥", "Control": "⌃", "Enter": "↩", "Escape": "esc", "Space": "␣", "Tab": "⇥",
    "Backspace": "⌫", "ArrowRight": "→", "ArrowLeft": "←", "ArrowUp": "↑", "ArrowDown": "↓",
}


class Keycap(TypedDict):
    t: float
    label: str
    text: str


class SceneWindow(TypedDict):
    id: str
    start: float
    end: float
    keycaps: List[Keycap]


def keycap_label(keys: List[str]) -> str:
    """'Meta','1' becomes '⌘1': modifiers and named keys as glyphs, letters upper-case."""
    return "".join(KEY_GLYPHS.get(k, k.upper() if len(k) == 1 else k) for k in keys)


def scene_windows(beats: dict) -> List[SceneWindow]:
    """Each scene's slice of the recording, with its labelled key presses at scene-relative times."""
    windows: List[SceneWindow] = []
    for s in beats["scenes"]:
        caps: List[Keycap] = [{"t": round(b["t"] - s["start"], 3), "label": keycap_label(b["keys"]), "text": b["label"]}
                              for b in s["beats"] if b["kind"] == "key" and b.get("label")]
        windows.append({"id": s["id"], "start": s["start"], "end": s["end"], "keycaps": caps})
    return windows


def caption_groups(words: List[dict], max_words: int = 6, max_gap: float = 0.6) -> List[dict]:
    """Group word timings into caption lines: break on a long pause, on sentence end, or at max_words."""
    groups: List[dict] = []
    cur: List[dict] = []
    for w in words:
        if cur and (w["start"] - cur[-1]["end"] > max_gap or len(cur) >= max_words or cur[-1]["text"].rstrip().endswith((".", "?", "!"))):
            groups.append(_group(cur))
            cur = []
        cur.append(w)
    if cur:
        groups.append(_group(cur))
    return groups


def _group(ws: List[dict]) -> dict:
    return {"text": " ".join(w["text"].strip() for w in ws), "start": ws[0]["start"], "end": ws[-1]["end"]}


def hold_captions(groups: List[dict], total: float) -> List[dict]:
    """Keep each line up long enough to read (0.5 s + 0.3 s a word), but never into the next line or past the scene."""
    held: List[dict] = []
    for i, g in enumerate(groups):
        floor: float = g["start"] + 0.5 + 0.3 * len(g["text"].split())
        limit: float = groups[i + 1]["start"] - 0.03 if i + 1 < len(groups) else total - 0.2
        held.append({**g, "end": min(max(g["end"], floor), max(limit, g["end"]))})
    return held


def keycap_windows(caps: List[Keycap], shown: float = KEYCAP_SHOWN) -> List[List[float]]:
    """[start, end] per key cap: shown for `shown` seconds, or until the next press so caps never stack."""
    return [[c["t"], min(c["t"] + shown, caps[i + 1]["t"]) if i + 1 < len(caps) else c["t"] + shown] for i, c in enumerate(caps)]


def align_to_script(words: List[dict], script: str) -> List[dict]:
    """Keep the transcript's timings but show the script's own spelling and words.

    Where the recogniser glued or split words ("Cto" for "C to"), the script words share that span by length."""
    tokens: List[str] = script.split()
    norm = lambda w: re.sub(r"[^a-z0-9]", "", w.lower())  # noqa: E731
    sm: difflib.SequenceMatcher = difflib.SequenceMatcher(None, [norm(w["text"]) for w in words], [norm(t) for t in tokens], autojunk=False)
    out: List[dict] = []
    for op, a0, a1, b0, b1 in sm.get_opcodes():
        if op == "equal":
            out += [{**words[a0 + i], "text": tokens[b0 + i]} for i in range(b1 - b0)]
        elif op == "replace" or op == "insert":
            if a1 == a0:  # script words with no transcript counterpart: borrow the previous word's end
                t: float = out[-1]["end"] if out else 0.0
                out += [{"text": tok, "start": t, "end": t} for tok in tokens[b0:b1]]
                continue
            start: float = words[a0]["start"]
            end: float = words[a1 - 1]["end"]
            lens: List[int] = [max(len(tok), 1) for tok in tokens[b0:b1]]
            t = start
            for tok, n in zip(tokens[b0:b1], lens):
                dur: float = (end - start) * n / sum(lens)
                out.append({"text": tok, "start": t, "end": t + dur})
                t += dur
        # 'delete': transcript words the script does not have are dropped
    return out


def _esc(s: str) -> str:
    return html.escape(s, quote=True)


def _scene_html(win: SceneWindow, length: float, audio: float, groups: List[dict], first: bool, last: bool) -> str:
    sid: str = win["id"]
    comp: str = f"scene-{sid}"
    p: str = f"s-{sid}"
    caps_html: str = "".join(
        f'<div class="keycap" id="{p}-k{i}"><span class="kc-key">{_esc(c["label"])}</span><span class="kc-text">{_esc(c["text"])}</span></div>'
        for i, c in enumerate(win["keycaps"]))
    groups_html: str = "".join(f'<div class="cg" id="{p}-c{i}">{_esc(g["text"])}</div>' for i, g in enumerate(groups))
    closing: str = ""
    if sid == "closing":
        steps: str = '<span class="arrow">→</span>'.join(f'<span class="step">{_esc(s)}</span>' for s in STEPS)
        closing = f'<div class="endcard" id="{p}-end"><div class="steps">{steps}</div><div class="help">{_esc(HELP_LINE)}</div></div>'
    stage_in: str = "" if first else f'tl.from("#{p}-stage", {{ opacity: 0, duration: {CROSSFADE}, ease: "power2.out" }}, 0);'
    js_caps: str = json.dumps(keycap_windows(win["keycaps"]))
    js_groups: str = json.dumps([[g["start"], g["end"]] for g in groups])
    end_fade: str = f'tl.to("#{p}-stage", {{ opacity: 0, duration: 0.5, ease: "power2.in" }}, {length - 0.5:.3f});' if last else ""
    end_card: str = (f'tl.from("#{p}-end", {{ opacity: 0, y: 14, duration: 0.5, ease: "power2.out" }}, {max(length - 4.2, 0.4):.3f});'
                     if closing else "")
    return f"""<template id="{comp}-template">
  <div data-composition-id="{comp}" data-width="{WIDTH}" data-height="{HEIGHT}">
    <div class="stage" id="{p}-stage">
      <div class="window">
        <div class="bar"><i></i><i></i><i></i></div>
        <video id="{p}-video" data-start="0" data-duration="{length:.3f}" data-track-index="0" data-media-start="{win['start']:.3f}"
               src="../media/recording.mp4" muted playsinline></video>
      </div>
      <div class="chip" id="{p}-chip">{_esc(TITLES[sid])}</div>
      <div class="keys">{caps_html}</div>
      {closing}
      <div class="captions">{groups_html}</div>
      <audio id="{p}-audio" data-start="0" data-duration="{audio:.3f}" data-track-index="2" src="../media/audio/{sid}.wav" data-volume="1"></audio>
    </div>
    <style>
      [data-composition-id="{comp}"] {{ width: {WIDTH}px; height: {HEIGHT}px; font-family: {FONT}; }}
      [data-composition-id="{comp}"] .stage {{ position: absolute; inset: 0; background: #16181c; overflow: hidden; }}
      [data-composition-id="{comp}"] .window {{ position: absolute; left: {WIN_X}px; top: {WIN_Y}px; width: {WIN_W}px; height: {BAR_H + VID_H}px;
        background: #1a1c21; border: 1px solid #2c3037; border-radius: 10px; overflow: hidden; box-shadow: 0 6px 18px rgba(0,0,0,.28); }}
      [data-composition-id="{comp}"] .bar {{ height: {BAR_H}px; display: flex; align-items: center; gap: 7px; padding-left: 12px; background: #1e2126; }}
      [data-composition-id="{comp}"] .bar i {{ width: 10px; height: 10px; border-radius: 50%; background: #2c3037; display: block; }}
      [data-composition-id="{comp}"] video {{ display: block; width: {WIN_W}px; height: {VID_H}px; }}
      [data-composition-id="{comp}"] .chip {{ position: absolute; left: {WIN_X + 14}px; top: {WIN_Y + BAR_H + 12}px; padding: 6px 12px; border-radius: 8px;
        background: #1e2126; color: #e6e8eb; font-size: 20px; font-weight: 600; border: 1px solid #2c3037; }}
      [data-composition-id="{comp}"] .keys {{ position: absolute; left: 0; width: {WIDTH}px; top: {WIN_Y + BAR_H + VID_H - 86}px; height: 56px;
        display: flex; justify-content: center; align-items: center; }}
      [data-composition-id="{comp}"] .keycap {{ position: absolute; display: flex; gap: 12px; align-items: center; padding: 8px 18px; border-radius: 12px;
        background: #1e2126; border: 1px solid #2c3037; opacity: 0; white-space: nowrap; }}
      [data-composition-id="{comp}"] .kc-key {{ color: #8fc0ff; font-size: 26px; font-weight: 600; }}
      [data-composition-id="{comp}"] .kc-text {{ color: #a3a9b3; font-size: 20px; }}
      [data-composition-id="{comp}"] .endcard {{ position: absolute; left: {WIN_X + 150}px; top: 210px; width: 740px; padding: 36px 40px; border-radius: 14px;
        background: #1a1c21; border: 1px solid #2c3037; text-align: center; box-sizing: border-box; }}
      [data-composition-id="{comp}"] .steps {{ display: flex; justify-content: center; align-items: center; gap: 22px; color: #e6e8eb; font-size: 40px; font-weight: 700; }}
      [data-composition-id="{comp}"] .arrow {{ color: #8fc0ff; }}
      [data-composition-id="{comp}"] .help {{ margin-top: 22px; color: #a3a9b3; font-size: 24px; }}
      [data-composition-id="{comp}"] .captions {{ position: absolute; left: 0; width: {WIDTH}px; top: {WIN_Y + BAR_H + VID_H + 14}px; height: 70px; }}
      [data-composition-id="{comp}"] .cg {{ position: absolute; left: 90px; width: 1100px; top: 0; text-align: center; color: #e6e8eb; font-size: 30px;
        font-weight: 600; line-height: 1.25; opacity: 0; }}
    </style>
    <script src="https://cdn.jsdelivr.net/npm/gsap@3.14.2/dist/gsap.min.js"></script>
    <script>
      window.__timelines = window.__timelines || {{}};
      const tl = gsap.timeline({{ paused: true }});
      {stage_in}
      tl.from("#{p}-chip", {{ opacity: 0, y: -8, duration: 0.3, ease: "power2.out" }}, 0.3);
      tl.to("#{p}-chip", {{ opacity: 0, duration: 0.3, ease: "power2.in" }}, {CHIP_SHOWN});
      {end_card}
      const capWindows = {js_caps};
      capWindows.forEach(function (w, i) {{
        const el = "#{p}-k" + i;
        const fade = Math.min(0.25, (w[1] - w[0]) / 2);
        tl.fromTo(el, {{ opacity: 0, y: 8 }}, {{ opacity: 1, y: 0, duration: fade, ease: "power2.out" }}, w[0]);
        tl.to(el, {{ opacity: 0, duration: fade, ease: "power2.in" }}, w[1] - fade);
        tl.set(el, {{ opacity: 0, visibility: "hidden" }}, w[1]);
      }});
      const groups = {js_groups};
      groups.forEach(function (g, i) {{
        const el = "#{p}-c" + i;
        tl.fromTo(el, {{ opacity: 0, y: 6 }}, {{ opacity: 1, y: 0, duration: 0.15, ease: "power2.out" }}, g[0]);
        tl.to(el, {{ opacity: 0, duration: 0.12, ease: "power2.in" }}, g[1] - 0.12);
        tl.set(el, {{ opacity: 0, visibility: "hidden" }}, g[1]);
      }});
      {end_fade}
      window.__timelines["{comp}"] = tl;
    </script>
  </div>
</template>
"""


def _index_html(placements: List[dict], total: float) -> str:
    clips: str = "\n    ".join(
        f'<div id="el-{pl["id"]}" data-composition-id="scene-{pl["id"]}" data-composition-src="compositions/scene-{pl["id"]}.html" '
        f'data-start="{pl["start"]:.3f}" data-duration="{pl["length"]:.3f}" data-track-index="{1 + i % 2}" style="z-index: {i + 1}"></div>'
        for i, pl in enumerate(placements))
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Cullinator overview</title>
  <style>html, body {{ margin: 0; background: #16181c; }}</style>
  <script src="https://cdn.jsdelivr.net/npm/gsap@3.14.2/dist/gsap.min.js"></script>
</head>
<body>
  <div id="main" data-composition-id="main" data-start="0" data-duration="{total:.3f}" data-width="{WIDTH}" data-height="{HEIGHT}">
    {clips}
  </div>
  <script>
    window.__timelines = window.__timelines || {{}};
    window.__timelines["main"] = gsap.timeline({{ paused: true }});
  </script>
</body>
</html>
"""


def build(out_dir: Path, beats: dict, words: Dict[str, List[dict]], durations: Dict[str, float]) -> None:
    """Write index.html and one compositions/scene-<id>.html per scene. Scenes overlap by the crossfade."""
    comp_dir: Path = out_dir / "compositions"
    comp_dir.mkdir(parents=True, exist_ok=True)
    windows: List[SceneWindow] = scene_windows(beats)
    placements: List[dict] = []
    cursor: float = 0.0
    for i, win in enumerate(windows):
        length: float = max(win["end"] - win["start"], durations[win["id"]] + 2 * CROSSFADE)  # a 0.4 s pause survives the overlap
        groups: List[dict] = hold_captions(caption_groups(words[win["id"]]), length)
        (comp_dir / f"scene-{win['id']}.html").write_text(_scene_html(win, length, durations[win["id"]], groups, first=i == 0, last=i == len(windows) - 1))
        placements.append({"id": win["id"], "start": cursor, "length": length})
        cursor += length - CROSSFADE
    total: float = cursor + CROSSFADE
    (out_dir / "index.html").write_text(_index_html(placements, total))
    log.info("wrote %d scene compositions, %.1f s in all", len(windows), total)


def words_cache_path(cache: Path, sid: str, wav: Path) -> Path:
    """One cache file per narration take: new audio gets a new path, so old timings are never reused."""
    return cache / f"{sid}.{hashlib.sha1(wav.read_bytes()).hexdigest()[:10]}.json"


def transcribe_all(durations: Dict[str, float]) -> Dict[str, List[dict]]:
    """Word timings per scene from the narration wavs, cached so a rebuild does not re-run whisper."""
    cache: Path = OUT / "words"
    cache.mkdir(exist_ok=True)
    script: Dict[str, str] = read_script(HERE.parent / "script.txt")
    words: Dict[str, List[dict]] = {}
    for sid in SCENES:
        f: Path = words_cache_path(cache, sid, OUT / "audio" / f"{sid}.wav")
        if not f.exists():
            log.info("transcribing %s", sid)
            subprocess.run(["npx", "--yes", "hyperframes", "transcribe", str(OUT / "audio" / f"{sid}.wav"), "--dir", str(cache / sid), "--json"],
                           check=True, capture_output=True, text=True)
            raw: Path = next((cache / sid).glob("transcript.json"))
            f.write_text(json.dumps(json.loads(raw.read_text())))
        words[sid] = align_to_script(json.loads(f.read_text()), script[sid])
    return words


def main() -> None:
    durations: Dict[str, float] = load_durations(OUT / "durations.json")
    media: Path = HERE / "media"
    (media / "audio").mkdir(parents=True, exist_ok=True)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(OUT / "recording.webm"), "-r", "30", "-c:v", "libx264", "-pix_fmt", "yuv420p",
                    "-crf", "16", "-g", "30", "-an", str(media / "recording.mp4")], check=True)
    for sid in SCENES:
        shutil.copy(OUT / "audio" / f"{sid}.wav", media / "audio" / f"{sid}.wav")
    beats: dict = json.loads((OUT / "beats.json").read_text())
    build(HERE, beats, transcribe_all(durations), durations)


if __name__ == "__main__":
    main()
