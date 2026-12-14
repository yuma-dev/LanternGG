//! In-game Live Client Data API (https://127.0.0.1:2999/liveclientdata/*).
//!
//! Available only while a game is in progress. No auth; self-signed cert (same handling as
//! the LCU). This is the lightweight, no-screen-capture data source for the in-game overlay
//! (gold, items, abilities, timers) - and the probe we use to test whether Riot exposes
//! Arena augment offers here.
//!
//! Kept for the planned in-game stats peek (gold/items/level) and as a re-runnable augment-API
//! probe for future patches - not wired to a command yet. See docs/ingame-overlay-plan.md §5.
#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use serde_json::Value;

const BASE: &str = "https://127.0.0.1:2999/liveclientdata";

/// Latched once the game clock has been seen running, so the roster poll (1/s while InProgress)
/// stops asking the game. Cleared by `reset_gameplay_started` when the LCU phase leaves the game
/// or the Live Client API goes away, so the next match's loading screen is not mistaken for play.
static GAMEPLAY_STARTED: AtomicBool = AtomicBool::new(false);

/// A positive game clock distinguishes gameplay from the LCU's shared loading/InProgress phase.
pub async fn gameplay_started() -> bool {
    if GAMEPLAY_STARTED.load(Ordering::Relaxed) {
        return true;
    }
    let response = client().get(format!("{BASE}/gamestats"))
        .timeout(std::time::Duration::from_millis(400)).send().await;
    let Ok(response) = response else { return false; };
    let Ok(response) = response.error_for_status() else { return false; };
    let Ok(data) = response.json::<Value>().await else { return false; };
    let started = data["gameTime"].as_f64().is_some_and(|time| time.is_finite() && time > 0.0);
    if started {
        GAMEPLAY_STARTED.store(true, Ordering::Relaxed);
    }
    started
}

/// Forget the latched "gameplay started" state (game over / not in a game phase).
pub fn reset_gameplay_started() {
    GAMEPLAY_STARTED.store(false, Ordering::Relaxed);
}

/// Cheap liveness probe: is the Live Client API (i.e. a game) still answering? /gamestats is a
/// few hundred bytes, unlike /allgamedata which serialises every player, item and event.
pub async fn game_alive() -> bool {
    client()
        .get(format!("{BASE}/gamestats"))
        .timeout(std::time::Duration::from_millis(1500))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}

/// One shared client so requests reuse a kept-alive connection. PERF: this API is served by the
/// game process itself; a new `reqwest::Client` per call meant a fresh TCP + TLS handshake inside
/// League for every poll (~1.7/s, ~200 sockets in TIME_WAIT during a match), on top of the request.
fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .pool_max_idle_per_host(2)
            .build()
            .expect("reqwest client")
    })
}

pub async fn all_game_data() -> Result<Value, String> {
    client()
        .get(format!("{BASE}/allgamedata"))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())
}

/// The local player's champion as a Data-Dragon slug (lowercased internal id, e.g. "monkeyking"
/// for Wukong), or None if not in a game / can't be determined. Derives the slug from
/// `rawChampionName` ("game_character_displayname_MonkeyKing") which matches the ddragon id
/// convention - more reliable than the localized display name. Identifies the local player by
/// the active player's name across the field-name variants Riot has used (summonerName / riotId).
pub async fn local_champion_slug() -> Option<String> {
    champion_slug_from(&all_game_data().await.ok()?)
}

/// The local player's champion slug + the game mode (e.g. "CHERRY" for Arena) from a single Live
/// Client read. Available whenever a game is running - even when the League *client* is closed and
/// the LCU is unavailable, which is exactly the case the LCU-gated path used to miss.
pub async fn ingame_champion_and_mode() -> Option<(String, Option<String>)> {
    let data = all_game_data().await.ok()?;
    let slug = champion_slug_from(&data)?;
    let mode = data
        .pointer("/gameData/gameMode")
        .and_then(|m| m.as_str().map(String::from));
    Some((slug, mode))
}

/// Identify the local player in the game data and derive their Data-Dragon champion slug.
fn champion_slug_from(data: &Value) -> Option<String> {
    let ap = data.get("activePlayer")?;
    // Prefer riotId (current canonical); skip empty fields. Modern clients leave the deprecated
    // `summonerName` as "" - taking it blindly would match the wrong player (or none).
    let me_name = ["riotId", "riotIdGameName", "summonerName"]
        .iter()
        .find_map(|k| ap.get(*k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()))?;

    let players = data.get("allPlayers")?.as_array()?;
    let me = players.iter().find(|p| {
        ["riotId", "riotIdGameName", "summonerName"]
            .iter()
            .any(|k| p.get(*k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) == Some(me_name))
    })?;

    let raw = me.get("rawChampionName").and_then(|v| v.as_str());
    if let Some(raw) = raw {
        if let Some(id) = raw.rsplit('_').next().filter(|s| !s.is_empty()) {
            return Some(id.to_lowercase());
        }
    }
    // Fallback: the localized display name, lowercased + stripped to alphanumerics.
    me.get("championName")
        .and_then(|v| v.as_str())
        .map(|n| n.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase())
        .filter(|s| !s.is_empty())
}

/// TEMP diagnostic: once a game is live, poll the API and report whether the word
/// "augment" appears ANYWHERE in the data - and dump the raw JSON for inspection. Also
/// probes a couple of guessed augment-specific endpoints. Runs until we've confirmed.
pub async fn probe_augments() {
    let c = client();
    let guesses = [
        "/allgamedata",
        "/activeplayer",
        "/playeraugments",
        "/activeplayeraugments",
        "/playerlist",
    ];
    let mut announced_ingame = false;
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;

        // /allgamedata is the superset; only probe further once it's reachable (in-game).
        let Ok(resp) = c.get(format!("{BASE}/allgamedata")).send().await else { continue; };
        let Ok(text) = resp.text().await else { continue; };
        if !announced_ingame {
            tracing::info!(target: "ingame", bytes = text.len(), "probe: /allgamedata reachable");
            announced_ingame = true;
        }

        let has_augment = text.to_lowercase().contains("augment");
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("dbg-liveclient.json");
        let _ = std::fs::write(&out, &text);

        if has_augment {
            tracing::info!(target: "ingame", "probe: 'augment' FOUND in /allgamedata - dumping all endpoints");
            for ep in guesses {
                if let Ok(r) = c.get(format!("{BASE}{ep}")).send().await {
                    let status = r.status();
                    let body = r.text().await.unwrap_or_default();
                    let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("..")
                        .join(format!("dbg-liveclient-{}.json", ep.trim_start_matches('/')));
                    let _ = std::fs::write(&f, &body);
                    tracing::info!(target: "ingame", endpoint = ep, %status, bytes = body.len(), "probe");
                }
            }
            tracing::info!(target: "ingame", "probe: dumps written to dbg-liveclient-*.json");
        } else if announced_ingame {
            // 1500ms loop, so throttled: without this it is one line per tick, forever.
            crate::info_every!(
                std::time::Duration::from_secs(60),
                target: "ingame",
                "probe: in-game, no 'augment' mention yet (waiting for augment-select round)"
            );
        }
    }
}
