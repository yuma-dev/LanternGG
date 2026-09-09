// In-page extractors, run inside the metasrc page via Playwright's page.evaluate().
// These are a faithful port of the Tauri harvester's HARVEST_INIT_SCRIPT extract() so the
// JSON shape is IDENTICAL to what the app already consumes. Keep the two in sync.
//
// Each function is fully self-contained (no module/closure refs) because it is serialized
// and executed in the browser context.

function pageReady() {
  if (!document.body) return false;
  var t = document.body.innerText || "";
  return document.querySelectorAll("img,image").length > 10 && /Runes|Items|Skill/i.test(t);
}

function extractBuild() {
  function assetPath(el) {
    return el.getAttribute("src") || el.getAttribute("data-src")
      || el.getAttribute("data-xlink-href") || el.getAttribute("xlink:href")
      || el.getAttribute("href") || "";
  }
  var TREES = { 8000: 1, 8100: 1, 8200: 1, 8300: 1, 8400: 1 };
  function isShard(i) { return i >= 5000 && i < 5100; }

  function extractRunePage(refs) {
    var ids = refs.map(function (r) { return r.id; });
    for (var end = ids.length; end >= 11; end--) {
      var blk = ids.slice(end - 11, end);
      var pre8 = blk.slice(0, 8).every(function (x) { return !isShard(x); });
      if (TREES[blk[0]] && TREES[blk[5]] && isShard(blk[8]) && isShard(blk[9]) && isShard(blk[10]) && pre8) {
        return {
          primaryStyleId: blk[0], subStyleId: blk[5],
          selectedPerkIds: [blk[1], blk[2], blk[3], blk[4], blk[6], blk[7], blk[8], blk[9], blk[10]],
        };
      }
    }
    return null;
  }

  function pct(s) { var m = (s || "").match(/(\d+\.?\d*)\s*%/); return m ? parseFloat(m[1]) : null; }
  function nearbyText(el) { var p = el, t = ""; for (var k = 0; k < 4 && p; k++) { p = p.parentElement; if (p) { t = p.textContent || ""; if (/%/.test(t)) break; } } return t; }

  var nodes = document.querySelectorAll("h1,h2,h3,h4,img,image");
  var section = null, runeRefs = [], itemsBySection = {}, spells = [], champsBySection = {}, augsBySection = {};
  for (var i = 0; i < nodes.length; i++) {
    var n = nodes[i], tag = n.tagName.toUpperCase();
    if (tag === "H1" || tag === "H2" || tag === "H3" || tag === "H4") { section = (n.textContent || "").replace(/\s+/g, " ").trim(); continue; }
    var a = assetPath(n);
    var mr = a.match(/static\/runes\/(?:keystones\/)?([a-z0-9-]+)-(\d+)\.png/);
    if (mr) { runeRefs.push({ id: parseInt(mr[2], 10), name: mr[1] }); continue; }
    var mi = a.match(/static\/items\/[a-z0-9-]+-(\d+)\.png/);
    if (mi) { (itemsBySection[section] = itemsBySection[section] || []).push(parseInt(mi[1], 10)); continue; }
    var ms = a.match(/static\/spells\/(Summoner\w+)\.png/);
    if (ms && section && /Summoner Spells/i.test(section)) { if (spells.indexOf(ms[1]) < 0) spells.push(ms[1]); continue; }
    var mc = a.match(/static\/champions\/([a-z0-9]+)\/\1_icon/);
    if (mc && section) { (champsBySection[section] = champsBySection[section] || []).push({ slug: mc[1], winRate: pct(nearbyText(n)) }); continue; }
    var mg = a.match(/static\/augments\/([a-z0-9]+)\//);
    if (mg && section && n.closest) {
      var cell = n.closest('[data-client-table-view-grid-key^="augment-"]');
      var strong = cell ? cell.querySelector("strong") : null;
      (augsBySection[section] = augsBySection[section] || []).push({
        id: cell ? parseInt(cell.getAttribute("data-client-table-view-grid-key").replace("augment-", ""), 10) : null,
        slug: mg[1], tier: strong ? (strong.textContent.match(/[SABCD]\+?/) || [null])[0] : null,
      });
      continue;
    }
  }
  function uniq(arr) { var o = [], s = {}; for (var i = 0; i < arr.length; i++) if (!s[arr[i]]) { s[arr[i]] = 1; o.push(arr[i]); } return o; }

  var RELEVANT = /Starting Items|Core Items|\bItems$|Boots|Elixir|Trinket|Slot \d|Build Order|Prismatic Item|Round \d/i;
  var EXCLUDE = /Runes|Patch|Summoner|Skill|Matchup|Synerg|\bBans?\b|Counter|Tier|Win/i;
  function cleanTitle(t) {
    if (/Starting Items/i.test(t)) return "Starting Items";
    if (/Item Build Order/i.test(t)) return "Item Build Order";
    if (/Prismatic Item/i.test(t)) return "Prismatic Items";
    var rnd = t.match(/Round\s+(\d)/i); if (rnd) return "Round " + rnd[1] + " Options";
    if (/Slot\s+\d/i.test(t)) return "Slot Options";
    if (/Boots/i.test(t)) return "Boots";
    if (/Elixir/i.test(t)) return "Elixirs";
    if (/Trinket/i.test(t)) return "Trinkets";
    if (/\bItems$/i.test(t)) return "Core Items";
    return t;
  }
  var blockOrder = [], blockItems = {};
  Object.keys(itemsBySection).forEach(function (title) {
    if (!title || title.length > 30 || !RELEVANT.test(title) || EXCLUDE.test(title)) return;
    var clean = cleanTitle(title);
    if (!blockItems[clean]) { blockItems[clean] = []; blockOrder.push(clean); }
    blockItems[clean] = blockItems[clean].concat(itemsBySection[title]);
  });
  var itemBlocks = blockOrder.map(function (t) { return { title: t, items: uniq(blockItems[t]) }; })
    .filter(function (b) { return b.items.length; });

  var styleParam = (location.search.match(/[?&]build=([a-z]+)/) || [])[1] || "recommended";
  var LOCALE_PATH = /\/[a-z]{2}\/lol\//i;
  var availableStyles = [];
  document.querySelectorAll('a[href*="build="],[data-url*="build="]').forEach(function (el) {
    var h = el.getAttribute("href") || el.getAttribute("data-url") || "";
    if (/^https?:\/\//.test(h) && h.indexOf("metasrc.com") < 0) return;
    if (LOCALE_PATH.test(h)) return;
    var m = h.match(/[?&]build=([a-z0-9]+)/); if (!m) return;
    var label = (el.textContent || "").replace(/\s+/g, " ").trim().slice(0, 20);
    if (!label || /^English$/i.test(label)) return;
    if (!availableStyles.some(function (s) { return s.param === m[1]; })) availableStyles.push({ param: m[1], label: label });
  });
  availableStyles.unshift({ param: "recommended", label: "Recommended" });

  function champSec(re) { for (var k in champsBySection) if (re.test(k)) return champsBySection[k]; return []; }

  var RAR = { "Silver Augments": "silver", "Gold Augments": "gold", "Prismatic Augments": "prismatic" };
  var augById = {};
  Object.keys(augsBySection).forEach(function (k) {
    var rar = null; for (var name in RAR) if (k.indexOf(name) >= 0) rar = RAR[name];
    if (!rar) return;
    augsBySection[k].forEach(function (x) { if (x.id != null && !augById[x.id]) { x.rarity = rar; augById[x.id] = x; } });
  });
  var championAugments = Object.keys(augById).map(function (k) { return augById[k]; });

  var txt = (document.body.innerText || "");
  var path = location.pathname;
  // Champion + lane come from the path. metasrc's current layout is
  // /lol[/<mode>]/champions/<slug>[/<lane>]/build; the legacy /lol[/<mode>]/build/<slug>[/<lane>]
  // form is still matched so an old cached page doesn't extract as champion "build".
  var locM =
    path.match(/\/lol\/(?:[a-z]+\/)?champions\/([a-z0-9]+)(?:\/([a-z]+))?\/build/) ||
    path.match(/\/lol\/(?:[a-z]+\/)?build\/([a-z0-9]+)(?:\/([a-z]+))?/);
  return {
    champion: locM ? locM[1] : path.replace(/\/(counters|synergies|runes|stats)$/, "").split("/").filter(Boolean).pop(),
    mode: /\/lol\/(arena|aram|urf|mayhem)\//.test(path) ? path.match(/\/lol\/(arena|aram|urf|mayhem)\//)[1] : "sr",
    lane: locM && locM[2] ? locM[2] : null,
    rank: (location.search.match(/[?&]ranks=([a-z0-9+]+)/) || [])[1] || "all",
    region: (location.search.match(/[?&]region=([a-z0-9]+)/) || [])[1] || "all",
    style: styleParam, availableStyles: availableStyles,
    patch: (txt.match(/Patch\s+([0-9.]+)/) || [])[1] || null,
    tier: (txt.match(/\b([SABCD][+-]?)\s*Tier/) || [])[1] || null,
    winRate: (txt.match(/([0-9.]+)%\s*win rate/i) || [])[1] || null,
    pickRate: (txt.match(/([0-9.]+)%\s*pick rate/i) || [])[1] || null,
    banRate: (txt.match(/([0-9.]+)%\s*ban rate/i) || [])[1] || null,
    roleRate: (txt.match(/([0-9.]+)%\s*role rate/i) || [])[1] || null,
    games: (txt.match(/([0-9,]+)\s*(?:matches|games)\s*(?:analyzed)?/i) || [])[1] || null,
    runes: extractRunePage(runeRefs),
    summonerSpells: spells.slice(0, 2),
    skillPriority: (txt.match(/Priority\s+([QWER](?:\s*>\s*[QWER])+)/) || [])[1] || null,
    itemBlocks: itemBlocks,
    championAugments: championAugments,
    recommendedBans: champSec(/Recommended Bans/).map(function (c) { return c.slug; }),
    teamSynergies: champSec(/Team Synerg/),
    matchups: {
      strongAgainst: champsBySection["Strong Against"] || [],
      evenAgainst: champsBySection["Even Against"] || [],
      weakAgainst: champsBySection["Weak Against"] || [],
    },
  };
}

// ---- Arena augment tier list (the /lol/arena/tier-list/augments page) ----

function augmentsReady() {
  return document.querySelectorAll('td[data-column="4"]').length > 50;
}

function extractAugments() {
  var RARITY = { "1": "silver", "2": "gold", "3": "prismatic" };
  var rar = {};
  document.querySelectorAll("[data-name][data-rarity]").forEach(function (e) {
    rar[e.getAttribute("data-name")] = RARITY[e.getAttribute("data-rarity")] || null;
  });
  var rows = [];
  document.querySelectorAll("tr").forEach(function (tr) {
    var sel = tr.querySelector('[data-tooltip-select^="#augment-"]');
    var img = tr.querySelector('img[src*="/augments/"]');
    var c4 = tr.querySelector('td[data-column="4"]');
    if (!sel || !img || !c4) return;
    var slug = ((img.getAttribute("src") || "").match(/\/augments\/([a-z0-9]+)\//) || [])[1] || null;
    var c3 = tr.querySelector('td[data-column="3"]');
    var c5 = tr.querySelector('td[data-column="5"]');
    var name = img.getAttribute("alt");
    rows.push({
      id: parseInt(sel.getAttribute("data-tooltip-select").replace("#augment-", ""), 10),
      name: name, slug: slug, rarity: rar[name] || null,
      tier: c3 ? (c3.textContent.match(/[SABCD]\+?/) || [null])[0] : null,
      pickRate: parseFloat(c4.getAttribute("data-value")),
      games: c5 ? parseInt(c5.getAttribute("data-value"), 10) : null,
      icon: slug ? "https://cdn.metasrc.com/static/augments/" + slug + "/" + slug + "_large.png" : null,
    });
  });
  return rows;
}

// Effect descriptions from the same-origin tooltip endpoint (run via page.evaluate).
async function extractAugmentDescriptions() {
  try {
    var r = await fetch("/lol/tooltip/augments/arena");
    var t = await r.text();
    var doc = new DOMParser().parseFromString(t, "text/html");
    var d = {};
    doc.querySelectorAll('[id^="augment-"]').forEach(function (e) {
      d[e.id.replace("augment-", "")] = (e.textContent || "").replace(/\s+/g, " ").trim().slice(0, 400);
    });
    return d;
  } catch (e) {
    return {};
  }
}

module.exports = { pageReady, extractBuild, augmentsReady, extractAugments, extractAugmentDescriptions };
