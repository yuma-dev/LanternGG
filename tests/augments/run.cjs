#!/usr/bin/env node
// Augment / prismatic-item detection test harness.
//
// For each fixture (full-frame PNG + ground-truth JSON) it runs the real
// pipeline: detect screen + per-card rarity (vision) -> crop name regions ->
// WinRT OCR -> fuzzy-match against the augment+item dictionary, then scores
// the result against ground truth and writes annotated debug crops.
//
//   node run.cjs            # run all fixtures
//   node run.cjs items      # only fixtures whose name contains "items"
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const geo = require("./lib/geometry.cjs");
const vision = require("./lib/vision.cjs");
const { ocrDir } = require("./lib/ocr.cjs");
const { loadDict, match } = require("./lib/match.cjs");

const DIR = __dirname;
const FIX = path.join(DIR, "fixtures");
const WORK = path.join(DIR, ".work"); // name crops kept here for eyeballing

const filter = process.argv[2] || "";
const dict = loadDict();

function sh(cmd, args) {
  return execFileSync(cmd, args, { encoding: "buffer", maxBuffer: 256 * 1024 * 1024 });
}
function probeSize(png) {
  const out = execFileSync(
    "ffprobe",
    ["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", png],
    { encoding: "utf8" }
  ).trim();
  const [w, h] = out.split(",").map(Number);
  return { W: w, H: h };
}
function rawRgb(png, W, H) {
  const buf = sh("ffmpeg", ["-v", "error", "-i", png, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
  if (buf.length !== W * H * 3) throw new Error(`raw size mismatch ${buf.length} != ${W * H * 3}`);
  return buf;
}
function crop(png, rect, outPng) {
  sh("ffmpeg", ["-v", "error", "-i", png, "-vf", `crop=${rect.w}:${rect.h}:${rect.x}:${rect.y}`, "-y", outPng]);
}

const C = { g: "\x1b[32m", r: "\x1b[31m", y: "\x1b[33m", d: "\x1b[2m", x: "\x1b[0m" };
const ok = (b) => (b ? `${C.g}PASS${C.x}` : `${C.r}FAIL${C.x}`);

function run() {
  fs.rmSync(WORK, { recursive: true, force: true });
  fs.mkdirSync(WORK, { recursive: true });
  const report = [];

  const fixtures = fs
    .readdirSync(FIX)
    .filter((f) => f.endsWith(".png") && f.includes(filter))
    .sort();

  // Stage 1: per fixture, detect screen + crop name regions.
  const jobs = [];
  for (const png of fixtures) {
    const base = png.replace(/\.png$/, "");
    const gt = JSON.parse(fs.readFileSync(path.join(FIX, base + ".json"), "utf8"));
    const full = path.join(FIX, png);
    const { W, H } = probeSize(full);
    const buf = rawRgb(full, W, H);
    const det = vision.detectScreen(buf, W, H);
    const layout = det ? det.layout : geo.LAYOUT_3;
    const slots = det ? det.cards.map((c) => c.slot) : [];
    const rarityBySlot = {};
    if (det) for (const c of det.cards) rarityBySlot[c.slot] = c.rarity;

    const cards = [];
    for (const slot of slots) {
      const rect = geo.nameRect(layout, slot, W, H);
      const outName = `${base}__s${slot}.png`;
      crop(full, rect, path.join(WORK, outName));
      cards.push({ slot, rarity: rarityBySlot[slot], crop: outName });
    }
    jobs.push({ base, gt, layoutId: layout.id, det, cards });
  }

  // Stage 2: one OCR pass over all crops.
  const texts = ocrDir(WORK);

  // Stage 3: match + score.
  let totName = 0, hitName = 0, totRar = 0, hitRar = 0, layoutOk = 0;
  console.log(`\n${C.d}fixture                 layout   slot  rarity      OCR-name -> match${C.x}\n`);
  for (const j of jobs) {
    const expCards = j.gt.cards;
    const lOk = j.layoutId === (j.gt.layout || "3card");
    layoutOk += lOk ? 1 : 0;
    const rec = { fixture: j.base, layout: j.layoutId, layoutOk: lOk, cards: [] };
    console.log(`${C.y}${j.base}${C.x}  [${j.layoutId}] ${lOk ? "" : C.r + "(exp " + j.gt.layout + ")" + C.x}`);

    for (let s = 0; s < expCards.length; s++) {
      const exp = expCards[s];
      const got = j.cards.find((c) => c.slot === s);
      const text = got ? texts.get(got.crop) || "" : "";
      const gotRarity = got ? got.rarity : null;
      const m = got ? match(text, gotRarity, dict) : { name: null, kind: null, how: "no-card" };

      // rarity scoring (skip action/null cards)
      if (exp.kind !== "action") {
        totRar++;
        if (gotRarity === exp.rarity) hitRar++;
      }
      // name scoring: action cards expect null (no match)
      totName++;
      const nameRight = (exp.name || null) === (m.name || null);
      if (nameRight) hitName++;

      const rarStr = `${gotRarity || "-"}${gotRarity === exp.rarity || exp.kind === "action" ? "" : "≠" + exp.rarity}`;
      console.log(
        `   ${ok(nameRight)}  slot${s}  ${String(rarStr).padEnd(16)} ${C.d}${JSON.stringify(text).slice(0, 46).padEnd(46)}${C.x} -> ${m.name ? (m.kind === "item" ? "🛡 " : "✦ ") : ""}${m.name || "(none)"}  ${C.d}[exp ${exp.name === null ? "∅" : exp.name}]${C.x}`
      );
      rec.cards.push({ slot: s, expect: exp.name, got: m.name, kind: m.kind, rarity: gotRarity, expRarity: exp.rarity, ocr: text, nameOk: nameRight });
    }
    report.push(rec);
    console.log("");
  }

  console.log(`${C.d}────────────────────────────────────────${C.x}`);
  console.log(`layout:  ${ok(layoutOk === jobs.length)} ${layoutOk}/${jobs.length}`);
  console.log(`rarity:  ${hitRar === totRar ? C.g : C.r}${hitRar}/${totRar}${C.x}`);
  console.log(`names:   ${hitName === totName ? C.g : C.r}${hitName}/${totName}${C.x}`);

  const summary = { layout: `${layoutOk}/${jobs.length}`, rarity: `${hitRar}/${totRar}`, names: `${hitName}/${totName}` };
  fs.writeFileSync(path.join(DIR, "last-run.json"), JSON.stringify({ summary, fixtures: report }, null, 2));
  process.exit(hitName === totName && hitRar === totRar && layoutOk === jobs.length ? 0 : 1);
}

run();
