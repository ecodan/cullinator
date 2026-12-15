# Cullinator explainer: visual identity

## Style Prompt
A calm, technical product walkthrough. The real app is the hero: its screen sits in a plain Mac-style window on the
app's own dark canvas, and everything we add (captions, key caps, a scene chip) is quiet, small and legible, like a
tutorial from a careful colleague. Motion is short fades and small lifts, never flourishes.

## Colors (the app's dark theme, `app/ui/styles.css`)
| Role | Hex |
|---|---|
| Canvas | `#16181c` |
| Panel (window frame, cards) | `#1a1c21` |
| Raised (key caps, chips) | `#1e2126` |
| Line | `#2c3037` |
| Text | `#e6e8eb` |
| Muted text | `#a3a9b3` |
| Accent (key cap text, links) | `#8fc0ff` |
| Keep | `#7fe0c4` |
| Dump | `#f5a35c` |

## Typography
The app's system UI font stack: `-apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", Arial, sans-serif`.
Captions 30 px / 600, key caps 26 px / 600, scene chip 18 px / 600, closing card 40 px / 700.

## Motion
0.25 s fades for key caps, 0.4 s crossfade between scenes (the incoming scene fades in over the outgoing one), caption
groups fade in 0.15 s and out 0.12 s. Ease `power2.out` in, `power2.in` out. No exit animations on scenes except the
last.

## What NOT to do
- No pure white (`#fff`) or pure black; use the palette above.
- No drop shadows heavier than the app's own (one soft 0 6px 18px at low alpha on the window, nothing else).
- No emoji, no stock icons, no decorative gradients.
- No text outside the 1100 px safe box, and nothing over the UI that hides what the narration is describing.
- No real paths or names anywhere on screen: demo paths are `/tmp/cull-demo/...` only.
