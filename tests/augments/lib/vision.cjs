// Pixel analysis over a raw rgb24 frame buffer: detect whether a card is
// present at a slot and classify its rarity border (silver / gold / prismatic).
//
// Rarity signatures measured from real frames (average of bright frame-bar px):
//   gold      -> warm tan, R>G>B, R-B ~ +47, saturated
//   prismatic -> rainbow averaging to pale lavender, B highest, R-B negative
//   silver    -> near-grey, very low saturation
const geo = require("./geometry.cjs");

function px(buf, W, x, y) {
  const i = (y * W + x) * 3;
  return [buf[i], buf[i + 1], buf[i + 2]];
}
const lum = (p) => 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
const satOf = (p) => {
  const mx = Math.max(p[0], p[1], p[2]);
  const mn = Math.min(p[0], p[1], p[2]);
  return mx === 0 ? 0 : (mx - mn) / mx;
};

// Sample the bright frame pixels of one card slot. Returns null if no frame
// (slot empty / not a card screen), else {avg:[r,g,b], sat, n, fill}.
function sampleFrame(buf, W, H, layout, slot) {
  const { cols, y0, y1 } = geo.frameSample(layout, slot, W, H);
  let n = 0, total = 0;
  const sum = [0, 0, 0];
  const sats = [];
  for (const x of cols) {
    for (let y = y0; y < y1; y += 3) {
      total++;
      const p = px(buf, W, x, y);
      if (lum(p) > 90) {
        sum[0] += p[0]; sum[1] += p[1]; sum[2] += p[2];
        sats.push(satOf(p));
        n++;
      }
    }
  }
  if (n < total * 0.25) return null; // frame must be a continuous bright bar
  const avg = sum.map((v) => Math.round(v / n));
  const satFrac = sats.filter((s) => s > 0.25).length / sats.length;
  return { avg, satFrac, n, fill: n / total };
}

function classifyRarity(frame) {
  if (!frame) return null;
  const [r, g, b] = frame.avg;
  const rb = r - b;
  if (frame.satFrac < 0.15) return "silver"; // desaturated grey frame
  if (rb > 20) return "gold"; // warm
  if (rb < -10) return "prismatic"; // cool / purple-tinted (rainbow avg)
  return "silver"; // low-chroma fallback
}

// Decide which layout is on screen and which slots hold cards.
// Returns { layout, cards:[{slot,rarity}], score } or null if no selection screen.
function detectScreen(buf, W, H) {
  const candidates = [geo.LAYOUT_3, geo.LAYOUT_2];
  let best = null;
  for (const layout of candidates) {
    const cards = [];
    for (let s = 0; s < layout.centersX.length; s++) {
      const f = sampleFrame(buf, W, H, layout, s);
      if (f) cards.push({ slot: s, rarity: classifyRarity(f), frame: f });
    }
    const score = cards.reduce((a, c) => a + c.frame.fill, 0);
    if (cards.length && (!best || score > best.score)) best = { layout, cards, score };
  }
  return best;
}

module.exports = { sampleFrame, classifyRarity, detectScreen, px, lum };
