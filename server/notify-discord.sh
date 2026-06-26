#!/usr/bin/env bash
# Scraper signal -> Discord DM, via the Arsonist bot's token (read live from its config.py,
# never hardcoded). Invoked as NOTIFY_CMD by scrape.js with LANTERN_STATE / LANTERN_MSG /
# LANTERN_VNC in the environment.
USER_ID="${LANTERN_DISCORD_ID:-178525733600100352}"
export TOKEN=$(grep -E '^TOKEN' /home/yuma/Arsonist/config.py | sed -E 's/^TOKEN *= *"([^"]+)".*/\1/')

case "${LANTERN_STATE:-?}" in
  running)     HEAD="🔥 Scan started";;
  done)        HEAD="✅ Scan complete";;
  needs_solve) HEAD="⚠️ Needs manual solve";;
  stalled)     HEAD="⛔ Scan stalled";;
  error)       HEAD="❌ Scan error";;
  *) exit 0;;  # ignore other states
esac

VNCLINE=""
[ "${LANTERN_STATE}" = "needs_solve" ] && [ -n "${LANTERN_VNC}" ] && VNCLINE="VNC: ${LANTERN_VNC}"
export CONTENT="**LanternGG — ${HEAD}**
${LANTERN_MSG}
${VNCLINE}"
export USER_ID

python3 - <<'PY'
import os, json, urllib.request
tok, uid, content = os.environ["TOKEN"], os.environ["USER_ID"], os.environ["CONTENT"].strip()
def api(method, path, data):
    req = urllib.request.Request(
        "https://discord.com/api/v10" + path,
        data=json.dumps(data).encode(), method=method,
        headers={"Authorization": "Bot " + tok, "Content-Type": "application/json",
                 # Discord's edge 403s the default python-urllib User-Agent — set a real one.
                 "User-Agent": "LanternGG-Notifier (https://lantern.gg, 0.1)"})
    return json.load(urllib.request.urlopen(req))
try:
    dm = api("POST", "/users/@me/channels", {"recipient_id": uid})
    api("POST", f"/channels/{dm['id']}/messages", {"content": content})
    print("[notify-discord] sent:", os.environ.get("LANTERN_STATE"))
except Exception as e:
    print("[notify-discord] FAILED:", e)
PY
