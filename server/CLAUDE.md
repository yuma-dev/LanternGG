# LanternGG data server - how the scan works

This box pre-scrapes **metasrc** once per patch and serves the result as static JSON so the
desktop app fetches builds in milliseconds (and never touches metasrc itself). Lives in
`~/lantern-server`. Node 22, Ubuntu, Google Chrome + Xvfb.

---

## The core problem and the solution (read this first)

metasrc is behind **Cloudflare**. Everything we tried that gets blocked, and the one thing that
works:

- **Headless Chromium → blocked.** Cloudflare hard-challenges headless browsers regardless of IP
  (even this clean residential IP). `rebrowser-playwright`, stealth, real-Chrome `channel`,
  removing `--enable-automation`/`--no-sandbox` - none of it passes headless.
- **Playwright *launching* a browser → blocked.** Any browser Playwright launches gets the
  `navigator.webdriver` flag + the "controlled by automated software" tells, and Cloudflare
  loops the challenge forever (solving it never sticks).
- **✅ What works: a NORMAL headed Chrome that we launch ourselves, then *attach* to over CDP.**
  Launched as a plain browser (no automation flags), Cloudflare treats it like a real visitor
  and clears automatically. Playwright then `connectOverCDP()` and just *drives* it - attaching
  doesn't set the automation tells, so it stays "human". On a headless server, the display comes
  from **Xvfb** (a virtual framebuffer).

`run.sh` implements exactly that: Xvfb → launch real Chrome with `--remote-debugging-port` →
`CDP=http://127.0.0.1:9222 node scrape.js`.

> Asset CDN (`cdn.metasrc.com`) is **also** Cloudflare-protected - a plain `fetch`/`curl` 403s.
> Augment icons are downloaded through the browser context (`ctx.request.get`), which carries the
> Chrome's `cf_clearance` cookie.

---

## Files

```
run.sh              start Xvfb + a normal headed Chrome (debug port 9222) + run scrape.js attached
scrape.js           the scraper (builds + augments)
serve.js            static CORS file server for ./data  (port 8787)
prune-dupes.js      one-off repair: delete style builds identical to recommended + fix manifest
notify-discord.sh   NOTIFY_CMD hook -> DMs Discord via the Arsonist bot token
lib/extract.js      in-page extractors (run via page.evaluate): build pages + augment tier list
lib/metasrc.js      champion roster (from Data Dragon) + metasrc URL builder
lib/sig.js          build content fingerprint (used to spot styles that are really recommended)
diag.js             one-off: dump a build page's structure (debugging)
data/               OUTPUT (git-ignored) - see "Data layout"
.profile/           Playwright persistent profile (mostly unused now; CDP path uses Chrome's own)
```

---

## metasrc URLs and the style-variant breakage (2026-09)

Two separate things changed on metasrc's side, both of which silently poisoned the data:

1. **Builds moved** from `/lol[/<mode>]/build/<slug>` to `/lol[/<mode>]/champions/<slug>/build`.
   The old form 301s to the new one **and drops the query string**, so a legacy `?build=<style>`
   URL lands on the recommended page. `lib/metasrc.js` now emits the new form, and
   `lib/extract.js` parses champion/lane out of both shapes (on the new path the old parser
   returned champion `"build"`).
2. **`?build=<style>` no longer varies the page** - mechanism NOT established. Observed: loading
   the new URL with `?build=ap` leaves metasrc's own "Build Style:" selector reading
   "Recommended" and the items unchanged, and every response comes back `cf-cache-status: HIT`
   whatever the param (cache busters and `Cache-Control: no-cache` included). That is consistent
   with an edge cache keyed on the path only, but it was never confirmed by driving the site's
   own Build Style dropdown as a user - a consent wall blocked that test. metasrc has since moved
   the style picker from plain links to a dropdown, so the param may simply no longer be the
   mechanism. **Find out before assuming styles are gone for good.**

Whatever the cause, every style scraped "successfully" and wrote a copy of the recommended build,
and the app showed a dozen style chips that all rendered the same thing. `lib/sig.js` fingerprints
a build's actual content, and `scrape.js` now **drops a style whose build is identical to
recommended** - not written, not listed in the manifest. That is worth keeping either way: a style
that is byte-for-byte recommended is not worth offering. If the real fetch mechanism is found (or
metasrc starts honouring the param again), the styles reappear on their own with no code change.

