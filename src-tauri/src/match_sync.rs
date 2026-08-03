//! Match-history sync loop + LCU JSON normalization.
//!
//! A dedicated task (mirrors `orchestrate()`'s connect/rediscover pattern with its own LCU
//! connection cache) keeps the local SQLite store fresh: incremental head sync on every
//! (re)connect, a resumable deep backfill once per account, and a post-game fast path that
//! surfaces a finished game within seconds (eog stats block → provisional row, then full detail
//! via list polling). All parsing is defensive: LCU shapes vary by patch and a missing field
//! must never panic.

use crate::lcu;
use crate::store::{self, MatchRow, PartRow, ARENA_QUEUES};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

/// The sync loop's live connection state, read by `mh_status` (the LCU may be down while the UI
/// still serves from the DB).
static CONNECTED: AtomicBool = AtomicBool::new(false);
/// True while a backfill / head sync / post-game finalize is running - `MhStatus.syncing`.
static SYNCING: AtomicBool = AtomicBool::new(false);
/// Last time a sync pass touched the DB (ms since epoch), 0 = never.
static LAST_SYNC_MS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub fn connected() -> bool {
    CONNECTED.load(Ordering::Relaxed)
}
pub fn syncing() -> bool {
    SYNCING.load(Ordering::Relaxed)
}
pub fn last_sync_ms() -> Option<i64> {
    let v = LAST_SYNC_MS.load(Ordering::Relaxed);
    (v != 0).then_some(v)
}

/// `mh_force_sync` pings this to kick an out-of-band head sync.
fn force_notify() -> &'static Notify {
    static N: OnceLock<Notify> = OnceLock::new();
    N.get_or_init(Notify::new)
}

pub fn request_force_sync() {
    force_notify().notify_one();
}

// ---------------------------------------------------------------------------
// normalization
// ---------------------------------------------------------------------------

fn i(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(0)
}
fn s(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}

/// Is this queue/mode an Arena (CHERRY) game?
fn is_cherry(mode: &str, queue_id: i64) -> bool {
    mode == "CHERRY" || ARENA_QUEUES.contains(&queue_id)
}

/// Build a Riot ID string from a participantIdentity `player` object.
fn riot_id_from_player(player: &Value) -> String {
    let name = player.get("gameName").and_then(|v| v.as_str()).unwrap_or_default();
    let tag = player.get("tagLine").and_then(|v| v.as_str()).unwrap_or_default();
    if !name.is_empty() && !tag.is_empty() {
        return format!("{name}#{tag}");
    }
    player.get("summonerName").and_then(|v| v.as_str()).unwrap_or_default().to_string()
}

/// Normalize one participant (`stats` object) into a `PartRow`. `mode` selects arena handling.
fn part_from_stats(
    participant: &Value,
    identity_player: Option<&Value>,
    is_self: bool,
    mode: &str,
    queue_id: i64,
) -> PartRow {
    let stats = participant.get("stats").cloned().unwrap_or(Value::Null);
    let cherry = is_cherry(mode, queue_id);

    let mut items = Vec::with_capacity(7);
    for k in ["item0", "item1", "item2", "item3", "item4", "item5", "item6"] {
        items.push(i(&stats, k));
    }
    let mut augments = Vec::new();
    for k in ["playerAugment1", "playerAugment2", "playerAugment3", "playerAugment4", "playerAugment5", "playerAugment6"] {
        let a = i(&stats, k);
        // The LCU can repeat an id across playerAugment slots - dedupe so per-augment stats
        // never count one game twice.
        if a != 0 && !augments.contains(&a) {
            augments.push(a);
        }
    }
    let cs = i(&stats, "totalMinionsKilled") + i(&stats, "neutralMinionsKilled");

    let (subteam_id, placement, win) = if cherry {
        let placement = i(&stats, "subteamPlacement");
        let sub = i(&stats, "playerSubteamId");
        (
            (sub != 0).then_some(sub),
            (placement != 0).then_some(placement),
            placement >= 1 && placement <= 4, // arena "win" = top 4
        )
    } else {
        (None, None, stats.get("win").and_then(|v| v.as_bool()).unwrap_or(false))
    };

    let (puuid, riot_id) = match identity_player {
        Some(p) => {
            let pu = p.get("puuid").and_then(|v| v.as_str()).map(|s| s.to_string());
            (pu.filter(|s| !s.is_empty()), riot_id_from_player(p))
        }
        None => (None, String::new()),
    };

    let keystone = {
        let k = i(&stats, "perk0");
        (k != 0).then_some(k)
    };
    let sub_style = {
        let k = i(&stats, "perkSubStyle");
        (k != 0).then_some(k)
    };

    PartRow {
        puuid,
        riot_id,
        is_self,
        champion_id: i(participant, "championId"),
        team_id: i(participant, "teamId"),
        subteam_id,
        placement,
        win,
        kills: i(&stats, "kills"),
        deaths: i(&stats, "deaths"),
        assists: i(&stats, "assists"),
        damage: i(&stats, "totalDamageDealtToChampions"),
        damage_taken: i(&stats, "totalDamageTaken"),
        healed: i(&stats, "totalHeal"),
        gold: i(&stats, "goldEarned"),
        cs,
        level: i(&stats, "champLevel"),
        items,
        augments,
        spells: vec![i(participant, "spell1Id"), i(participant, "spell2Id")],
        keystone,
        sub_style,
    }
}

