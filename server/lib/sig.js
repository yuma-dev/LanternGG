// Content fingerprint of a build, ignoring which style asked for it. Two styles with the same
// signature are the same build, so offering both in the app is a lie.
//
// Why this exists: metasrc's edge cache keys build pages on the PATH ONLY - `?build=ap` and
// `?build=crit` are served the same cached recommended page (their own style links are broken
// the same way). Without this check every style scrapes "successfully" and the app shows a dozen
// chips that all render the identical build. If metasrc starts honouring the param again the
// check costs nothing and the real styles come back on their own.
const fs = require("fs");

function buildSig(b) {
  if (!b) return null;
  return JSON.stringify([
    b.itemBlocks, b.runes, b.summonerSpells, b.skillPriority, b.skillOrder,
    b.championAugments, b.winRate, b.games, b.tier,
  ]);
}

function readJsonSafe(file) {
  try { return JSON.parse(fs.readFileSync(file, "utf8")); } catch (e) { return null; }
}

module.exports = { buildSig, readJsonSafe };