To repair data written before that check existed (without re-scraping ~6000 pages):

```bash
cd ~/lantern-server
DRY=1 node prune-dupes.js      # report what would go
node prune-dupes.js            # delete the duplicates + rewrite manifest.json
```

---

## What one run does (`node scrape.js`, normally via `run.sh`)

1. **Connect** to the already-running Chrome over CDP (`CDP=http://127.0.0.1:9222`). The address
   is normalized `localhost → 127.0.0.1` (Chrome binds IPv4; `localhost` can resolve to IPv6 `::1`
   and refuse).
2. **Warm-up**: navigate to `metasrc.com/lol`, clear Cloudflare. If stuck and `MANUAL=1`, it
   notifies `needs_solve` and waits up to 15 min for a human to solve it via VNC.
3. **Patch check**: compares the existing `data/manifest.json` patch to the current Data Dragon
   version. **Same patch → resume** (skip files that already exist). **New patch → re-scrape all**
   (builds change per patch, not daily - so a same-patch re-run is a near-no-op).
4. **Augments** (`scrapeAugments`): scrape the Arena augment tier list → `data/augments.json`
   (names, tiers, pick%, rarity, descriptions) and **mirror every augment icon** to
   `data/assets/augments/<slug>.png`, rewriting each `icon` field to that backend path. Skipped if
   `augments.json` already exists (unless `FORCE`/`AUGMENTS_ONLY`). Augment icons live ONLY on
   metasrc's CDN - mirroring them is what lets the client drop metasrc entirely.
5. **Builds**: for every champion × mode:
   - Load the **recommended** page → `data/builds/<mode>/<champ>/recommended.json`. Its DOM lists
     the available **styles** (`?build=ap`, `crit`, …).
   - For each style: load `?build=<style>`:
     - has item data → write `<style>.json`
     - **"No Data Available"** → skip *fast* (metasrc lists ~13 style variants per champ but most
       are empty for a given champ/patch - only ~3 SR / many Arena+ARAM actually have data)
     - genuine failure → counted, logged, moved on
   - `manifest.json` records only the styles that actually have data, and is **checkpointed after
     every champion** (so a crash loses at most one champ).
6. **Notify `done`** with the tally, then `process.exit(0)` (the CDP connection would otherwise
   keep Node alive forever).

**Resilience:** each champion-mode is wrapped in try/catch - one flaky page (e.g. a mid-evaluate
navigation) is logged and skipped, never aborting the run. Existing data is never wiped, so a
crashed/partial/interrupted run leaves last-good data and the next run resumes.

---

## Run / stop / monitor

```bash
# Full scan, DETACHED (survives SSH/Claude closing). This is the production invocation:
cd ~/lantern-server
setsid env MODES=sr,arena,aram,mayhem PACE_MS=2000 \
  NOTIFY_CMD=~/lantern-server/notify-discord.sh \
  bash ./run.sh </dev/null >/tmp/lantern-fullrun.log 2>&1 &

# Watch progress
tail -f /tmp/lantern-fullrun.log
find ~/lantern-server/data/builds -name '*.json' | wc -l            # build files so far
node -e 'console.log(Object.keys(require("./data/manifest.json").champions).length," champs")'

# Stop  (the [s] trick avoids the pkill matching/killing your own shell!)
kill $(ps -ef | grep '[s]crape.js' | awk '{print $2}')

# Serve the data (port 8787, CORS open)
node serve.js     # or run under systemd/pm2; or point Caddy/nginx at ./data
```

Scale: ~173 champs × 4 modes ≈ **~6,000 page loads**, **~9-10 h** at `PACE_MS=2000`. It's a
**per-patch** job (every ~2 weeks), so that's an overnight run; nightly cron is a no-op until the
patch bumps. Lower `PACE_MS` (e.g. 800) ≈ ~half the time - the attach handles the rate fine,
pacing is only politeness to metasrc.

---

## Environment variables

