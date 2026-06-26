// Augment / prismatic-item name matcher.
//
// Strategy (validated against real compressed gameplay OCR):
//   The augment NAME region OCRs cleanly even when the colored prefix
//   ("Wealthy:", "Leveled Up:") or the category tag ("General", "Damage")
//   is garbled. So we match by finding the dictionary entry whose normalized
//   name appears as a substring of the normalized OCR text, preferring the
//   LONGEST such name (resolves "Stats on Stats!" vs "Stats on Stats on Stats!").
//   A bounded fuzzy pass is the fallback for OCR character errors.
//
// A prismatic-bordered card can be EITHER a prismatic augment OR a prismatic
// item, so prismatic cards search both pools; gold/silver cards are augments only.

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "..", "..", "..");

function loadDict() {
  const aug = JSON.parse(fs.readFileSync(path.join(ROOT, "data", "augments.json"), "utf8"));
  const pris = JSON.parse(fs.readFileSync(path.join(ROOT, "data", "prismatic.json"), "utf8"));
  const items = pris.prismaticItems["Prismatic Items"] || [];
  const entries = [
    ...aug.map((a) => ({ name: a.name, rarity: a.rarity, kind: "augment", id: a.id })),
    ...items.map((i) => ({ name: i.name, rarity: "prismatic", kind: "item", id: i.id })),
  ];
  // De-dup items that share a name across the two prismatic arrays is already handled
  // (we only read "Prismatic Items"). Attach normalized form once.
  for (const e of entries) e.norm = norm(e.name);
  return entries;
}

function norm(s) {
  return String(s)
    .toLowerCase()
    .replace(/[^a-z0-9 ]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function lev(a, b) {
  const m = a.length, n = b.length;
  if (!m) return n;
  if (!n) return m;
  const prev = new Array(n + 1);
  const cur = new Array(n + 1);
  for (let j = 0; j <= n; j++) prev[j] = j;
  for (let i = 1; i <= m; i++) {
    cur[0] = i;
    for (let j = 1; j <= n; j++) {
      cur[j] = Math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
    }
    for (let j = 0; j <= n; j++) prev[j] = cur[j];
  }
  return prev[n];
}

// border: "silver" | "gold" | "prismatic" | null (null = search everything)
function match(ocrText, border, dict) {
  const o = norm(ocrText);
  if (!o) return { name: null, kind: null, how: "empty" };
  const pool = dict.filter((e) => {
    if (!border) return true;
    if (border === "prismatic") return true; // prismatic card: augment OR item
    return e.kind === "augment" && e.rarity === border; // gold/silver: augments only
  });

  // 1) longest verbatim substring match
  let best = null;
  for (const e of pool) {
    if (e.norm && o.includes(e.norm)) {
      if (!best || e.norm.length > best.norm.length) best = e;
    }
  }
  if (best) return { name: best.name, kind: best.kind, rarity: best.rarity, id: best.id, how: "substr" };

  // 2) bounded fuzzy: slide each candidate name as a window over the OCR text
  let bf = null;
  for (const e of pool) {
    const L = e.norm.length;
    if (!L) continue;
    let bd = Infinity;
    const lo = Math.max(0, o.length - L);
    for (let i = 0; i <= Math.max(0, o.length - L); i++) {
      const d = lev(o.slice(i, i + L), e.norm);
      if (d < bd) bd = d;
      if (bd === 0) break;
    }
    // also try matching against the whole string when name is longer than text
    if (o.length < L) bd = Math.min(bd, lev(o, e.norm));
    const score = 1 - bd / L;
    if (!bf || score > bf.score) bf = { name: e.name, kind: e.kind, rarity: e.rarity, id: e.id, score };
  }
  if (bf && bf.score >= 0.62) return { ...bf, how: `fuzzy ${bf.score.toFixed(2)}` };
  return { name: null, kind: null, how: "none" };
}

module.exports = { loadDict, match, norm };
