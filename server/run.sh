#!/usr/bin/env bash
# Headless-server runner: starts a virtual display, launches a NORMAL headed Chrome (no
# automation flags, so Cloudflare treats it like a real visitor), and runs the scraper attached
# to it over CDP. Env vars (MODES, LIMIT, COUNT_ONLY, PACE_MS, FORCE, MANUAL, OUT, …) pass
# straight through to scrape.js.
#
#   ./run.sh                         # full run
#   COUNT_ONLY=1 MODES=sr,arena ./run.sh
set -e
cd "$(dirname "$0")"

DISPLAY_NUM="${DISPLAY_NUM:-99}"
export DISPLAY=":${DISPLAY_NUM}"
PROFILE_DIR="${CHROME_PROFILE:-$HOME/.lantern-chrome}"
DBG_PORT="${DBG_PORT:-9222}"

# 1) Virtual display (idempotent)
if ! xdpyinfo -display "$DISPLAY" >/dev/null 2>&1; then
  echo "[run] starting Xvfb on $DISPLAY"
  Xvfb "$DISPLAY" -screen 0 1366x900x24 >/tmp/lantern-xvfb.log 2>&1 &
  sleep 2
fi

# 2) Normal headed Chrome with the debug port (idempotent). NO --headless, NO automation flags.
if ! curl -s "http://127.0.0.1:${DBG_PORT}/json/version" >/dev/null 2>&1; then
  echo "[run] launching Chrome (headed, $DISPLAY) on debug port ${DBG_PORT}"
  google-chrome \
    --remote-debugging-port="${DBG_PORT}" \
    --user-data-dir="${PROFILE_DIR}" \
    --no-first-run --no-default-browser-check \
    --disable-features=Translate --disable-popup-blocking \
    "https://www.metasrc.com/lol" >/tmp/lantern-chrome.log 2>&1 &
  # give it time to load + clear a (passive) Cloudflare challenge as a real browser
  sleep 12
fi

# 3) Scrape, attached to that Chrome
echo "[run] attaching scraper over CDP :${DBG_PORT}"
CDP="http://127.0.0.1:${DBG_PORT}" node scrape.js
