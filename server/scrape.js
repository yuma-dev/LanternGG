#!/usr/bin/env node
// Nightly pre-scraper. Drives a real (stealthed) Chromium through metasrc - passing Cloudflare
// like a normal browser, with a persistent profile - and runs our extract() over every
// champion × mode × style, writing static JSON the app fetches instantly.
//
//   node scrape.js                          # full run (all champs, all modes), resuming
//   CHAMPS=aurora,vladimir node scrape.js   # just these champs (testing)
//   LIMIT=5 node scrape.js                  # first N champs
//   MODES=sr,arena node scrape.js           # subset of modes
//   FORCE=1 node scrape.js                  # re-scrape even if a file already exists
//   HEADED=1 node scrape.js                 # show the browser (debug / VNC manual-solve)
//   MANUAL=1 node scrape.js                 # on a stuck Cloudflare, notify + WAIT for a human
//   OUT=/srv/lantern/data node scrape.js    # output dir (default ./data)
//
// Cloudflare-stuck handling (when MANUAL=1): the scraper keeps the browser open, writes
// data/status.json, and runs NOTIFY_CMD (env: LANTERN_STATE / LANTERN_MSG / LANTERN_VNC) so a
// Discord bot can ping you with the VNC_HINT command; you VNC in, solve the one challenge, and
// it resumes. Files are written incrementally and existing ones are skipped, so any run -
// partial, failed, or interrupted - leaves last-good data in place and the next run continues.
const fs = require("fs");
const path = require("path");
// Browser backend (BACKEND env):
//   rebrowser  - rebrowser-playwright: a Playwright fork that patches the CDP "Runtime.enable"
//                leak Cloudflare uses to fingerprint automation. Not detected as a bot, so it
//                isn't challenged in the first place. This is the unattended/server answer.
//   extra      - playwright-extra + stealth plugin (older approach; can backfire on Cloudflare).
//   playwright - vanilla (default).
let chromium;
// Attaching over CDP to a normal browser needs no anti-detect backend (it's already a real
// browser), and rebrowser's launch-time runtime patch actually breaks page.evaluate when
// attached - so CDP mode always uses plain Playwright.
const BACKEND = process.env.CDP ? "playwright" : (process.env.BACKEND || "playwright");
if (BACKEND === "rebrowser") {
  // Must be set before require - the patch reads it at load time.
  process.env.REBROWSER_PATCHES_RUNTIME_FIX_MODE ||= "addBinding";
  chromium = require("rebrowser-playwright").chromium;
} else if (BACKEND === "extra" || process.env.STEALTH) {
  chromium = require("playwright-extra").chromium;
  if (process.env.STEALTH) chromium.use(require("puppeteer-extra-plugin-stealth")());
} else {
  chromium = require("playwright").chromium;
}

const { championRoster, buildUrl, noRuneMode, latestVersion } = require("./lib/metasrc");
const { buildSig, readJsonSafe } = require("./lib/sig");
const { pageReady, extractBuild, augmentsReady, extractAugments, extractAugmentDescriptions } = require("./lib/extract");

const OUT = process.env.OUT || path.join(__dirname, "data");
const PROFILE = process.env.PROFILE || path.join(__dirname, ".profile");
const MODES = (process.env.MODES || "sr,aram,arena,urf,mayhem").split(",").map((s) => s.trim());
const HEADED = !!process.env.HEADED;
const MANUAL = !!process.env.MANUAL;
const FORCE = !!process.env.FORCE;
const PACE_MS = Number(process.env.PACE_MS || 3000); // base delay between page loads (+ jitter)
const NAV_TIMEOUT = 30000;
const VNC_HINT = process.env.VNC_HINT || "(set VNC_HINT to your connect command, e.g. ssh -L 5900:localhost:5900 user@home)";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const jitter = () => PACE_MS + Math.floor(Math.random() * 700);
function writeJson(file, obj) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify(obj));
}

// Emit a signal the homeserver's Discord bot can relay: a status file + an optional command.
function notify(state, message) {
  const status = { state, message, vnc: VNC_HINT, at: new Date().toISOString() };
  try { writeJson(path.join(OUT, "status.json"), status); } catch (e) {}
  console.log(`[notify:${state}] ${message}`);
  const cmd = process.env.NOTIFY_CMD;
  if (cmd) {
    try {
      require("child_process").execSync(cmd, {
        env: { ...process.env, LANTERN_STATE: state, LANTERN_MSG: message, LANTERN_VNC: VNC_HINT },
        stdio: "ignore", timeout: 15000,
      });
    } catch (e) { console.error("[notify] NOTIFY_CMD failed:", e.message); }
  }
}

