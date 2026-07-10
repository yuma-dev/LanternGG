# Augment / Prismatic-Item CV+OCR test suite

Validates detecting **which augments / prismatic items** are on offer in Arena,
from screen pixels alone - so the in-game overlay can be built and tuned without
playing 30-minute live matches. Fixtures are real frames pulled from a recorded
clip (1920×1080, 60fps).

## Result

```
layout:  6/6      (3-card vs 2-card screen auto-detected)
rarity:  16/16    (gold / silver / prismatic per card)
names:   17/17    (every augment + item matched; action card -> none)
```

100% on real *compressed* video with **no upscaling or thresholding**. The OCR
engine is Windows' native `Windows.Media.Ocr` - the same engine the production
app calls via the Rust `windows` crate, so harness ↔ production parity is real.

## Run

```bash
node run.cjs           # all fixtures
node run.cjs items     # only fixtures matching "items"
```

Requires `ffmpeg`/`ffprobe` on PATH and Windows PowerShell 5.1 (`powershell.exe`)
for the WinRT OCR call. Writes `last-run.json`; keeps name crops in `.work/`.

## Visualize (overlay video)

```bash
node visualize.cjs [inputVideo] [outputMp4] [--fresh]
```

Scans the clip at 2 Hz (a realistic overlay cadence), runs the real
detect→crop→OCR→match pipeline on frames where a selection screen is present
(gameplay frames are skipped), and burns boxes + matched labels into an mp4.
Boxes are color-coded - gold/silver/prismatic augments, teal for items - and
held across brief detection dropouts (e.g. a hover tooltip occluding the names),
mimicking real overlay latency. Detections cache to `.viz-cache.json`; omit
`--fresh` to re-render (geometry/label tweaks only) without rescanning.

## Pipeline

1. **Detect screen + rarity** (`lib/vision.cjs`) - scan the bright card frame
   bars. Card present ⇒ a continuous bright vertical bar. Rarity from the average
   frame color: `R−B > 20` → gold, `R−B < −10` → prismatic, near-grey/desaturated
   → silver. Picks 3-card vs 2-card layout by which has more framed slots.
2. **Crop name regions** (`lib/geometry.cjs`) - fixed positions as *fractions* of
   the frame, so they scale to any resolution.
3. **OCR** (`lib/ocr.cjs` → `ocr.ps1`) - WinRT `Windows.Media.Ocr` per crop.
4. **Match** (`lib/match.cjs`) - longest dictionary name that appears as a
   substring of the OCR text (bounded fuzzy fallback). A prismatic-bordered card
   searches **augments ∪ prismatic items**; gold/silver search augments only.

## Key findings (drove the design)

- The augment **name** is the white bold line; the colored prefix
  (`Wealthy:`, `Leveled Up:`) and category tag (`Damage`, `General`) are **not**
  part of the name and OCR them garbled - substring-of-name matching ignores that.
- A prismatic border can be a prismatic **augment** *or* a prismatic **item**
  (the item picker reuses the prismatic frame). The matcher must search both;
  the name disambiguates.
- `data/augments.json` (metasrc, 237) was **missing** items like Puppeteer /
  Night Harvester / Mirage Blade because those are prismatic *items*, in
  `data/prismatic.json`. Community Dragon (`cdragon/arena/en_us.json`, 226
  augments, `rarity` 0/1/2 = silver/gold/prismatic) is the authoritative augment
  source if the metasrc list ever proves stale.

## Geometry constants (1920×1080 reference → port to Rust as fractions)

```
3-card centers X:  0.315, 0.499, 0.684   (half-width 0.078 of W)
2-card centers X:  0.377, 0.623          (half-width 0.074 of W)
name band:         y 0.350 .. 0.438 of H
frame sample y:    0.130 .. 0.648 of H, at the card's left/right edge cols
```

## Production port notes

**Ported to Rust (2026-06-26).** This pipeline now lives in
`src-tauri/src/augment_cv.rs` (geometry + rarity + matcher) and `augment_ocr.rs`
(`Windows.Media.Ocr` over a `SoftwareBitmap` from a BGRA8 buffer - no temp files,
no Tesseract). A parity test scores the Rust port against these same fixtures:

```
cd src-tauri && cargo test --test augment_cv -- --nocapture   # 6/6, 16/16, 17/17
```

The live scanner is the `scan_augments` Tauri command (capture via `capture.rs` →
detect → OCR → match), triggered by F8 in-game. See `docs/ingame-overlay-plan.md`.
This Node harness remains the offline source of truth for tuning geometry/rarity
constants before re-validating the Rust side.

## Fixtures

| file | screen | contents |
|---|---|---|
| `aug3_gold_s14`    | 3-card augments | Thread the Needle / Stats on Stats! / Demon's Dance (all gold) |
| `aug3_leveled_s10` | 3-card augments | We'll Be Right Back / Stats on Stats! / Extendo-Arm ("Leveled Up:" prefix) |
| `aug3_mixed_s07`   | 3-card augments | Mad Scientist (prismatic) / Heavy Hitter (silver) / Goliath (prismatic) |
| `items_s22`        | prismatic items | Puppeteer / Night Harvester / Mirage Blade |
| `items_s29`        | prismatic items | Force Of Entropy / Night Harvester / Moonflair Spellblade |
| `replace_s03`      | 2-card replace | Replace Augment (action → none) / Heavy Hitter (silver) |

Add more by dropping a `<name>.png` frame + `<name>.json` ground truth in
`fixtures/`. To find augment moments in a new clip, see `survey/` workflow:
crop the three name bands per second and OCR them to auto-propose labels.
