# LanternGG data server

Pre-scrapes metasrc nightly and serves the result as static JSON, so the desktop app fetches
builds in ~milliseconds instead of doing a live page scrape per request. This is what makes
**hover-follow** (showing a champion's build the instant you hover it in champ select) and
instant lock work — a live scrape is 0.5–5 s, a file read is ~10 ms.

The app uses this when reachable and **falls back to its built-in live scraper** otherwise, so
the server is an accelerator, never a hard dependency.

## What it does

`scrape.js` drives a real Chromium (Playwright) — which passes Cloudflare like a normal
browser, clearing it once into a persistent profile — and runs the **exact same `extract()`**
the app's harvester uses (see `lib/extract.js`) over every champion × mode × style. Output:

```
data/
  manifest.json                         # patch, per-champ available modes + styles
  builds/<mode>/<champ>/<style>.json     # one build per champ/mode/style
```

`serve.js` serves `data/` over HTTP with permissive CORS.

## Setup (Linux homeserver)

```bash
cd server
npm install                 # installs Playwright + downloads Chromium
# system deps for headless Chromium (Debian/Ubuntu):
npx playwright install-deps chromium
```

If headless Chromium gets stuck on Cloudflare, run it headed under a virtual display:

```bash
sudo apt-get install -y xvfb
HEADED=1 xvfb-run -a node scrape.js
```

## Run

```bash
# Full nightly run (all champs, all modes). ~30–60 min, a few hundred MB.
OUT=/srv/lantern/data node scrape.js

# Serve it
OUT=/srv/lantern/data PORT=8787 node serve.js
# (or point Caddy/nginx at /srv/lantern/data instead)
```

Nightly cron (3:30am), then a long-lived server (systemd/pm2 for `serve.js`):

```cron
30 3 * * *  cd /srv/lantern/server && OUT=/srv/lantern/data HEADED=1 xvfb-run -a node scrape.js >> /var/log/lantern-scrape.log 2>&1
```

## Testing knobs

```bash
CHAMPS=aurora,vladimir node scrape.js   # just these champs
LIMIT=5 node scrape.js                  # first N champs
MODES=sr,arena node scrape.js           # subset of modes
HEADED=1 node scrape.js                 # watch the browser
```

## When Cloudflare gets stuck (manual solve via VNC)

The scraper is built to *not* trigger Cloudflare (stealthed browser, paced requests, a
persistent profile that re-uses the clearance cookie). When it still gets challenged and can't
auto-clear, run it with `MANUAL=1`: it keeps the browser open, writes `data/status.json`, and
fires `NOTIFY_CMD` so your **Discord bot can ping you** — then you VNC in, solve the one
challenge in the live browser, and it resumes on its own.

Wire your bot to the signal:

```bash
# NOTIFY_CMD runs on each state change with these in its environment:
#   LANTERN_STATE = needs_solve | running | done | stalled | error
#   LANTERN_MSG   = human message
#   LANTERN_VNC   = your VNC_HINT string (the command you run to connect)
HEADED=1 MANUAL=1 \
  VNC_HINT="ssh -L 5900:localhost:5900 you@homeserver  # then open VNC to localhost:5900" \
  NOTIFY_CMD="/srv/lantern/notify-discord.sh" \
  xvfb-run -a node scrape.js
```

`notify-discord.sh` (your side) just relays `$LANTERN_MSG` + `$LANTERN_VNC` to the bot when
`$LANTERN_STATE = needs_solve`. The bot DMs you the VNC command; you connect, solve, done. The
profile keeps the cookie, so you won't be bothered again for hours/days.

Run a VNC server against the Xvfb display so there's something to connect to:

```bash
Xvfb :99 -screen 0 1366x900x24 &
x11vnc -display :99 -localhost -nopw -forever &        # reachable via the ssh -L tunnel above
DISPLAY=:99 MANUAL=1 NOTIFY_CMD=... VNC_HINT=... node scrape.js
```

Because every build is written incrementally and existing files are skipped, a stuck/failed/
interrupted run **leaves last-good data in place** and the next run **resumes** where it left
off (`FORCE=1` to re-scrape everything).

## Point the app at it

In the overlay's options (or the companion settings, once wired): set the data source URL to
`http://<homeserver>:8787`. LAN-only is simplest and most private; for access away from home,
front it with Tailscale or a Cloudflare Tunnel.

## Keeping extract() in sync

`lib/extract.js` is a port of the Tauri harvester's `HARVEST_INIT_SCRIPT` (in
`src-tauri/src/lib.rs`). If the metasrc DOM changes and one is updated, update the other so the
server JSON stays identical to the app's live-scrape shape.