/// Map participantId → identity `player` object from a full match detail.
fn identity_map(game: &Value) -> std::collections::HashMap<i64, Value> {
    let mut map = std::collections::HashMap::new();
    if let Some(ids) = game.get("participantIdentities").and_then(|v| v.as_array()) {
        for id in ids {
            let pid = id.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
            if let Some(player) = id.get("player") {
                map.insert(pid, player.clone());
            }
        }
    }
    map
}

/// Shared header extraction for the `matches` row (game meta) from a match-history game object.
fn match_header(game: &Value, detail: &str) -> MatchRow {
    let queue_id = i(game, "queueId");
    let mode = s(game, "gameMode");
    // gameDuration is seconds in match history (already), but some payloads use ms - guard: if
    // it's implausibly large (> 24h in "seconds"), treat as ms.
    let raw_dur = i(game, "gameDuration");
    let dur = if raw_dur > 86_400 { raw_dur / 1000 } else { raw_dur };
    MatchRow {
        game_id: i(game, "gameId"),
        queue_id,
        game_mode: mode,
        game_creation_ms: i(game, "gameCreation"),
        game_duration_sec: dur,
        game_version: game.get("gameVersion").and_then(|v| v.as_str()).map(|s| s.to_string()),
        detail: detail.to_string(),
        raw: game.to_string(),
        participants: Vec::new(),
    }
}

/// Normalize a full match-detail JSON (`/games/{id}`) into a `MatchRow` with every participant.
/// `self_puuid` marks the owning account's row.
pub fn normalize_full(game: &Value, self_puuid: &str) -> Option<MatchRow> {
    let game_id = i(game, "gameId");
    if game_id == 0 {
        return None;
    }
    let mut m = match_header(game, "full");
    let idents = identity_map(game);
    let mode = m.game_mode.clone();
    let queue_id = m.queue_id;

    let participants = game.get("participants").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    for p in &participants {
        let pid = p.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
        let ident = idents.get(&pid);
        let is_self = ident
            .and_then(|pl| pl.get("puuid").and_then(|v| v.as_str()))
            .map(|pu| pu == self_puuid)
            .unwrap_or(false);
        m.participants.push(part_from_stats(p, ident, is_self, &mode, queue_id));
    }
    Some(m)
}

