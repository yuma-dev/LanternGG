//! Arena augment / prismatic-item detection from screen pixels.
//!
//! Direct port of the validated test harness `tests/augments/lib/{geometry,vision,match}.cjs`
//! (see `tests/augments/README.md`). Operates on an in-memory pixel buffer so it works on both
//! a decoded PNG (the parity test, RGBA) and a live screen capture (BGRA). No upscaling or
//! thresholding is needed — Windows' OCR reads the names directly (see `augment_ocr.rs`).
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
// Geometry  (port of geometry.cjs — all coordinates are fractions of W/H)
// ---------------------------------------------------------------------------

pub struct Layout {
    pub id: &'static str,
    pub centers_x: &'static [f64],
    pub half_w: f64,
}

/// 3-card augment / prismatic-item selection. Centers as fraction of width.
pub const LAYOUT_3: Layout = Layout {
    id: "3card",
    centers_x: &[605.0 / 1920.0, 958.0 / 1920.0, 1313.0 / 1920.0], // 0.315, 0.499, 0.684
    half_w: 150.0 / 1920.0,
};

/// 2-card "level up / replace augment" screen — wider, more spread.
pub const LAYOUT_2: Layout = Layout {
    id: "2card",
    centers_x: &[723.0 / 1920.0, 1196.0 / 1920.0], // 0.377, 0.623
    half_w: 142.0 / 1920.0,
};

const NAME_TOP: f64 = 378.0 / 1080.0; // 0.350
const NAME_H: f64 = 95.0 / 1080.0; // 0.088
const FRAME_Y0: f64 = 140.0 / 1080.0;
const FRAME_Y1: f64 = 700.0 / 1080.0;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

struct CardBox {
    left: i32,
    right: i32,
}

fn card_box(layout: &Layout, slot: usize, w: i32) -> CardBox {
    let cx = layout.centers_x[slot] * w as f64;
    let hw = layout.half_w * w as f64;
    CardBox {
        left: jround(cx - hw),
        right: jround(cx + hw),
    }
}

/// Name crop rectangle for OCR: centered on the card, full card width + small margin.
pub fn name_rect(layout: &Layout, slot: usize, w: i32, h: i32) -> Rect {
    let cx = layout.centers_x[slot] * w as f64;
    let hw = layout.half_w * w as f64 + 10.0; // margin so edge glyphs aren't clipped
    Rect {
        x: jround(cx - hw),
        w: jround(hw * 2.0),
        y: jround(NAME_TOP * h as f64),
        h: jround(NAME_H * h as f64),
    }
}

/// Full card bounding box (for anchoring an overlay chip over the whole card, not just the
/// name band). x spans the framed card; y spans the frame-sample band.
pub fn card_rect(layout: &Layout, slot: usize, w: i32, h: i32) -> Rect {
    let b = card_box(layout, slot, w);
    let y0 = jround(FRAME_Y0 * h as f64);
    let y1 = jround(FRAME_Y1 * h as f64);
    Rect {
        x: b.left,
        y: y0,
        w: b.right - b.left,
        h: y1 - y0,
    }
}

// Columns (x) of the vertical frame bars of a card, plus the y range to sample.
fn frame_sample_region(layout: &Layout, slot: usize, w: i32, h: i32) -> (Vec<i32>, i32, i32) {
    let b = card_box(layout, slot, w);
    let cols = vec![
        b.left + 1,
        b.left + 2,
        b.left + 3,
        b.right - 3,
        b.right - 2,
        b.right - 1,
    ];
    (cols, jround(FRAME_Y0 * h as f64), jround(FRAME_Y1 * h as f64))
}

// ---------------------------------------------------------------------------
// Vision  (port of vision.cjs — rarity from the bright frame bars)
// ---------------------------------------------------------------------------

struct FrameStats {
    avg: (f64, f64, f64),
    sat_frac: f64,
    fill: f64,
}

/// Sample the bright frame pixels of one card slot. None if no continuous bright bar.
fn sample_frame(f: &Frame, layout: &Layout, slot: usize) -> Option<FrameStats> {
    let (cols, y0, y1) = frame_sample_region(layout, slot, f.w, f.h);
    let mut n = 0usize;
    let mut total = 0usize;
    let mut sum = (0.0, 0.0, 0.0);
    let mut sats: Vec<f64> = Vec::new();
    for &x in &cols {
        if x < 0 || x >= f.w {
            continue;
        }
        let mut y = y0;
        while y < y1 {
            if y >= 0 && y < f.h {
                total += 1;
                let p = f.pixel(x, y);
                if lum(p) > 90.0 {
                    sum.0 += p.0;
                    sum.1 += p.1;
                    sum.2 += p.2;
                    sats.push(sat(p));
                    n += 1;
                }
            }
            y += 3;
        }
    }
    if total == 0 || n < (total as f64 * 0.25) as usize {
        return None; // frame must be a continuous bright bar
    }
    let avg = (
        (sum.0 / n as f64).round(),
        (sum.1 / n as f64).round(),
        (sum.2 / n as f64).round(),
    );
    let sat_frac = sats.iter().filter(|&&s| s > 0.25).count() as f64 / sats.len() as f64;
    Some(FrameStats {
        avg,
        sat_frac,
        fill: n as f64 / total as f64,
    })
}

fn classify_rarity(s: &FrameStats) -> &'static str {
    let (r, _g, b) = s.avg;
    let rb = r - b;
    if s.sat_frac < 0.15 {
        return "silver"; // desaturated grey frame
    }
    if rb > 20.0 {
        return "gold"; // warm
    }
    if rb < -10.0 {
        return "prismatic"; // cool / purple-tinted (rainbow avg)
    }
    "silver" // low-chroma fallback
}

#[derive(Clone, Debug, Serialize)]
pub struct Card {
    pub slot: usize,
    pub rarity: String,
}

pub struct Detection {
    pub layout: &'static Layout,
    pub cards: Vec<Card>,
}

/// Decide which layout is on screen and which slots hold cards. None if no selection screen.
pub fn detect_screen(f: &Frame) -> Option<Detection> {
    let candidates: [&'static Layout; 2] = [&LAYOUT_3, &LAYOUT_2];
    let mut best: Option<(&'static Layout, Vec<Card>, f64)> = None;
    for layout in candidates {
        let mut cards = Vec::new();
        let mut score = 0.0;
        for s in 0..layout.centers_x.len() {
            if let Some(stats) = sample_frame(f, layout, s) {
                score += stats.fill;
                cards.push(Card {
                    slot: s,
                    rarity: classify_rarity(&stats).to_string(),
                });
            }
        }
        if !cards.is_empty() && best.as_ref().map_or(true, |b| score > b.2) {
            best = Some((layout, cards, score));
        }
    }
    best.map(|(layout, cards, _)| Detection { layout, cards })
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
            if !e.norm.is_empty() && o.contains(&e.norm) {
                if best.map_or(true, |b| e.norm.len() > b.norm.len()) {
                    best = Some(e);
                }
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
            if bf.map_or(true, |(_, s)| score > s) {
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