| var | meaning |
|---|---|
| `MODES` | comma list of modes to scrape (default `sr,aram,arena,urf,mayhem`; we use `sr,arena,aram,mayhem`) |
| `PACE_MS` | base delay between page loads (+ up to 700 ms jitter). default 3000 |
| `CHAMPS` | comma list of champ slugs (testing) |
| `LIMIT` | first N champs (testing) |
| `FORCE` | re-scrape even if a file exists |
| `COUNT_ONLY` | only load recommended pages (to *survey* style counts cheaply) |
| `AUGMENTS_ONLY` | scrape only the augment dataset + icons, then exit |
| `MANUAL` | on a stuck Cloudflare, notify `needs_solve` and wait for a human (VNC) instead of failing |
| `CDP` | attach to an existing Chrome (`http://127.0.0.1:9222`) instead of launching one. **run.sh sets this** |
| `NOTIFY_CMD` | command run on each state change (we point it at `notify-discord.sh`) |
| `VNC_HINT` | string sent in the `needs_solve` DM telling you how to VNC in |
| `LANTERN_DISCORD_ID` | who to DM (default `178525733600100352`) |
| `OUT` | output dir (default `./data`) |
| `HEADED` / `CHANNEL` / `BACKEND` | only relevant to the launch-our-own-browser path; unused when `CDP` is set (CDP always uses plain Playwright) |
| `DBG_PORT` / `DISPLAY_NUM` / `CHROME_PROFILE` | run.sh knobs (defaults 9222 / 99 / `~/.lantern-chrome`) |

---

## Data layout (served by serve.js / the app fetches these)

```
data/
  manifest.json                       # { patch, generatedAt, champions: { slug: {name,key,icon, modes:{mode:{styles:[...]}} } } }
  builds/<mode>/<champ>/<style>.json  # one build per champ/mode/style (ids/slugs/stats - see below)
  augments.json                       # [ {id,name,slug,rarity,tier,pickRate,games,icon:"/assets/augments/..",desc} ]
  assets/augments/<slug>.png          # mirrored augment icons (metasrc-only assets)
  status.json                         # last notify state (machine-readable)
```

A build JSON holds **ids / slugs / internal-names + stats** - NOT display strings or asset URLs:
`itemBlocks` = item ids, `runes` = perk ids, `summonerSpells` = internal names, champ/matchups =
slugs, plus `tier/winRate/games/skillPriority/availableStyles`. The client resolves
item/rune/spell/champ names+icons from **Riot Data Dragon** (not metasrc). The only metasrc-origin
assets are augment icons (mirrored here) and a couple of icon URLs in the client still being
migrated to Data Dragon.

---

## Notifications (Discord)

`notify-discord.sh` is the `NOTIFY_CMD`. It reads the **Arsonist bot token** live from
`~/Arsonist/config.py` (never hardcoded), opens a DM channel with `LANTERN_DISCORD_ID`, and sends
a message. States: `running` (🔥 scan started, with scope), `done` (✅ tally + duration),
`needs_solve` (⚠️ Cloudflare stuck - includes the VNC command), `stalled` / `error` (⛔/❌).

> Gotcha: Discord's edge 403s the default `python-urllib` User-Agent - the script sets a real one.

---

## Manual Cloudflare solve (rarely needed)

If a run reports `needs_solve` (only when `MANUAL=1`), the headed Chrome on display `:99` is
sitting on the challenge. VNC into that display, solve the one checkbox, and the run resumes; the
`cf_clearance` cookie persists in `~/.lantern-chrome` so it won't ask again for a while. (In
practice the attach path clears Cloudflare automatically and this almost never fires.)

```bash
Xvfb :99 -screen 0 1366x900x24 &
x11vnc -display :99 -localhost -nopw -forever &     # then: ssh -L 5900:localhost:5900 yuma@<ip>, VNC to localhost:5900
```

---

## Keeping `lib/extract.js` honest

`extractBuild` / `extractAugments` are ports of the desktop app's `HARVEST_INIT_SCRIPT`
(`src-tauri/src/lib.rs`). If metasrc's DOM changes, both must be updated so the server JSON stays
identical to what the app expects.