/// Normalize a self-only list game (each list game carries ONLY the local player's participant)
/// into a `MatchRow` at detail 'list'. The single participant is the self player.
pub fn normalize_list(game: &Value, self_puuid: &str) -> Option<MatchRow> {
    let game_id = i(game, "gameId");
    if game_id == 0 {
        return None;
    }
    let mut m = match_header(game, "list");
    let mode = m.game_mode.clone();
    let queue_id = m.queue_id;
    // The list shape puts the self participant in `participants[0]`; its identity may be absent
    // (we know the puuid regardless - it's the account we queried).
    let self_player = game
        .get("participantIdentities")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|id| id.get("player").cloned());
    if let Some(p) = game.get("participants").and_then(|v| v.as_array()).and_then(|a| a.first()) {
        let mut row = part_from_stats(p, self_player.as_ref(), true, &mode, queue_id);
        // Ensure the self row carries our puuid even when the identity block is missing.
        if row.puuid.is_none() {
            row.puuid = Some(self_puuid.to_string());
        }
        m.participants.push(row);
    }
    Some(m)
}

/// Best-effort normalization of the `eog-stats-block`. Its shape differs from match history
/// (teams → players with a `stats` map). We extract what cleanly maps and leave the rest at
/// defaults; the later `full` upsert replaces it. Returns None if we can't even find the gameId
/// or any player rows.
pub fn normalize_eog(block: &Value, self_puuid: &str) -> Option<MatchRow> {
    // gameId lives at a few possible spots depending on patch.
    let game_id = block
        .get("gameId")
        .and_then(|v| v.as_i64())
        .or_else(|| block.pointer("/game/gameId").and_then(|v| v.as_i64()))
        .unwrap_or(0);
    if game_id == 0 {
        return None;
    }
    let mode = block
        .get("gameMode")
        .and_then(|v| v.as_str())
        .or_else(|| block.pointer("/game/gameMode").and_then(|v| v.as_str()))
        .unwrap_or_default()
        .to_string();
    let queue_id = block
        .get("queueId")
        .and_then(|v| v.as_i64())
        .or_else(|| block.pointer("/game/queueId").and_then(|v| v.as_i64()))
        .unwrap_or(0);

    let mut m = MatchRow {
        game_id,
        queue_id,
        game_mode: mode.clone(),
        game_creation_ms: block.get("gameCreationDate").and_then(|v| v.as_i64()).unwrap_or_else(store::now_ms),
        game_duration_sec: block.get("gameLength").and_then(|v| v.as_i64()).unwrap_or(0),
        game_version: block.get("gameVersion").and_then(|v| v.as_str()).map(|s| s.to_string()),
        detail: "eog".to_string(),
        raw: block.to_string(),
        participants: Vec::new(),
    };

    // Teams → players. EOG groups players under `teams[].players[]`; each player has a flat set
    // of stat fields (not always nested under `stats`). Normalize both layouts.
    let cherry = is_cherry(&mode, queue_id);
    let teams = block.get("teams").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    for team in &teams {
        let team_id = team.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0);
        let players = team.get("players").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        for pl in &players {
            m.participants.push(eog_player(pl, team_id, cherry, self_puuid));
        }
    }
    if m.participants.is_empty() {
        return None;
    }
    Some(m)
}

