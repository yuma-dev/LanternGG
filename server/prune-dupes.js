#!/usr/bin/env node
// One-off repair: delete style builds that are byte-for-byte the same build as `recommended`,
// then rewrite manifest.json so the app only offers styles that still exist on disk.
//
// Needed because metasrc's edge cache started serving every `?build=<style>` URL the cached
// recommended page, so a full scan wrote ~12 identical copies per champion+mode and the app's
// style chips all showed the same build. scrape.js now rejects duplicates as it goes; this
// cleans up data written before that, without re-scraping ~6000 pages.
//
//   node prune-dupes.js                 # repair ./data
//   OUT=/srv/lantern/data node prune-dupes.js
//   DRY=1 node prune-dupes.js           # report only, delete nothing
const fs = require("fs");
const path = require("path");
const { buildSig, readJsonSafe } = require("./lib/sig");

const OUT = process.env.OUT || path.join(__dirname, "data");
const DRY = !!process.env.DRY;
const BUILDS = path.join(OUT, "builds");

const ls = (dir) => (fs.existsSync(dir) ? fs.readdirSync(dir) : []);

let removed = 0, kept = 0, orphans = 0;
// slug -> mode -> Set of style params that survived
const alive = {};

for (const mode of ls(BUILDS)) {
  for (const slug of ls(path.join(BUILDS, mode))) {
    const dir = path.join(BUILDS, mode, slug);
    const rec = readJsonSafe(path.join(dir, "recommended.json"));
    if (!rec) continue; // no baseline to compare against; leave the folder alone
    const recSig = buildSig(rec);
    const live = new Set(["recommended"]);
    for (const f of ls(dir)) {
      if (!f.endsWith(".json") || f === "recommended.json") continue;
      const param = f.slice(0, -5);
      if (buildSig(readJsonSafe(path.join(dir, f))) === recSig) {
        if (!DRY) fs.unlinkSync(path.join(dir, f));
        removed++;
      } else {
        live.add(param);
        kept++;
      }
    }
    (alive[slug] ||= {})[mode] = live;
  }
}

// Rewrite the manifest's style lists from what survived, keeping each style's existing label.
const manFile = path.join(OUT, "manifest.json");
const man = readJsonSafe(manFile);
if (man && man.champions) {
  for (const [slug, champ] of Object.entries(man.champions)) {
    for (const [mode, entry] of Object.entries(champ.modes || {})) {
      const live = alive[slug]?.[mode];
      if (!live) continue;
      const before = (entry.styles || []).length;
      entry.styles = (entry.styles || []).filter((s) => live.has(s.param));
      if (!entry.styles.some((s) => s.param === "recommended")) {
        entry.styles.unshift({ param: "recommended", label: "Recommended" });
      }
      orphans += before - entry.styles.length;
    }
  }
  if (!DRY) fs.writeFileSync(manFile, JSON.stringify(man));
}

console.log(
  `${DRY ? "[dry run] " : ""}${removed} duplicate style builds ${DRY ? "would be " : ""}deleted, ` +
    `${kept} real style builds kept, ${orphans} manifest entries ${DRY ? "would be " : ""}dropped.`
);
