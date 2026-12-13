# Explainer video

Builds a narrated overview of Cullinator from real recordings of the real UI on a synthetic shoot.
See `.specs/2026-12-13-explainer-video-design.md`. Run everything from the repository root.

    python3 -m explainer.demo_photos --out /tmp/cull-demo     # the synthetic shoot
    python3 -m unittest discover -s explainer/tests -t .      # tests

(Full instructions arrive with `build.sh`.)