/// One EOG player row → PartRow. EOG puts stats either flat on the player or under `stats`; read
/// both (flat wins). Very defensive - this is provisional data replaced by the `full` upsert.
fn eog_player(pl: &Value, team_id: i64, cherry: bool, self_puuid: &str) -> PartRow {
    // A view that reads `key` from the player, falling back to a nested `stats` object.
    let stats = pl.get("stats").cloned().unwrap_or(Value::Null);
    let read = |key: &str| -> i64 {
        pl.get(key)
            .and_then(|x| x.as_i64())
            .or_else(|| stats.get(key).and_then(|x| x.as_i64()))
            .unwrap_or(0)
    };

    let puuid = pl.get("puuid").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string());
    let is_self = puuid.as_deref() == Some(self_puuid);
    let riot_id = {
        let name = pl.get("gameName").and_then(|v| v.as_str()).unwrap_or_default();
        let tag = pl.get("tagLine").and_then(|v| v.as_str()).unwrap_or_default();
        if !name.is_empty() && !tag.is_empty() {
            format!("{name}#{tag}")
        } else {
            pl.get("summonerName").and_then(|v| v.as_str()).unwrap_or_default().to_string()
        }
    };

    let mut items = Vec::with_capacity(7);
    for k in ["item0", "item1", "item2", "item3", "item4", "item5", "item6"] {
        items.push(read(k));
    }
    let mut augments = Vec::new();
    for k in ["playerAugment1", "playerAugment2", "playerAugment3", "playerAugment4", "playerAugment5", "playerAugment6"] {
        let a = read(k);
        // Same dedupe as the match-history path - repeated slot ids must not double-count.
        if a != 0 && !augments.contains(&a) {
            augments.push(a);
        }
    }

    let (subteam_id, placement, win) = if cherry {
        let placement = read("subteamPlacement");
        let sub = read("playerSubteamId");
        (
            (sub != 0).then_some(sub),
            (placement != 0).then_some(placement),
            placement >= 1 && placement <= 4,
        )
    } else {
        let w = pl
            .get("win")
            .and_then(|v| v.as_bool())
            .or_else(|| stats.get("win").and_then(|v| v.as_bool()))
            .unwrap_or(false);
        (None, None, w)
    };

    let keystone = {
        let k = read("perk0");
        (k != 0).then_some(k)
    };
    let sub_style = {
        let k = read("perkSubStyle");
        (k != 0).then_some(k)
    };

    PartRow {
        puuid,
        riot_id,
        is_self,
        champion_id: read("championId"),
        team_id,
        subteam_id,
        placement,
        win,
        kills: read("kills"),
        deaths: read("deaths"),
        assists: read("assists"),
        damage: read("totalDamageDealtToChampions"),
        damage_taken: read("totalDamageTaken"),
        healed: read("totalHeal"),
        gold: read("goldEarned"),
        cs: read("totalMinionsKilled") + read("neutralMinionsKilled"),
        level: read("champLevel"),
        items,
        augments,
        spells: vec![read("spell1Id"), read("spell2Id")],
        keystone,
        sub_style,
    }
}

/// Pull the game array out of a match-list page (`{ games: { games: [...] } }`).
fn list_games(page: &Value) -> Vec<Value> {
    page.pointer("/games/games")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// sync loop
// ---------------------------------------------------------------------------

/// ~150ms between detail fetches - the LCU is local but be polite; also keeps the UI responsive.
const DETAIL_DELAY: Duration = Duration::from_millis(150);

fn touch_last_sync() {
    LAST_SYNC_MS.store(store::now_ms(), Ordering::Relaxed);
}

fn emit(app: &AppHandle, reason: &str, owner: &str) {
    let total = store::total_games(owner);
    let _ = app.emit(
        "match-history-updated",
        serde_json::json!({ "reason": reason, "totalGames": total }),
    );
}

/// The whole sync task: discover/connect (cached), then loop head-sync + backfill + post-game.
pub async fn run(app: AppHandle) {
    let mut cached: Option<lcu::Lcu> = None;
    let mut last_phase = String::new();

    loop {
        // Wait ~2s between passes, but wake early on a force-sync request.
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(2000)) => {}
            _ = force_notify().notified() => {}
        }

        if cached.is_none() {
            cached = lcu::discover().and_then(|l| lcu::Lcu::connect(&l));
            if cached.is_none() {
                if CONNECTED.swap(false, Ordering::Relaxed) {
                    tracing::info!(target: "mh::sync", "LCU connection lost; rediscovering");
                }
                // 2s loop: throttled, or a closed client is one line every two seconds forever.
                crate::debug_every!(
                    Duration::from_secs(60),
                    target: "mh::sync",
                    "waiting for the League client (no lockfile, or it is unreadable)"
                );
                continue;
            }
            tracing::info!(target: "mh::sync", "connected to the LCU");
        }
        let conn = cached.as_ref().unwrap();

        // Resolve the active account. On failure the client likely closed - drop + rediscover.
        let summoner = match conn.current_summoner().await {
            Ok(s) if s.get("puuid").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false) => s,
            // The error string was thrown away here, which is why "sync is stuck" was
            // indistinguishable from "the client is closed".
            other => {
                match other {
                    Ok(_) => tracing::debug!(target: "mh::sync", "current-summoner has no puuid yet (not logged in?)"),
                    Err(e) => tracing::debug!(target: "mh::sync", error = %e, "current-summoner failed; reconnecting"),
                }
                cached = None;
                CONNECTED.store(false, Ordering::Relaxed);
                continue;
            }
        };
        CONNECTED.store(true, Ordering::Relaxed);
        store::upsert_account(&summoner);
        let puuid = summoner.get("puuid").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        if puuid.is_empty() {
            continue;
        }

        // Post-game fast path: trigger on the phase TRANSITION into an end-of-game state (or out
        // of InProgress) - not on the state itself, which persists while the player sits on the
        // end-of-game screen and would re-run the fast path every pass. Checked before the head
        // sync so a just-finished game surfaces fastest.
        // unwrap_or_default turns an error into "", which silently suppresses the post-game
        // fast path (the `last_phase == "InProgress"` transition can never be detected). Keep the
        // behaviour, but say so.
        let phase = match conn.gameflow_phase().await {
            Ok(p) => p,
            Err(e) => {
                tracing::debug!(target: "mh::sync", error = %e, "gameflow phase unavailable; post-game fast path may be skipped");
                String::new()
            }
        };
        let post_game = phase != last_phase
            && (matches!(phase.as_str(), "PreEndOfGame" | "EndOfGame" | "WaitingForStats")
                || last_phase == "InProgress");
        last_phase = phase.clone();

        SYNCING.store(true, Ordering::Relaxed);

        if post_game {
            post_game_fast_path(&app, conn, &puuid).await;
        }

        // Incremental head sync every pass.
        head_sync(&app, conn, &puuid).await;

        // Deep backfill once per account until exhausted.
        if !store::backfill_done(&puuid) {
            backfill(&app, conn, &puuid).await;
        }

        SYNCING.store(false, Ordering::Relaxed);
    }
}

