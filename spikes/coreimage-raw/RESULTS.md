# Core Image RAW spike (2026-12-04, throwaway)

`rawspike.swift` develops a raw with Apple's `CIRAWFilter`, times it, and writes JPEGs.
Build: `swiftc -O rawspike.swift -o rawspike`; run: `./rawspike <raw> <outdir>` (reads the raw only).

Two Nikon D7100 NEFs (6000 x 4000, 24 MP), M1 Pro, macOS 26. Pixels rendered into our own buffer
(the first version used `createCGImage`, which returned before the work was done and gave false numbers).

| Step | Time |
|---|---|
| Open the file | ~200 ms |
| First full-size develop (decode + demosaic) | 160–220 ms (2.2 s once, the very first run: GPU kernels compiling, then cached by the OS) |
| Full-size develop again | ~80 ms |
| Slider change (exposure + white balance), 2560 px | median ~30 ms, worst 60 ms |
| Slider change, 1280 px | median ~21 ms, worst 30 ms |
| Draft mode | no faster for these files |
| Full edit (exposure, WB, highlight recovery, highlights/shadows, vibrance, contrast, 1.5° rotate, 4:5 crop) | 50–110 ms |
| JPEG encode + write (8.8 MP) | ~40 ms |
| Peak memory | ~1.25 GB (float working buffers at full size); ~250 MB when nothing is held at full size |

Controls available on these files: exposure, temperature/tint, boost, noise reduction, highlight recovery.
Not available: lens correction, local tone mapping. Crop, rotation, highlights/shadows, vibrance,
saturation and contrast are ordinary Core Image filters applied after the develop.

Apple's camera list: 942 models. CR3 and ARW not tried (no sample files here).