// Is a Cloudflare interstitial currently up?
async function isChallenged(page) {
  const title = await page.title().catch(() => "");
  if (/just a moment|attention required|checking your browser/i.test(title)) return true;
  return await page
    .evaluate(() => !!document.querySelector("#challenge-form, #challenge-running, .cf-turnstile, #cf-challenge-running"))
    .catch(() => false);
}

// Poll until the challenge clears, up to `secs`. Returns true if clear.
async function waitClear(page, secs) {
  for (let i = 0; i < secs; i++) {
    if (!(await isChallenged(page))) return true;
    await sleep(1000);
  }
  return !(await isChallenged(page));
}

// Clear Cloudflare. Auto-passes quickly; if MANUAL and still stuck, notify + wait for a human.
async function clearCloudflare(page, where) {
  if (await waitClear(page, 12)) return true;
  if (!MANUAL) return false;
  notify("needs_solve", `Cloudflare is stuck${where ? " at " + where : ""}. VNC in and solve the challenge in the open browser, then it resumes.`);
  const ok = await waitClear(page, 900); // up to 15 min for the human
  notify(ok ? "running" : "stalled", ok ? "Challenge solved - resuming scrape." : "No manual solve within 15 min; leaving last-good data, will resume next run.");
  return ok;
}

// Load a build page and extract once it has rendered (runes lazy-load, so scroll + poll).
async function loadBuild(page, url, mode) {
  await page.goto(url, { waitUntil: "domcontentloaded", timeout: NAV_TIMEOUT }).catch(() => {});
  if (await isChallenged(page)) {
    if (!(await clearCloudflare(page, url))) return null;
  }
  for (let i = 0; i < 40; i++) {
    await page.evaluate(() => {
      try { window.scrollTo(0, document.body.scrollHeight); window.scrollTo(0, Math.floor(document.body.scrollHeight / 2)); window.scrollTo(0, 0); } catch (e) {}
    }).catch(() => {});
    const ready = await page.evaluate(pageReady).catch(() => false);
    if (ready) {
      const b = await page.evaluate(extractBuild).catch(() => null);
      // Require item blocks - they lazy-load AFTER the rune/skill text, so accepting on
      // pageReady alone grabs an itemless page on the rapid style navigations.
      if (b && b.itemBlocks?.length && (b.runes || noRuneMode(mode) || i > 24)) return b;
    }
    // Many style variants are "No Data Available" for a given champ/patch - skip them fast
    // instead of waiting out the whole loop.
    if (i >= 2) {
      const noData = await page
        .evaluate(() => /No Data Available/i.test((document.body && document.body.innerText) || ""))
        .catch(() => false);
      if (noData) return { noData: true };
    }
    await sleep(300);
  }
  return await page.evaluate(extractBuild).catch(() => null);
}

const has = (mode, slug, style) => fs.existsSync(path.join(OUT, "builds", mode, slug, `${style}.json`));

// metasrc's CDN is Cloudflare-protected, so a plain fetch 403s. Download through the browser
// context's request API, which carries the cf_clearance cookie from the headed Chrome.
async function downloadIcon(reqCtx, url, dest) {
  try {
    const res = await reqCtx.request.get(url);
    if (!res.ok()) return false;
    fs.writeFileSync(dest, await res.body());
    return true;
  } catch (e) {
    return false;
  }
}