/// Insert unknown head games as 'list', then upgrade any non-full game to full detail.
async fn head_sync(app: &AppHandle, conn: &lcu::Lcu, puuid: &str) {
    let page = match conn.match_list(puuid, 0, 24).await {
        Ok(p) => p,
        Err(e) => {
            crate::warn_every!(Duration::from_secs(60), target: "mh::sync", error = %e, "head sync: match list failed");
            return;
        }
    };
    let games = list_games(&page);
    let mut changed = false;
    for g in &games {
        let gid = i(g, "gameId");
        if gid == 0 || store::has_game(puuid, gid) {
            continue;
        }
        if let Some(m) = normalize_list(g, puuid) {
            if store::upsert_match(puuid, &m) {
                changed = true;
            }
        }
    }
    if changed {
        touch_last_sync();
        emit(app, "sync", puuid);
    }
    // Upgrade non-full games to full detail, newest first. Cap to the head window's worth so a
    // fresh incremental pass stays quick; deep gaps are the backfill's job.
    let pending: Vec<i64> = store::non_full_games(puuid).into_iter().take(25).collect();
    upgrade_details(app, conn, puuid, &pending, "sync").await;
}

/// Deep backfill: page 100-sized chunks newest-first inserting 'list' stubs until an empty/errored
/// page, then upgrade every non-full game. Resumable - inserts are idempotent, so re-running just
/// re-pages. Sets `backfill_done` when a page comes back empty/errored.
async fn backfill(app: &AppHandle, conn: &lcu::Lcu, puuid: &str) {
    let mut beg: u32 = 0;
    loop {
        let end = beg + 99;
        let page = match conn.match_list(puuid, beg, end).await {
            Ok(p) => p,
            // Deep offsets may be rejected by the service - that's the cap. An error on the very
            // FIRST page is indistinguishable from a transient LCU hiccup, so don't latch
            // backfill_done there - a later pass retries from scratch.
            Err(e) => {
                // Which branch was taken decides whether backfill ever runs again, so record it.
                if beg > 0 {
                    store::set_backfill_done(puuid, true);
                    tracing::info!(target: "mh::sync", error = %e, offset = beg, "backfill reached the service cap; done");
                } else {
                    tracing::warn!(target: "mh::sync", error = %e, "backfill failed on the FIRST page; will retry from scratch");
                }
                break;
            }
        };
        let games = list_games(&page);
        if games.is_empty() {
            store::set_backfill_done(puuid, true);
            break;
        }
        let mut changed = false;
        for g in &games {
            let gid = i(g, "gameId");
            if gid == 0 || store::has_game(puuid, gid) {
                continue;
            }
            if let Some(m) = normalize_list(g, puuid) {
                if store::upsert_match(puuid, &m) {
                    changed = true;
                }
            }
        }
        if changed {
            touch_last_sync();
        }
        beg += 100;
        // Be polite between list pages too.
        tokio::time::sleep(DETAIL_DELAY).await;
    }
    // Upgrade all non-full games to full detail, newest first, throttled emits.
    let pending = store::non_full_games(puuid);
    upgrade_details(app, conn, puuid, &pending, "backfill").await;
    emit(app, "backfill", puuid); // final emit at completion
}

