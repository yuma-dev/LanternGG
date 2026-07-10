//! Arena augment / prismatic-item detection from screen pixels.
//!
//! Direct port of the validated test harness `tests/augments/lib/{geometry,vision,match}.cjs`
//! (see `tests/augments/README.md`). Operates on an in-memory pixel buffer so it works on both
//! a decoded PNG (the parity test, RGBA) and a live screen capture (BGRA). No upscaling or
//! thresholding is needed - Windows' OCR reads the names directly (see `augment_ocr.rs`).
//!
//! Pipeline: `detect_screen` (layout + per-card rarity from the bright frame bars) →
//! `name_rect` (where to crop each card's name for OCR) → `Dict::best_match` (longest
//! dictionary name that is a substring of the OCR text, bounded-fuzzy fallback).

use serde::Serialize;
use serde_json::Value;

// ---------------------------------------------------------------------------
// Pixel buffer
// ---------------------------------------------------------------------------

/// Channel order of the backing buffer. PNG decode gives RGBA; GDI/WGC capture gives BGRA.
#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    Rgb,
    Rgba,
    Bgra,
}

/// A borrowed, tightly-packed image. `pixel` returns (r,g,b) as f64 regardless of channel order.
pub struct Frame<'a> {
    pub buf: &'a [u8],
    pub w: i32,
    pub h: i32,
    pub order: Order,
}

impl<'a> Frame<'a> {
    #[inline]
    fn bpp(&self) -> usize {
        match self.order {
            Order::Rgb => 3,
            _ => 4,
        }
    }

    #[inline]
    fn pixel(&self, x: i32, y: i32) -> (f64, f64, f64) {
        let i = (y as usize * self.w as usize + x as usize) * self.bpp();
        let (r, g, b) = match self.order {
            Order::Rgb | Order::Rgba => (self.buf[i], self.buf[i + 1], self.buf[i + 2]),
            Order::Bgra => (self.buf[i + 2], self.buf[i + 1], self.buf[i]),
        };
        (r as f64, g as f64, b as f64)
    }

    /// Crop a sub-rectangle into a tightly-packed BGRA8 buffer (the format WinRT OCR wants).
    /// The rect is clamped to the frame; returns (width, height, buffer).
    pub fn crop_bgra(&self, r: Rect) -> (i32, i32, Vec<u8>) {
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = (r.x + r.w).min(self.w);
        let y1 = (r.y + r.h).min(self.h);
        let cw = (x1 - x0).max(0);
        let ch = (y1 - y0).max(0);
        let mut out = vec![0u8; (cw * ch * 4) as usize];
        for yy in 0..ch {
            for xx in 0..cw {
                let (r_, g_, b_) = self.pixel(x0 + xx, y0 + yy);
                let o = ((yy * cw + xx) * 4) as usize;
                out[o] = b_ as u8;
                out[o + 1] = g_ as u8;
                out[o + 2] = r_ as u8;
                out[o + 3] = 255;
            }
        }
        (cw, ch, out)
    }
}

#[inline]
fn lum((r, g, b): (f64, f64, f64)) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[inline]
fn sat((r, g, b): (f64, f64, f64)) -> f64 {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    if mx == 0.0 {
        0.0
    } else {
        (mx - mn) / mx
    }
}

