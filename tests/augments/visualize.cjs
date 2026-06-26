#!/usr/bin/env node
// Render a detection-overlay video: scans the clip at a realistic cadence
// (default 2 Hz), runs the real detect -> crop -> OCR -> match pipeline on
// frames where a selection screen is present, and burns boxes + matched labels
// into an output mp4. Boxes are color-coded by rarity/kind and held between
// scans (so you see realistic ~0.5s detection latency).
//
//   node visualize.cjs [inputVideo] [outputMp4]
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const geo = require("./lib/geometry.cjs");
const vision = require("./lib/vision.cjs");
const { ocrDir } = require("./lib/ocr.cjs");
const { loadDict, match } = require("./lib/match.cjs");

const ARGV = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const META = process.argv.includes("--meta"); // also draw a per-card meta panel
const VIDEO = ARGV[0] || "C:/Users/Fabia/Videos/Clips/League of Legends 11.20.34 14.06.2026.mp4";
const OUT = ARGV[1] || path.join(__dirname, META ? "detection_overlay_meta.mp4" : "detection_overlay.mp4");
const FPS = 2; // scan cadence (Hz)

const DIR = __dirname;
const VIZ = path.join(DIR, ".viz");
const FULL = path.join(VIZ, "full");
const OCRD = path.join(VIZ, "ocr");
const LAB = path.join(VIZ, "labels");

const dict = loadDict();
const sh = (cmd, args, opts) => execFileSync(cmd, args, { maxBuffer: 512 * 1024 * 1024, ...opts });

// rarity/kind -> box color (0xRRGGBB) + human banner
const COLOR = { gold: "0xE6B800", silver: "0xCBD2D9", prismatic: "0xB388FF", item: "0x2CE5C8" };
function boxColor(kind, rarity) {
  return kind === "item" ? COLOR.item : COLOR[rarity] || "0xFFFFFF";
}

// Meta lookup for the optional --meta panel (tier / pick-rate / games).
const DATA = path.join(DIR, "..", "..", "data");
const AUGMETA = new Map(
  JSON.parse(fs.readFileSync(path.join(DATA, "augments.json"), "utf8")).map((a) => [a.name.toLowerCase(), a])
);
const BESTITEMS = new Set(
  (JSON.parse(fs.readFileSync(path.join(DATA, "prismatic.json"), "utf8")).prismaticItems["Best Prismatic Items"] || [])
    .map((i) => i.name.toLowerCase())
);
const fmtGames = (n) => (n >= 1e6 ? (n / 1e6).toFixed(1) + "M" : n >= 1e3 ? Math.round(n / 1e3) + "k" : "" + n);
function metaText(iv) {
  if (iv.kind === "item") return BESTITEMS.has(iv.name.toLowerCase()) ? "Prismatic Item\nTop pick" : "Prismatic Item";
  const a = AUGMETA.get(iv.name.toLowerCase());
  if (!a) return "";
  return `TIER ${a.tier}\n${a.pickRate}% picked  ${fmtGames(a.games)} games`;
}

function probe() {
  const out = sh("ffprobe", ["-v", "error", "-select_streams", "v:0", "-show_entries",
    "stream=width,height,duration", "-of", "csv=p=0", VIDEO], { encoding: "utf8" }).trim();
  const [W, H, dur] = out.split(",");
  return { W: +W, H: +H, dur: parseFloat(dur) };
}

function main() {
  fs.rmSync(VIZ, { recursive: true, force: true });
  for (const d of [VIZ, FULL, OCRD, LAB]) fs.mkdirSync(d, { recursive: true });

  const { W, H, dur } = probe();
  const n = Math.floor(dur * FPS);
  console.log(`video ${W}x${H} ${dur.toFixed(1)}s -> scanning ${n} frames @ ${FPS}Hz`);

  const CACHE = path.join(DIR, ".viz-cache.json");
  const fresh = process.argv.includes("--fresh");
  let frames;
  if (!fresh && fs.existsSync(CACHE)) {
    frames = JSON.parse(fs.readFileSync(CACHE, "utf8"));
    console.log(`(reusing cached detections from ${path.basename(CACHE)}; pass --fresh to rescan)`);
  } else {
    frames = detectAndMatch(W, H, n);
    fs.writeFileSync(CACHE, JSON.stringify(frames));
  }
  renderOverlay(frames, W, H);
}