/// Fetch full detail for each game_id (newest-first order as given), upsert, and emit `reason`
/// throttled to ~1 per 2s. Sequential with a ~150ms delay between requests.
async fn upgrade_details(app: &AppHandle, conn: &lcu::Lcu, puuid: &str, game_ids: &[i64], reason: &str) {
    let mut last_emit = Instant::now() - Duration::from_secs(10);
    for &gid in game_ids {
        match conn.match_detail(gid).await {
            Ok(detail) => {
                if let Some(m) = normalize_full(&detail, puuid) {
                    if store::upsert_match(puuid, &m) {
                        touch_last_sync();
                        if last_emit.elapsed() >= Duration::from_secs(2) {
                            emit(app, reason, puuid);
                            last_emit = Instant::now();
                        }
                    }
                }
            }
            // Transient - a later pass retries (the game stays non-full). Throttled because a
            // permanently failing detail endpoint would otherwise log once per game, forever.
            Err(e) => crate::debug_every!(
                Duration::from_secs(60),
                target: "mh::sync",
                error = %e,
                game_id = gid,
                "match detail failed; leaving the game at list detail"
            ),
        }
        tokio::time::sleep(DETAIL_DELAY).await;
    }
}

/// Post-game: try the eog block immediately (provisional 'eog' row + `new-match` emit), then poll
/// the list for the finished gameId, fetch full detail, and emit `finalized`.
async fn post_game_fast_path(app: &AppHandle, conn: &lcu::Lcu, puuid: &str) {
    let mut eog_game_id = 0i64;
    if let Ok(block) = conn.eog_stats_block().await {
        if let Some(m) = normalize_eog(&block, puuid) {
            eog_game_id = m.game_id;
            if store::upsert_match(puuid, &m) {
                touch_last_sync();
                emit(app, "new-match", puuid);
            }
        }
    }

    // Poll the list head every 5s (up to 10 min) for a not-yet-full game to finalize. Prefer the
    // eog gameId; otherwise take the newest game that isn't full yet.
    for _ in 0..120 {
        if let Ok(page) = conn.match_list(puuid, 0, 9).await {
            let games = list_games(&page);
            // Ensure list stubs exist so the game shows even before its detail lands.
            for g in &games {
                let gid = i(g, "gameId");
                if gid != 0 && !store::has_game(puuid, gid) {
                    if let Some(m) = normalize_list(g, puuid) {
                        let _ = store::upsert_match(puuid, &m);
                    }
                }
            }
            // Which game to finalize.
            let target = if eog_game_id != 0 {
                eog_game_id
            } else {
                store::non_full_games(puuid).first().copied().unwrap_or(0)
            };
            if target != 0 {
                if store::is_full(puuid, target) {
                    return; // a previous trigger already finalized this game
                }
                if let Ok(detail) = conn.match_detail(target).await {
                    if let Some(m) = normalize_full(&detail, puuid) {
                        if store::upsert_match(puuid, &m) {
                            touch_last_sync();
                            emit(app, "finalized", puuid);
                        }
                        return; // finalized
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