// JS Math.round (half up). Coordinates are always positive here, so round-half-away matches.
#[inline]
fn jround(v: f64) -> i32 {
    v.round() as i32
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

// Name band as a fraction of SCREEN height. The augment name sits in the upper-middle of the
// card; across the UI-scale range we've measured it stays ~0.38, so a band a bit wider than the
// text tolerates scale variation (the matcher ignores the category tag that may also fall in it).
const NAME_TOP: f64 = 0.34;
const NAME_H: f64 = 0.13; // 0.34 .. 0.47
// Vertical band used both for the card-border column profile and the rarity color sample.
const FRAME_Y0: f64 = 0.10;
const FRAME_Y1: f64 = 0.78;
const RAR_Y0: f64 = 0.16;
const RAR_Y1: f64 = 0.64;
// Smoothed column-profile value above which a column is part of a (bright) card border.
const BORDER_TH: f64 = 0.42;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// A detected card: position is found adaptively (not assumed), so it works across UI scales /
/// resolutions. `cx`/`half_w` are fractions of the frame width.
#[derive(Clone, Debug, Serialize)]
pub struct Card {
    pub slot: usize,
    pub rarity: String,
    pub cx: f64,
    pub half_w: f64,
}

pub struct Detection {
    pub id: &'static str, // "3card" | "2card"
    pub cards: Vec<Card>,
}

/// Name crop rectangle for OCR: centered on the card, full card width + small margin.
pub fn name_rect(card: &Card, w: i32, h: i32) -> Rect {
    let cx = card.cx * w as f64;
    let hw = card.half_w * w as f64 + 10.0; // margin so edge glyphs aren't clipped
    Rect {
        x: jround(cx - hw),
        w: jround(hw * 2.0),
        y: jround(NAME_TOP * h as f64),
        h: jround(NAME_H * h as f64),
    }
}

/// Full card bounding box (for anchoring an overlay chip), x = card span, y = the frame band.
pub fn card_rect(card: &Card, w: i32, h: i32) -> Rect {
    let cx = card.cx * w as f64;
    let hw = card.half_w * w as f64;
    let y0 = jround(FRAME_Y0 * h as f64);
    let y1 = jround(FRAME_Y1 * h as f64);
    Rect {
        x: jround(cx - hw),
        y: y0,
        w: jround(hw * 2.0),
        h: y1 - y0,
    }
}

/// A cheap content fingerprint of a card's name band: an FNV hash of the bright-pixel (white
/// text) pattern across a coarse grid. Stable for the same augment, changes when the card's text
/// changes - so a reroll (which keeps the same rarity) is detected even though the layout/rarity
/// signature is unchanged. The name sits on the dark card body, away from the shimmering border,
/// so the pattern is stable frame-to-frame.
pub fn card_fingerprint(f: &Frame, card: &Card) -> u64 {
    let r = name_rect(card, f.w, f.h);
    let (cols, rows) = (12i32, 3i32);
    let mut hash: u64 = 0xcbf29ce484222325; // FNV-1a offset
    for gy in 0..rows {
        let y0 = r.y + r.h * gy / rows;
        let y1 = r.y + r.h * (gy + 1) / rows;
        for gx in 0..cols {
            let x0 = r.x + r.w * gx / cols;
            let x1 = r.x + r.w * (gx + 1) / cols;
            let (mut bright, mut total) = (0i32, 0i32);
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    if x >= 0 && x < f.w && y >= 0 && y < f.h {
                        total += 1;
                        if lum(f.pixel(x, y)) > 140.0 {
                            bright += 1;
                        }
                    }
                    x += 3;
                }
                y += 3;
            }
            // 0..3 bright-fraction bucket per cell (coarse, so shimmer doesn't flip it)
            let q = if total > 0 { (bright * 4 / total).min(3) as u64 } else { 0 };
            hash = (hash ^ q).wrapping_mul(0x100000001b3); // FNV-1a prime
        }
    }
    hash
}

// ---------------------------------------------------------------------------
// Vision - adaptive card detection from the column brightness profile
// ---------------------------------------------------------------------------