function detectAndMatch(W, H, n) {
  fs.rmSync(VIZ, { recursive: true, force: true });
  for (const d of [VIZ, FULL, OCRD, LAB]) fs.mkdirSync(d, { recursive: true });

  // Stage A: extract all sampled full-res frames in one pass (frame k -> f_%05d, 1-based).
  sh("ffmpeg", ["-v", "error", "-i", VIDEO, "-vf", `fps=${FPS}`, "-start_number", "0",
    path.join(FULL, "f_%05d.png")]);

  // Stage B: detect per frame from the full-res PNG (one raw dump each), crop name regions for present slots.
  const frames = []; // { k, t, layoutId, cards:[{slot,rarity,crop}] }
  for (let k = 0; k < n; k++) {
    const png = path.join(FULL, `f_${String(k).padStart(5, "0")}.png`);
    if (!fs.existsSync(png)) break;
    const buf = sh("ffmpeg", ["-v", "error", "-i", png, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
    if (buf.length !== W * H * 3) continue;
    const det = vision.detectScreen(buf, W, H);
    const t = k / FPS;
    if (!det) { frames.push({ k, t, layoutId: null, cards: [] }); continue; }
    const cards = [];
    for (const c of det.cards) {
      const rect = geo.nameRect(det.layout, c.slot, W, H);
      const cropName = `k${String(k).padStart(5, "0")}_s${c.slot}.png`;
      sh("ffmpeg", ["-v", "error", "-i", png, "-vf",
        `crop=${rect.w}:${rect.h}:${rect.x}:${rect.y}`, "-y", path.join(OCRD, cropName)]);
      cards.push({ slot: c.slot, rarity: c.rarity, crop: cropName });
    }
    frames.push({ k, t, layoutId: det.layout.id, cards });
  }

  // Stage C: one OCR pass over all crops.
  const texts = fs.readdirSync(OCRD).length ? ocrDir(OCRD) : new Map();

  // Stage D: match each crop -> name; attach to frames.
  for (const fr of frames) {
    for (const c of fr.cards) {
      const m = match(texts.get(c.crop) || "", c.rarity, dict);
      c.name = m.name;
      c.kind = m.kind;
    }
  }
  const present = frames.filter((f) => f.cards.some((c) => c.name));
  console.log(`detections: ${present.length} frames with a matched card`);
  return frames;
}

function renderOverlay(frames, W, H) {
  for (const d of [VIZ, LAB]) fs.mkdirSync(d, { recursive: true });

  // Stage E: coalesce per slot into time intervals, bridging brief detection
  // dropouts (a hover tooltip can occlude the names for ~1 frame). A real
  // overlay holds the last result across such gaps, so we do too.
  const dt = 1 / FPS;
  const GRACE = 0.6; // seconds to hold a box across a dropout
  const intervals = []; // {layoutId,slot,name,kind,rarity,t0,t1}
  const openBySlot = new Map(); // "layout|slot" -> interval (+lastT)
  for (const fr of frames) {
    const seen = new Set();
    for (const c of fr.cards) {
      if (!c.name) continue;
      const sk = `${fr.layoutId}|${c.slot}`;
      seen.add(sk);
      const cur = openBySlot.get(sk);
      if (cur && cur.name === c.name && cur.kind === c.kind && cur.rarity === c.rarity) {
        cur.t1 = fr.t + dt;
        cur.lastT = fr.t;
      } else {
        if (cur) intervals.push(cur); // content changed on this slot -> close old
        openBySlot.set(sk, { layoutId: fr.layoutId, slot: c.slot, name: c.name, kind: c.kind, rarity: c.rarity, t0: fr.t, t1: fr.t + dt, lastT: fr.t });
      }
    }
    // slots not seen this frame: hold across a short gap, else close
    for (const [sk, iv] of [...openBySlot]) {
      if (seen.has(sk)) continue;
      if (fr.t - iv.lastT <= GRACE) iv.t1 = fr.t + dt; // hold (bridge dropout)
      else { intervals.push(iv); openBySlot.delete(sk); }
    }
  }
  for (const iv of openBySlot.values()) intervals.push(iv);
  console.log(`intervals: ${intervals.length}`);

  // Stage F: build filtergraph (drawbox + drawtext per interval).
  fs.copyFileSync("C:/Windows/Fonts/arialbd.ttf", path.join(VIZ, "font.ttf"));
  const layoutById = { "3card": geo.LAYOUT_3, "2card": geo.LAYOUT_2 };
  // Card frame box, measured tight to the bright frame (y ~0.17H..0.66H).
  const TOP = Math.round(0.165 * H), BH = Math.round(0.495 * H);
  const filters = [];
  intervals.forEach((iv, i) => {
    const lay = layoutById[iv.layoutId] || geo.LAYOUT_3;
    const bx = geo.cardBox(lay, iv.slot, W, H);
    const x = bx.left, w = bx.right - bx.left;
    const col = boxColor(iv.kind, iv.rarity);
    const en = `between(t,${iv.t0.toFixed(2)},${iv.t1.toFixed(2)})`;
    filters.push(`drawbox=x=${x}:y=${TOP}:w=${w}:h=${BH}:color=${col}:t=4:enable='${en}'`);
    const labFile = `labels/l${i}.txt`;
    const tag = iv.kind === "item" ? "ITEM" : iv.rarity.toUpperCase();
    fs.writeFileSync(path.join(VIZ, labFile), `${iv.name}  ·  ${tag}`);
    const ly = TOP - Math.round(0.035 * H);
    filters.push(
      `drawtext=fontfile=font.ttf:textfile=${labFile}:x=${x}:y=${ly}:fontsize=${Math.round(0.024 * H)}:` +
      `fontcolor=white:box=1:boxcolor=${col}@0.85:boxborderw=7:enable='${en}'`
    );

    // Optional translucent meta panel below the card (preview of the real overlay).
    if (META) {
      const mt = metaText(iv);
      if (mt) {
        const py = TOP + BH + Math.round(0.012 * H);
        const ph = Math.round(0.085 * H);
        const mFile = `labels/m${i}.txt`;
        fs.writeFileSync(path.join(VIZ, mFile), mt);
        filters.push(`drawbox=x=${x}:y=${py}:w=${w}:h=${ph}:color=0x0B0E12@0.92:t=fill:enable='${en}'`);
        filters.push(`drawbox=x=${x}:y=${py}:w=5:h=${ph}:color=${col}:t=fill:enable='${en}'`); // accent
        filters.push(
          `drawtext=fontfile=font.ttf:textfile=${mFile}:expansion=none:x=${x + 16}:y=${py + Math.round(0.014 * H)}:` +
          `fontsize=${Math.round(0.0205 * H)}:fontcolor=white:line_spacing=8:enable='${en}'`
        );
      }
    }
  });

  const script = filters.join(",\n");
  const scriptPath = path.join(VIZ, "fc.txt");
  fs.writeFileSync(scriptPath, script);

  // Stage G: render.
  console.log("rendering…");
  sh("ffmpeg", ["-v", "error", "-stats", "-i", VIDEO, "-filter_complex_script", scriptPath,
    "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-an", "-y", OUT],
    { cwd: VIZ, stdio: "inherit" });
  console.log(`\n✓ ${OUT}`);
}

main();