// Scrape the Arena augment tier list -> data/augments.json, and MIRROR each augment icon to
// the backend (data/assets/augments/<slug>.png), rewriting the icon field to a backend-relative
// path. Augment icons live only on metasrc's CDN, so mirroring them is what lets the client
// drop metasrc entirely.
async function scrapeAugments(page, forceAll) {
  const outFile = path.join(OUT, "augments.json");
  if (!forceAll && !process.env.AUGMENTS_ONLY && fs.existsSync(outFile)) {
    console.log("[augments] already present - skipping (FORCE to refresh)");
    return;
  }
  console.log("[augments] scraping tier list…");
  await page.goto("https://www.metasrc.com/lol/arena/tier-list/augments", { waitUntil: "domcontentloaded", timeout: NAV_TIMEOUT }).catch(() => {});
  if (await isChallenged(page)) { if (!(await clearCloudflare(page, "augments"))) return; }
  for (let i = 0; i < 40; i++) {
    await page.evaluate(() => { try { window.scrollTo(0, document.body.scrollHeight); window.scrollTo(0, 0); } catch (e) {} });
    if (await page.evaluate(augmentsReady).catch(() => false)) break;
    await sleep(300);
  }
  const rows = await page.evaluate(extractAugments).catch(() => []);
  if (!rows.length) { console.log("[augments] none found"); return; }
  const desc = await page.evaluate(extractAugmentDescriptions).catch(() => ({}));
  rows.forEach((a) => { a.desc = desc[a.id] || null; });

  const dir = path.join(OUT, "assets", "augments");
  fs.mkdirSync(dir, { recursive: true });
  const reqCtx = page.context();
  let mirrored = 0;
  for (const a of rows) {
    if (!a.icon) continue;
    const fname = (a.slug || "id-" + a.id) + ".png";
    const dest = path.join(dir, fname);
    if (!fs.existsSync(dest)) { if (await downloadIcon(reqCtx, a.icon, dest)) mirrored++; }
    a.icon = "/assets/augments/" + fname; // backend-relative; client prepends its base URL
  }
  writeJson(outFile, rows);
  console.log(`[augments] wrote ${rows.length} augments, mirrored ${mirrored} new icons`);
}