/// Per-column fraction of bright pixels over the frame band, smoothed. Card borders (the glowing
/// frame edges) are tall bright columns and show up as peaks; gaps and interiors are low.
fn column_profile(f: &Frame) -> Vec<f64> {
    let (w, h) = (f.w, f.h);
    let y0 = (FRAME_Y0 * h as f64) as i32;
    let y1 = (FRAME_Y1 * h as f64) as i32;
    let mut prof = vec![0.0f64; w.max(0) as usize];
    for x in 0..w {
        let (mut n, mut t) = (0i32, 0i32);
        let mut y = y0;
        while y < y1 {
            if y >= 0 && y < h {
                t += 1;
                if lum(f.pixel(x, y)) > 90.0 {
                    n += 1;
                }
            }
            y += 2;
        }
        prof[x as usize] = if t > 0 { n as f64 / t as f64 } else { 0.0 };
    }
    // smooth (radius 3)
    let r = 3i32;
    let mut sm = vec![0.0f64; w.max(0) as usize];
    for x in 0..w {
        let (mut s, mut c) = (0.0, 0);
        for k in -r..=r {
            let xx = x + k;
            if xx >= 0 && xx < w {
                s += prof[xx as usize];
                c += 1;
            }
        }
        sm[x as usize] = s / c as f64;
    }
    sm
}

/// Centers (px) of bright border columns: runs above BORDER_TH, merging clusters that are close.
fn border_centers(sm: &[f64], w: i32) -> Vec<i32> {
    let mut runs: Vec<(i32, i32)> = Vec::new();
    let mut st = -1i32;
    for x in 0..w {
        if sm[x as usize] > BORDER_TH {
            if st < 0 {
                st = x;
            }
        } else if st >= 0 {
            runs.push((st, x - 1));
            st = -1;
        }
    }
    if st >= 0 {
        runs.push((st, w - 1));
    }
    let gap = (0.012 * w as f64) as i32; // merge clusters within ~1.2% of width
    let mut merged: Vec<(i32, i32)> = Vec::new();
    for r in runs {
        if let Some(last) = merged.last_mut() {
            if r.0 - last.1 < gap {
                last.1 = r.1;
                continue;
            }
        }
        merged.push(r);
    }
    merged.into_iter().filter(|(a, b)| b - a >= 2).map(|(a, b)| (a + b) / 2).collect()
}

/// `color_frac` = fraction of bright border pixels with saturation > 0.20.
fn classify_rarity_rgb(avg: (f64, f64, f64), color_frac: f64) -> &'static str {
    let (r, _g, b) = avg;
    let rb = r - b;
    // Gold is warm (R≫B) and is the only warm frame, so the tint settles it first.
    if rb > 20.0 {
        return "gold";
    }
    // Prismatic vs silver can't be told apart by AVERAGE color when the prismatic frame is a
    // washed-out lavender (a pale prismatic and a cool-grey silver both average to ~[.. , .., +B]).
    // The giveaway is the RAINBOW: prismatic borders scatter genuinely colorful pixels (measured
    // ≥0.15 here across vivid and pale frames) while silver stays near-grey (<0.06).
    if color_frac >= 0.10 {
        return "prismatic";
    }
    "silver"
}

/// Rarity of a card from the average color of its (bright) left/right border columns.
fn card_rarity(f: &Frame, cx: f64, half_w: f64) -> &'static str {
    let (w, h) = (f.w, f.h);
    let cxp = cx * w as f64;
    let hw = half_w * w as f64;
    let left = jround(cxp - hw);
    let right = jround(cxp + hw);
    let cols = [left + 1, left + 2, left + 3, right - 3, right - 2, right - 1];
    let y0 = jround(RAR_Y0 * h as f64);
    let y1 = jround(RAR_Y1 * h as f64);
    let mut n = 0usize;
    let mut colorful = 0usize; // bright pixels with saturation > 0.20 (the rainbow signal)
    let mut sum = (0.0, 0.0, 0.0);
    for &x in &cols {
        if x < 0 || x >= w {
            continue;
        }
        let mut y = y0;
        while y < y1 {
            if y >= 0 && y < h {
                let p = f.pixel(x, y);
                if lum(p) > 90.0 {
                    sum.0 += p.0;
                    sum.1 += p.1;
                    sum.2 += p.2;
                    if sat(p) > 0.20 {
                        colorful += 1;
                    }
                    n += 1;
                }
            }
            y += 3;
        }
    }
    if n == 0 {
        return "silver";
    }
    let avg = ((sum.0 / n as f64).round(), (sum.1 / n as f64).round(), (sum.2 / n as f64).round());
    classify_rarity_rgb(avg, colorful as f64 / n as f64)
}

/// Find the augment cards on screen by detecting their bright frame borders. None if the column
/// profile doesn't look like a clean 2- or 3-card selection screen. Adaptive to card size /
/// position, so it handles different UI scales and resolutions.
pub fn detect_screen(f: &Frame) -> Option<Detection> {
    let w = f.w;
    if w < 100 || f.h < 100 {
        return None;
    }
    let sm = column_profile(f);
    let borders = border_centers(&sm, w);
    if borders.len() < 4 {
        return None;
    }
    let n_cards = borders.len() / 2;
    if n_cards != 2 && n_cards != 3 {
        return None;
    }

    // Pair consecutive borders (left,right) into cards.
    let mut cards: Vec<Card> = Vec::with_capacity(n_cards);
    let mut widths: Vec<f64> = Vec::with_capacity(n_cards);
    for i in 0..n_cards {
        let l = borders[2 * i] as f64;
        let r = borders[2 * i + 1] as f64;
        let cw = r - l;
        if cw <= 0.0 {
            return None;
        }
        widths.push(cw);
        cards.push(Card {
            slot: i,
            rarity: String::new(),
            cx: (l + r) / 2.0 / w as f64,
            half_w: (cw / 2.0) / w as f64,
        });
    }

    // Validate: real augment cards are equal-width, evenly spaced, and a plausible size.
    let minw = widths.iter().cloned().fold(f64::INFINITY, f64::min);
    let maxw = widths.iter().cloned().fold(0.0, f64::max);
    if maxw <= 0.0 || minw / maxw < 0.7 {
        return None;
    }
    if cards.iter().any(|c| c.half_w < 0.04 || c.half_w > 0.18) {
        return None;
    }
    if n_cards == 3 {
        let g1 = cards[1].cx - cards[0].cx;
        let g2 = cards[2].cx - cards[1].cx;
        if g1 <= 0.0 || g2 <= 0.0 || (g1 - g2).abs() / g1.max(g2) > 0.2 {
            return None;
        }
    }

    for c in cards.iter_mut() {
        c.rarity = card_rarity(f, c.cx, c.half_w).to_string();
    }
    Some(Detection {
        id: if n_cards == 3 { "3card" } else { "2card" },
        cards,
    })
}

// ---------------------------------------------------------------------------
// Matcher  (port of match.cjs)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct DictEntry {
    pub name: String,
    #[serde(skip)]
    pub norm: String,
    pub rarity: String,
    pub kind: String, // "augment" | "item"
    pub id: i64,
    pub slug: Option<String>,
    pub tier: Option<String>,
    pub desc: Option<String>,
}