async function main() {
  const t0 = Date.now();
  const version = await latestVersion();
  let roster = await championRoster(version);
  if (process.env.CHAMPS) {
    const want = new Set(process.env.CHAMPS.split(",").map((s) => s.trim().toLowerCase()));
    roster = roster.filter((c) => want.has(c.slug));
  } else if (process.env.LIMIT) {
    roster = roster.slice(0, Number(process.env.LIMIT));
  }
  // Builds change per PATCH, not daily. So a re-run on the same patch is a no-op (every file
  // is skipped), and a new patch forces a full refresh of the now-stale data. That makes the
  // nightly cron cheap - it only does real work in the day or two after a patch drops.
  let forceAll = FORCE;
  try {
    const prev = JSON.parse(fs.readFileSync(path.join(OUT, "manifest.json"), "utf8"));
    if (prev.patch && prev.patch !== version) {
      forceAll = true;
      console.log(`[scrape] new patch ${prev.patch} -> ${version}; refreshing all builds.`);
    }
  } catch (e) {}
  console.log(`[scrape] patch ${version} · ${roster.length} champions × ${MODES.length} modes · pace ${PACE_MS}ms${MANUAL ? " · MANUAL" : ""}${forceAll ? " · FORCE" : " · resume"} -> ${OUT}`);

  // CDP=http://localhost:9222 attaches to a real Chrome YOU launched (not an automation
  // browser), so Cloudflare treats it like normal browsing and solving the check actually
  // sticks - no infinite loop. Otherwise launch our own (CHANNEL=chrome uses your installed
  // browser binary; default is the bundled Chromium).
  let ctx;
  const cdp = process.env.CDP;
  if (cdp) {
    // Chrome's debug port binds IPv4 127.0.0.1; "localhost" can resolve to IPv6 ::1 → refused.
    const browser = await chromium.connectOverCDP(cdp.replace("://localhost", "://127.0.0.1"));
    ctx = browser.contexts()[0] || (await browser.newContext());
  } else {
    ctx = await chromium.launchPersistentContext(PROFILE, {
      headless: !HEADED,
      channel: process.env.CHANNEL || undefined,
      viewport: { width: 1366, height: 900 },
      // Remove the "controlled by automated test software" flag (also clears navigator.webdriver)
      // - the single most obvious tell Cloudflare reads.
      ignoreDefaultArgs: ["--enable-automation"],
      args: ["--disable-blink-features=AutomationControlled", "--no-first-run", "--no-default-browser-check"],
    });
  }
  const page = ctx.pages()[0] || (await ctx.newPage());

  await page.goto("https://www.metasrc.com/lol", { waitUntil: "domcontentloaded", timeout: NAV_TIMEOUT }).catch(() => {});
  if (!(await clearCloudflare(page, "warm-up"))) {
    console.error("[scrape] Cloudflare did not clear on warm-up. Try HEADED=1 (xvfb on a server), or MANUAL=1 to solve via VNC.");
    notify("stalled", "Cloudflare blocked at warm-up; could not start.");
    if (!cdp) await ctx.close();
    process.exit(2);
  }
  notify("running", `Scanning patch ${version} - ${roster.length} champions × ${MODES.length} modes (${MODES.join("/")}), pace ${PACE_MS}ms. I'll DM you when it's done.`);

  // Augment tier list + mirrored icons (the metasrc-only dataset/assets), once per run.
  await scrapeAugments(page, forceAll);
  if (process.env.AUGMENTS_ONLY) {
    if (!cdp) await ctx.close();
    notify("done", "Augment dataset + icons refreshed.");
    process.exit(0); // CDP connection keeps the event loop alive otherwise
  }

  const manifest = { generatedAt: new Date(t0).toISOString(), patch: version, champions: {} };
  let okC = 0, failC = 0, skipC = 0, ndC = 0, dupC = 0, pages = 0;

  for (const champ of roster) {
    const entry = { name: champ.name, key: champ.key, icon: champ.icon, modes: {} };
    for (const mode of MODES) {
     try {
      // Resume: if the recommended build exists and we're not forcing, reuse it for the style
      // list and only fill in missing styles.
      let rec = null;
      const recFile = path.join(OUT, "builds", mode, champ.slug, "recommended.json");
      if (!forceAll && fs.existsSync(recFile)) {
        rec = JSON.parse(fs.readFileSync(recFile, "utf8"));
        skipC++;
      } else {
        await sleep(jitter());
        rec = await loadBuild(page, buildUrl(champ.slug, mode, "recommended"), mode);
        pages++;
        if (!rec || !rec.itemBlocks?.length) { failC++; process.stdout.write(`  ✗ ${champ.slug}/${mode}\n`); continue; }
        writeJson(recFile, rec);
        okC++;
      }

      const styles = (rec.availableStyles || []).filter((s) => s.param !== "recommended");
      const dataStyles = [{ param: "recommended", label: "Recommended" }]; // recommended has data
      const recSig = buildSig(rec);
      let did = 0, nd = 0, dup = 0;
      // Survey mode: only load the recommended page (to read the style list) - used to size a
      // full run cheaply without scraping every style.
      for (const st of process.env.COUNT_ONLY ? [] : styles) {
        const stFile = path.join(OUT, "builds", mode, champ.slug, `${st.param}.json`);
        if (!forceAll && has(mode, champ.slug, st.param)) {
          // Resume path. An already-written file can still be a duplicate of recommended, left by
          // a run made while metasrc was ignoring ?build= - delete it so the app stops offering it.
          if (buildSig(readJsonSafe(stFile)) === recSig) { fs.unlinkSync(stFile); dup++; dupC++; continue; }
          skipC++; dataStyles.push(st); continue;
        }
        await sleep(jitter());
        const sb = await loadBuild(page, buildUrl(champ.slug, mode, st.param), mode);
        pages++;
        if (sb && sb.itemBlocks?.length && buildSig(sb) === recSig) { dup++; dupC++; } // page ignored ?build=
        else if (sb && sb.itemBlocks?.length) { writeJson(stFile, sb); okC++; did++; dataStyles.push(st); }
        else if (sb && sb.noData) { nd++; ndC++; } // legitimately empty for this champ/patch - skip quietly
        else { failC++; process.stdout.write(`    ✗ ${champ.slug}/${mode}/${st.param} (${sb ? "no itemBlocks" : "null/challenged"})\n`); }
      }
      // Record only styles that actually have data, so the app offers real options (not metasrc's
      // full list of mostly-empty variants). Survey mode keeps the raw list for sizing.
      entry.modes[mode] = { styles: process.env.COUNT_ONLY ? rec.availableStyles || [] : dataStyles };
      process.stdout.write(`  ✓ ${champ.slug}/${mode} (+${did} styles, ${nd} no-data, ${dup} dup)\n`);
     } catch (e) {
       // One flaky page (e.g. a mid-evaluate navigation) must never abort the whole scan -
       // log it, count it, and carry on; the next run's resume fills the gap.
       failC++;
       process.stdout.write(`  ✗ ${champ.slug}/${mode} (error: ${String((e && e.message) || e).slice(0, 90)})\n`);
     }
    }
    manifest.champions[champ.slug] = entry;
    writeJson(path.join(OUT, "manifest.json"), manifest); // checkpoint each champ
  }

  if (!cdp) await ctx.close();
  const mins = ((Date.now() - t0) / 60000).toFixed(1);
  notify("done", `Scan complete in ${mins} min - patch ${version}. ${okC} builds saved, ${ndC} no-data, ${dupC} duplicate-of-recommended, ${failC} failed, ${skipC} skipped, ${pages} page loads across ${roster.length} champions × ${MODES.length} modes.`);
  process.exit(0); // the CDP connection would otherwise keep the process alive
}

main().catch((e) => { console.error(e); notify("error", String(e && e.message || e)); process.exit(1); });