pub struct Dict {
    entries: Vec<DictEntry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MatchHit {
    pub name: String,
    pub kind: String,
    pub rarity: String,
    pub id: i64,
    pub slug: Option<String>,
    pub tier: Option<String>,
    pub desc: Option<String>,
    pub how: String,
}

fn norm(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() || ch == ' ' {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    // collapse whitespace + trim
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Levenshtein distance over byte slices (names are ASCII after `norm`).
fn lev(a: &[u8], b: &[u8]) -> usize {
    let (m, n) = (a.len(), b.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut cur = vec![0usize; n + 1];
    for i in 1..=m {
        cur[0] = i;
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev.copy_from_slice(&cur);
    }
    prev[n]
}

impl Dict {
    /// Build the dictionary from the raw augments.json + prismatic.json contents.
    pub fn from_json(aug_json: &str, pris_json: &str) -> Result<Dict, String> {
        let aug: Value = serde_json::from_str(aug_json).map_err(|e| e.to_string())?;
        let pris: Value = serde_json::from_str(pris_json).map_err(|e| e.to_string())?;
        let mut entries = Vec::new();

        if let Some(arr) = aug.as_array() {
            for a in arr {
                let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if name.is_empty() {
                    continue;
                }
                entries.push(DictEntry {
                    norm: norm(&name),
                    name,
                    rarity: a.get("rarity").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    kind: "augment".into(),
                    id: a.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                    slug: a.get("slug").and_then(|v| v.as_str()).map(String::from),
                    tier: a.get("tier").and_then(|v| v.as_str()).map(String::from),
                    desc: a.get("desc").and_then(|v| v.as_str()).map(String::from),
                });
            }
        }
        // Prismatic ITEMS (the item picker reuses the prismatic frame).
        if let Some(items) = pris
            .pointer("/prismaticItems/Prismatic Items")
            .and_then(|v| v.as_array())
        {
            for it in items {
                let name = it.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if name.is_empty() {
                    continue;
                }
                entries.push(DictEntry {
                    norm: norm(&name),
                    name,
                    rarity: "prismatic".into(),
                    kind: "item".into(),
                    id: it.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                    slug: None,
                    tier: None,
                    desc: None,
                });
            }
        }
        Ok(Dict { entries })
    }

    /// Match OCR text against the dictionary. `border` constrains the pool:
    /// None = search everything; "prismatic" = augments OR items; "gold"/"silver" = augments only.
    pub fn best_match(&self, ocr_text: &str, border: Option<&str>) -> Option<MatchHit> {
        let o = norm(ocr_text);
        if o.is_empty() {
            return None;
        }
        let in_pool = |e: &DictEntry| -> bool {
            match border {
                None => true,
                Some("prismatic") => true, // prismatic card: augment OR item
                Some(b) => e.kind == "augment" && e.rarity == b, // gold/silver: augments only
            }
        };

        // 1) longest verbatim substring match
        let mut best: Option<&DictEntry> = None;
        for e in self.entries.iter().filter(|e| in_pool(e)) {
            if !e.norm.is_empty()
                && o.contains(&e.norm)
                && best.is_none_or(|b| e.norm.len() > b.norm.len())
            {
                best = Some(e);
            }
        }
        if let Some(e) = best {
            return Some(hit(e, "substr".into()));
        }

        // 2) bounded fuzzy: slide each candidate name as a window over the OCR text
        let ob = o.as_bytes();
        let mut bf: Option<(&DictEntry, f64)> = None;
        for e in self.entries.iter().filter(|e| in_pool(e)) {
            let nb = e.norm.as_bytes();
            let l = nb.len();
            if l == 0 {
                continue;
            }
            let mut bd = usize::MAX;
            if ob.len() >= l {
                for i in 0..=(ob.len() - l) {
                    let d = lev(&ob[i..i + l], nb);
                    if d < bd {
                        bd = d;
                    }
                    if bd == 0 {
                        break;
                    }
                }
            }
            // also try whole-string when the name is longer than the text
            if ob.len() < l {
                bd = bd.min(lev(ob, nb));
            }
            let score = 1.0 - bd as f64 / l as f64;
            if bf.is_none_or(|(_, s)| score > s) {
                bf = Some((e, score));
            }
        }
        if let Some((e, score)) = bf {
            if score >= 0.62 {
                return Some(hit(e, format!("fuzzy {:.2}", score)));
            }
        }
        None
    }
}

fn hit(e: &DictEntry, how: String) -> MatchHit {
    MatchHit {
        name: e.name.clone(),
        kind: e.kind.clone(),
        rarity: e.rarity.clone(),
        id: e.id,
        slug: e.slug.clone(),
        tier: e.tier.clone(),
        desc: e.desc.clone(),
        how,
    }
}
