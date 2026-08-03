//! Local match-history store (SQLite via `rusqlite`, feature `bundled`).
//!
//! One connection opened at startup, guarded by a `Mutex` in a `OnceLock`. Queries are
//! milliseconds, so short synchronous lock holds from async tasks are fine; the heavier
//! backfill writes are wrapped in transactions. Everything the frontend needs is plain SQL
//! over these tables - commands compute nothing the UI can (rates, averages).
//!
//! Every read from LCU JSON is defensive (`.get()...unwrap_or_default()`): shapes vary by
//! patch and a missing field must never panic.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::sync::{Mutex, OnceLock};

/// Arena is gameMode "CHERRY"; these are its live queue ids. The frontend's `-1700` filter
/// maps to `queue_id IN (…)` over exactly this set.
pub const ARENA_QUEUES: [i64; 3] = [1700, 1704, 1710];

static DB: OnceLock<Mutex<Connection>> = OnceLock::new();

/// Open the DB at `<app_data_dir>/matchhistory.sqlite3`, creating the dir + schema. Called once
/// in setup, before the sync task spawns.
pub fn init(app: &tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("matchhistory.sqlite3");
    let conn = Connection::open(&path).map_err(|e| e.to_string())?;
    // WAL: concurrent reads while a backfill transaction writes.
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    conn.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
    DB.set(Mutex::new(conn))
        .map_err(|_| "store already initialized".to_string())?;
    tracing::info!(target: "mh::store", path = %path.display(), "opened");
    Ok(())
}

/// Fallback when the on-disk DB can't open (unwritable data dir): an in-memory store, so the
/// registered mh_* commands stay functional (non-persistent) instead of panicking in `db()`.
pub fn init_memory() {
    // Both failures here used to be swallowed, which left the OnceLock empty and made `db()`
    // panic later with "store::init must run before any store access" - a message that points at
    // the wrong problem entirely. Say what actually happened, while it happens.
    match Connection::open_in_memory() {
        Ok(conn) => {
            if let Err(e) = conn.execute_batch(SCHEMA) {
                tracing::error!(target: "mh::store", error = %e, "in-memory schema creation failed");
            }
            if DB.set(Mutex::new(conn)).is_err() {
                tracing::warn!(target: "mh::store", "in-memory fallback skipped: a store is already open");
            } else {
                tracing::warn!(target: "mh::store", "using a NON-PERSISTENT in-memory store; match history will not survive a restart");
            }
        }
        Err(e) => tracing::error!(
            target: "mh::store",
            error = %e,
            "in-memory fallback FAILED - every mh_* command will panic on first use"
        ),
    }
}

/// The open connection, or a last-resort in-memory one.
///
/// This used to be `DB.get().expect("store::init must run before any store access")`, and that
/// expect aborted the app in the field: Windows pumps the message queue inside
/// `ShellExecuteW`, so a webview IPC call reached an mh_* command before `setup` had opened the
/// store, and the unwind crossed a Win32 window proc. Ordering in `lib.rs::run` is the real fix;
/// this makes the failure mode "one degraded run, loudly logged" instead of "the app dies".
fn db() -> &'static Mutex<Connection> {
    DB.get_or_init(|| {
        tracing::error!(
            target: "mh::store",
            "store accessed BEFORE store::init - falling back to a non-persistent in-memory \
             store for this run. This is an ordering bug in setup, not a user problem."
        );
        // `open_in_memory` allocates a page cache and nothing else; if it fails the process is
        // out of memory and there is no meaningful recovery left.
        let conn = Connection::open_in_memory().expect("sqlite in-memory connection");
        if let Err(e) = conn.execute_batch(SCHEMA) {
            tracing::error!(target: "mh::store", error = %e, "emergency in-memory schema failed");
        }
        Mutex::new(conn)
    })
}

/// Row counts per table, for the diagnostics export. Counts answer "did sync ever run, and did
/// it find anything?" without shipping the user's match database.
///
/// Returns an `initialized: false` marker rather than panicking if the store never opened - this
/// runs on the export path, which must work even when the thing it is diagnosing is broken.
pub fn counts() -> serde_json::Value {
    let Some(db) = DB.get() else {
        return serde_json::json!({ "initialized": false });
    };
    let Ok(conn) = db.lock() else {
        return serde_json::json!({ "initialized": true, "error": "connection mutex poisoned" });
    };
    let mut out = serde_json::Map::new();
    out.insert("initialized".into(), true.into());
    for table in ["accounts", "matches", "participants", "meta"] {
        let n: Result<i64, _> =
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0));
        match n {
            Ok(n) => out.insert(table.into(), n.into()),
            Err(e) => out.insert(table.into(), serde_json::Value::String(e.to_string())),
        };
    }
    serde_json::Value::Object(out)
}

/// Degrade a failed read to an empty result, but say so first.
///
/// Every read query in this file ends in `unwrap_or_default()`, which turns a SQL error into an
/// empty result set - so a corrupt database, a locked file, or a schema mismatch renders in the
/// UI as "you have no matches", identical to a brand new account. The fallback is right (the
/// profile must not crash), the silence was not.
fn sql_empty<T: Default>(what: &str, e: rusqlite::Error) -> T {
    tracing::error!(
        target: "mh::store",
        error = %e,
        query = what,
        "read FAILED; degrading to an empty result - the UI will look like there is no data"
    );
    T::default()
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS accounts (
  puuid TEXT PRIMARY KEY,
  riot_id TEXT NOT NULL DEFAULT '',
  profile_icon_id INTEGER,
  summoner_level INTEGER,
  last_seen_ms INTEGER NOT NULL DEFAULT 0,
  backfill_done INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS matches (
  game_id INTEGER NOT NULL,
  puuid TEXT NOT NULL,
  queue_id INTEGER NOT NULL DEFAULT 0,
  game_mode TEXT NOT NULL DEFAULT '',
  game_creation_ms INTEGER NOT NULL DEFAULT 0,
  game_duration_sec INTEGER NOT NULL DEFAULT 0,
  game_version TEXT,
  detail TEXT NOT NULL DEFAULT 'list',
  raw TEXT NOT NULL,
  PRIMARY KEY (game_id, puuid)
);
CREATE INDEX IF NOT EXISTS idx_matches_acct_time ON matches(puuid, game_creation_ms DESC);
CREATE TABLE IF NOT EXISTS participants (
  id INTEGER PRIMARY KEY,
  game_id INTEGER NOT NULL,
  owner_puuid TEXT NOT NULL,
  puuid TEXT,
  riot_id TEXT NOT NULL DEFAULT '',
  is_self INTEGER NOT NULL DEFAULT 0,
  champion_id INTEGER NOT NULL DEFAULT 0,
  team_id INTEGER NOT NULL DEFAULT 0,
  subteam_id INTEGER,
  placement INTEGER,
  win INTEGER NOT NULL DEFAULT 0,
  kills INTEGER NOT NULL DEFAULT 0, deaths INTEGER NOT NULL DEFAULT 0, assists INTEGER NOT NULL DEFAULT 0,
  damage INTEGER NOT NULL DEFAULT 0, damage_taken INTEGER NOT NULL DEFAULT 0, healed INTEGER NOT NULL DEFAULT 0,
  gold INTEGER NOT NULL DEFAULT 0, cs INTEGER NOT NULL DEFAULT 0, level INTEGER NOT NULL DEFAULT 0,
  items TEXT NOT NULL DEFAULT '[]',
  augments TEXT NOT NULL DEFAULT '[]',
  spells TEXT NOT NULL DEFAULT '[]',
  keystone INTEGER, sub_style INTEGER
);
CREATE INDEX IF NOT EXISTS idx_part_owner ON participants(owner_puuid, game_id);
CREATE INDEX IF NOT EXISTS idx_part_teammate ON participants(owner_puuid, puuid);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"#;

// ---------------------------------------------------------------------------
// meta helpers
// ---------------------------------------------------------------------------

pub fn meta_get(key: &str) -> Option<String> {
    let c = db().lock().ok()?;
    c.query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

pub fn meta_set(key: &str, value: &str) {
    if let Ok(c) = db().lock() {
        let _ = c.execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, value],
        );
    }
}

pub fn active_puuid() -> Option<String> {
    meta_get("active_puuid")
}

// ---------------------------------------------------------------------------
// accounts
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhAccount {
    pub puuid: String,
    pub riot_id: String,
    pub profile_icon_id: Option<i64>,
    pub summoner_level: Option<i64>,
}

/// Upsert the account from a current-summoner payload and mark it the active account.
pub fn upsert_account(summoner: &Value) {
    let puuid = summoner.get("puuid").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if puuid.is_empty() {
        return;
    }
    let name = summoner.get("gameName").and_then(|v| v.as_str()).unwrap_or_default();
    let tag = summoner.get("tagLine").and_then(|v| v.as_str()).unwrap_or_default();
    let riot_id = if !name.is_empty() && !tag.is_empty() {
        format!("{name}#{tag}")
    } else {
        summoner.get("displayName").and_then(|v| v.as_str()).unwrap_or_default().to_string()
    };
    let icon = summoner.get("profileIconId").and_then(|v| v.as_i64());
    let level = summoner.get("summonerLevel").and_then(|v| v.as_i64());
    let now = now_ms();
    if let Ok(c) = db().lock() {
        // Don't clobber a non-empty riot_id with an empty one (partial payloads happen).
        let _ = c.execute(
            "INSERT INTO accounts(puuid,riot_id,profile_icon_id,summoner_level,last_seen_ms)
             VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(puuid) DO UPDATE SET
               riot_id=CASE WHEN ?2<>'' THEN ?2 ELSE riot_id END,
               profile_icon_id=COALESCE(?3,profile_icon_id),
               summoner_level=COALESCE(?4,summoner_level),
               last_seen_ms=?5",
            params![puuid, riot_id, icon, level, now],
        );
    }
    meta_set("active_puuid", &puuid);
}

pub fn account(puuid: &str) -> Option<MhAccount> {
    let c = db().lock().ok()?;
    c.query_row(
        "SELECT puuid,riot_id,profile_icon_id,summoner_level FROM accounts WHERE puuid=?1",
        params![puuid],
        |r| {
            Ok(MhAccount {
                puuid: r.get(0)?,
                riot_id: r.get(1)?,
                profile_icon_id: r.get(2)?,
                summoner_level: r.get(3)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

pub fn backfill_done(puuid: &str) -> bool {
    db()
        .lock()
        .ok()
        .and_then(|c| {
            c.query_row("SELECT backfill_done FROM accounts WHERE puuid=?1", params![puuid], |r| {
                r.get::<_, i64>(0)
            })
            .optional()
            .ok()
            .flatten()
        })
        .map(|v| v != 0)
        .unwrap_or(false)
}

pub fn set_backfill_done(puuid: &str, done: bool) {
    if let Ok(c) = db().lock() {
        let _ = c.execute(
            "UPDATE accounts SET backfill_done=?2 WHERE puuid=?1",
            params![puuid, done as i64],
        );
    }
}

// ---------------------------------------------------------------------------
// match write path
// ---------------------------------------------------------------------------

/// One normalized participant row (a single game's player line).
#[derive(Clone, Default)]
pub struct PartRow {
    pub puuid: Option<String>,
    pub riot_id: String,
    pub is_self: bool,
    pub champion_id: i64,
    pub team_id: i64,
    pub subteam_id: Option<i64>,
    pub placement: Option<i64>,
    pub win: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub damage: i64,
    pub damage_taken: i64,
    pub healed: i64,
    pub gold: i64,
    pub cs: i64,
    pub level: i64,
    pub items: Vec<i64>,
    pub augments: Vec<i64>,
    pub spells: Vec<i64>,
    pub keystone: Option<i64>,
    pub sub_style: Option<i64>,
}

/// A normalized match ready to persist: the `matches` row fields + all participant rows.
#[derive(Clone, Default)]
pub struct MatchRow {
    pub game_id: i64,
    pub queue_id: i64,
    pub game_mode: String,
    pub game_creation_ms: i64,
    pub game_duration_sec: i64,
    pub game_version: Option<String>,
    pub detail: String, // 'list' | 'eog' | 'full'
    pub raw: String,
    pub participants: Vec<PartRow>,
}

fn detail_rank(d: &str) -> i32 {
    match d {
        "full" => 3,
        "eog" => 2,
        _ => 1, // 'list'
    }
}

/// Upsert a normalized match for `owner`. Never downgrades detail: a stored `full` is left
/// untouched by an incoming `list`/`eog`; an incoming record of equal-or-higher rank rewrites
/// the row and (delete+reinsert) all participant rows, in one transaction. Returns true when
/// the DB actually changed (so the caller can decide whether to emit).
pub fn upsert_match(owner: &str, m: &MatchRow) -> bool {
    let mut c = match db().lock() {
        Ok(c) => c,
        Err(_) => return false,
    };
    let existing: Option<String> = c
        .query_row(
            "SELECT detail FROM matches WHERE game_id=?1 AND puuid=?2",
            params![m.game_id, owner],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if let Some(ref cur) = existing {
        if detail_rank(&m.detail) < detail_rank(cur) {
            return false; // never downgrade
        }
    }
    let tx = match c.transaction() {
        Ok(t) => t,
        Err(_) => return false,
    };
    let ok = (|| -> rusqlite::Result<()> {
        tx.execute(
            "INSERT INTO matches(game_id,puuid,queue_id,game_mode,game_creation_ms,game_duration_sec,game_version,detail,raw)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(game_id,puuid) DO UPDATE SET
               queue_id=?3, game_mode=?4, game_creation_ms=?5, game_duration_sec=?6,
               game_version=?7, detail=?8, raw=?9",
            params![
                m.game_id, owner, m.queue_id, m.game_mode, m.game_creation_ms,
                m.game_duration_sec, m.game_version, m.detail, m.raw
            ],
        )?;
        // Delete + reinsert every participant row for this game (rows have no stable id across
        // sources; this keeps them consistent with whatever record we just wrote).
        tx.execute(
            "DELETE FROM participants WHERE game_id=?1 AND owner_puuid=?2",
            params![m.game_id, owner],
        )?;
        for p in &m.participants {
            tx.execute(
                "INSERT INTO participants(
                    game_id,owner_puuid,puuid,riot_id,is_self,champion_id,team_id,subteam_id,placement,win,
                    kills,deaths,assists,damage,damage_taken,healed,gold,cs,level,items,augments,spells,keystone,sub_style)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
                params![
                    m.game_id, owner, p.puuid, p.riot_id, p.is_self as i64, p.champion_id, p.team_id,
                    p.subteam_id, p.placement, p.win as i64,
                    p.kills, p.deaths, p.assists, p.damage, p.damage_taken, p.healed, p.gold, p.cs, p.level,
                    serde_json::to_string(&p.items).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&p.augments).unwrap_or_else(|_| "[]".into()),
                    serde_json::to_string(&p.spells).unwrap_or_else(|_| "[]".into()),
                    p.keystone, p.sub_style
                ],
            )?;
        }
        Ok(())
    })();
    if ok.is_ok() && tx.commit().is_ok() {
        true
    } else {
        false
    }
}

/// game_ids for `owner` whose detail is not yet 'full', newest-first - the backfill/head-sync
/// upgrade list.
pub fn non_full_games(owner: &str) -> Vec<i64> {
    let c = match db().lock() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let mut stmt = match c.prepare(
        "SELECT game_id FROM matches WHERE puuid=?1 AND detail<>'full' ORDER BY game_creation_ms DESC",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt
        .query_map(params![owner], |r| r.get::<_, i64>(0))
        .map(|it| it.filter_map(|x| x.ok()).collect::<Vec<_>>())
        .unwrap_or_else(|e| sql_empty("non_full_games", e));
    rows
}

/// True when we already hold a row for this game (any detail) - lets the head sync skip
/// re-inserting a 'list' stub over an existing record.
pub fn has_game(owner: &str, game_id: i64) -> bool {
    db()
        .lock()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT 1 FROM matches WHERE game_id=?1 AND puuid=?2",
                params![game_id, owner],
                |_| Ok(()),
            )
            .optional()
            .ok()
        })
        .flatten()
        .is_some()
}

/// True when this game is already stored at detail 'full' - lets the post-game fast path skip
/// re-finalizing (and re-emitting) a game a previous trigger already completed.
pub fn is_full(owner: &str, game_id: i64) -> bool {
    db()
        .lock()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT 1 FROM matches WHERE game_id=?1 AND puuid=?2 AND detail='full'",
                params![game_id, owner],
                |_| Ok(()),
            )
            .optional()
            .ok()
        })
        .flatten()
        .is_some()
}

pub fn total_games(owner: &str) -> i64 {
    db()
        .lock()
        .ok()
        .and_then(|c| {
            c.query_row("SELECT COUNT(*) FROM matches WHERE puuid=?1", params![owner], |r| r.get(0))
                .ok()
        })
        .unwrap_or(0)
}

pub fn full_games(owner: &str) -> i64 {
    db()
        .lock()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM matches WHERE puuid=?1 AND detail='full'",
                params![owner],
                |r| r.get(0),
            )
            .ok()
        })
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// query path (the commands)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhParticipant {
    pub puuid: Option<String>,
    pub riot_id: String,
    pub champion_id: i64,
    pub team_id: i64,
    pub subteam_id: Option<i64>,
    pub placement: Option<i64>,
    pub win: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub damage: i64,
    pub damage_taken: i64,
    pub healed: i64,
    pub gold: i64,
    pub cs: i64,
    pub level: i64,
    pub items: Vec<i64>,
    pub augments: Vec<i64>,
    pub spells: Vec<i64>,
    pub keystone: Option<i64>,
    pub sub_style: Option<i64>,
    pub is_self: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhMatch {
    pub game_id: i64,
    pub queue_id: i64,
    pub mode: String,
    pub game_creation_ms: i64,
    pub game_duration_sec: i64,
    pub game_version: Option<String>,
    pub detail: String,
    pub me: MhParticipant,
    pub participants: Vec<MhParticipant>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhPage {
    pub total: i64,
    pub matches: Vec<MhMatch>,
}

fn parse_ids(s: &str) -> Vec<i64> {
    serde_json::from_str::<Vec<i64>>(s).unwrap_or_default()
}

fn row_to_participant(r: &rusqlite::Row) -> rusqlite::Result<MhParticipant> {
    let items: String = r.get("items")?;
    let augments: String = r.get("augments")?;
    let spells: String = r.get("spells")?;
    Ok(MhParticipant {
        puuid: r.get("puuid")?,
        riot_id: r.get("riot_id")?,
        champion_id: r.get("champion_id")?,
        team_id: r.get("team_id")?,
        subteam_id: r.get("subteam_id")?,
        placement: r.get("placement")?,
        win: r.get::<_, i64>("win")? != 0,
        kills: r.get("kills")?,
        deaths: r.get("deaths")?,
        assists: r.get("assists")?,
        damage: r.get("damage")?,
        damage_taken: r.get("damage_taken")?,
        healed: r.get("healed")?,
        gold: r.get("gold")?,
        cs: r.get("cs")?,
        level: r.get("level")?,
        items: parse_ids(&items),
        augments: parse_ids(&augments),
        spells: parse_ids(&spells),
        keystone: r.get("keystone")?,
        sub_style: r.get("sub_style")?,
        is_self: r.get::<_, i64>("is_self")? != 0,
    })
}

const PART_COLS: &str = "puuid,riot_id,champion_id,team_id,subteam_id,placement,win,kills,deaths,\
assists,damage,damage_taken,healed,gold,cs,level,items,augments,spells,keystone,sub_style,is_self";

/// A page of matches for `owner`, newest first. `queue_id` filter: None = all;
/// -1700 = arena variants; else an exact match.
pub fn matches(owner: &str, offset: i64, limit: i64, queue_id: Option<i64>) -> MhPage {
    let c = match db().lock() {
        Ok(c) => c,
        Err(_) => return MhPage { total: 0, matches: Vec::new() },
    };

    // Build the queue filter once, shared by count + page.
    let (where_q, arena) = match queue_id {
        None => (String::new(), false),
        Some(-1700) => (" AND queue_id IN (1700,1704,1710)".to_string(), false),
        Some(q) => (format!(" AND queue_id={q}"), false),
    };
    let _ = arena;

    let total: i64 = c
        .query_row(
            &format!("SELECT COUNT(*) FROM matches WHERE puuid=?1{where_q}"),
            params![owner],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let sql = format!(
        "SELECT game_id,queue_id,game_mode,game_creation_ms,game_duration_sec,game_version,detail
         FROM matches WHERE puuid=?1{where_q}
         ORDER BY game_creation_ms DESC LIMIT ?2 OFFSET ?3"
    );
    let mut stmt = match c.prepare(&sql) {
        Ok(s) => s,
        Err(_) => return MhPage { total, matches: Vec::new() },
    };
    let heads = stmt
        .query_map(params![owner, limit, offset], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
            ))
        })
        .map(|it| it.filter_map(|x| x.ok()).collect::<Vec<_>>())
        .unwrap_or_else(|e| sql_empty("matches_page_heads", e));

    let mut out = Vec::with_capacity(heads.len());
    for (game_id, queue_id, mode, created, dur, ver, detail) in heads {
        let mut pstmt = match c.prepare(&format!(
            "SELECT {PART_COLS} FROM participants WHERE game_id=?1 AND owner_puuid=?2 ORDER BY id"
        )) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let parts: Vec<MhParticipant> = pstmt
            .query_map(params![game_id, owner], row_to_participant)
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_else(|e| sql_empty("matches_page_participants", e));
        // `me` = the self row; fall back to the first participant so `me` is never absent.
        let me = parts
            .iter()
            .position(|p| p.is_self)
            .and_then(|i| clone_participant(parts.get(i)))
            .or_else(|| clone_participant(parts.first()))
            .unwrap_or_else(empty_participant);
        out.push(MhMatch {
            game_id,
            queue_id,
            mode,
            game_creation_ms: created,
            game_duration_sec: dur,
            game_version: ver,
            detail,
            me,
            participants: parts,
        });
    }
    MhPage { total, matches: out }
}

fn clone_participant(p: Option<&MhParticipant>) -> Option<MhParticipant> {
    p.map(|p| MhParticipant {
        puuid: p.puuid.clone(),
        riot_id: p.riot_id.clone(),
        champion_id: p.champion_id,
        team_id: p.team_id,
        subteam_id: p.subteam_id,
        placement: p.placement,
        win: p.win,
        kills: p.kills,
        deaths: p.deaths,
        assists: p.assists,
        damage: p.damage,
        damage_taken: p.damage_taken,
        healed: p.healed,
        gold: p.gold,
        cs: p.cs,
        level: p.level,
        items: p.items.clone(),
        augments: p.augments.clone(),
        spells: p.spells.clone(),
        keystone: p.keystone,
        sub_style: p.sub_style,
        is_self: p.is_self,
    })
}

fn empty_participant() -> MhParticipant {
    MhParticipant {
        puuid: None,
        riot_id: String::new(),
        champion_id: 0,
        team_id: 0,
        subteam_id: None,
        placement: None,
        win: false,
        kills: 0,
        deaths: 0,
        assists: 0,
        damage: 0,
        damage_taken: 0,
        healed: 0,
        gold: 0,
        cs: 0,
        level: 0,
        items: Vec::new(),
        augments: Vec::new(),
        spells: Vec::new(),
        keystone: None,
        sub_style: None,
        is_self: false,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhTeammate {
    pub puuid: String,
    pub riot_id: String,
    pub games: i64,
    pub wins: i64,
    pub last_played_ms: i64,
    pub champion_ids: Vec<i64>,
}

/// Players who shared the self player's team (classic/ARAM: `team_id`; arena: `subteam_id`) in
/// `full` matches, aggregated. Excludes self, keeps only ≥ 2 shared games, ordered by games desc
/// then last played desc.
pub fn teammates(owner: &str, limit: i64) -> Vec<MhTeammate> {
    let c = match db().lock() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    // A teammate row shares (game, side) with the self row of the same game. "Side" is subteam
    // for CHERRY, else team. Only 'full' matches have the full roster to join on.
    let sql = "
        SELECT t.puuid, t.riot_id, COUNT(*) AS games,
               SUM(CASE WHEN t.win<>0 THEN 1 ELSE 0 END) AS wins,
               MAX(mt.game_creation_ms) AS last_ms
        FROM participants t
        JOIN participants s
          ON s.game_id=t.game_id AND s.owner_puuid=t.owner_puuid AND s.is_self=1
        JOIN matches mt
          ON mt.game_id=t.game_id AND mt.puuid=t.owner_puuid AND mt.detail='full'
        WHERE t.owner_puuid=?1
          AND t.is_self=0
          AND t.puuid IS NOT NULL AND t.puuid<>''
          AND (
                (mt.game_mode='CHERRY' AND t.subteam_id IS NOT NULL AND t.subteam_id=s.subteam_id)
             OR (mt.game_mode<>'CHERRY' AND t.team_id=s.team_id)
              )
        GROUP BY t.puuid
        HAVING games >= 2
        ORDER BY games DESC, last_ms DESC
        LIMIT ?2";
    let mut stmt = match c.prepare(sql) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let base = stmt
        .query_map(params![owner, limit], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })
        .map(|it| it.filter_map(|x| x.ok()).collect::<Vec<_>>())
        .unwrap_or_else(|e| sql_empty("teammates", e));

    let mut out = Vec::with_capacity(base.len());
    for (puuid, riot_id, games, wins, last_ms) in base {
        // Their most recent champions with us, newest first, up to 3 distinct.
        let mut cstmt = match c.prepare(
            "SELECT p.champion_id FROM participants p
             JOIN matches m ON m.game_id=p.game_id AND m.puuid=p.owner_puuid
             WHERE p.owner_puuid=?1 AND p.puuid=?2
             ORDER BY m.game_creation_ms DESC",
        ) {
            Ok(s) => s,
            Err(_) => {
                out.push(MhTeammate { puuid, riot_id, games, wins, last_played_ms: last_ms, champion_ids: Vec::new() });
                continue;
            }
        };
        let mut seen = Vec::new();
        if let Ok(rows) = cstmt.query_map(params![owner, puuid], |r| r.get::<_, i64>(0)) {
            for id in rows.flatten() {
                if !seen.contains(&id) {
                    seen.push(id);
                    if seen.len() >= 3 {
                        break;
                    }
                }
            }
        }
        out.push(MhTeammate { puuid, riot_id, games, wins, last_played_ms: last_ms, champion_ids: seen });
    }
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhAugmentStat {
    pub augment_id: i64,
    pub games: i64,
    pub wins: i64,
    pub top1: i64,
    pub placement_sum: i64,
}

/// Per-augment aggregates over the self player's arena games. One row per (augment, game): a
/// game contributes to each of its non-empty augments.
pub fn augment_stats(owner: &str) -> Vec<MhAugmentStat> {
    let c = match db().lock() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    // Pull the self arena rows (augments JSON + placement), fold in Rust - augments is a JSON
    // array, cheaper to expand here than with SQLite JSON functions across patches.
    let mut stmt = match c.prepare(
        "SELECT p.augments, p.placement, p.win
         FROM participants p
         JOIN matches m ON m.game_id=p.game_id AND m.puuid=p.owner_puuid
         WHERE p.owner_puuid=?1 AND p.is_self=1 AND m.game_mode='CHERRY'",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt
        .query_map(params![owner], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?))
        })
        .map(|it| it.filter_map(|x| x.ok()).collect::<Vec<_>>())
        .unwrap_or_else(|e| sql_empty("augment_stats", e));

    use std::collections::HashMap;
    let mut agg: HashMap<i64, MhAugmentStat> = HashMap::new();
    for (aug_json, placement, win) in rows {
        let place = placement.unwrap_or(0);
        // Dedupe within the game: rows written before normalization deduped repeated
        // playerAugment slot ids may still carry duplicates, and one game must count once.
        let mut seen = Vec::new();
        for id in parse_ids(&aug_json) {
            if id == 0 || seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let e = agg.entry(id).or_insert(MhAugmentStat {
                augment_id: id,
                games: 0,
                wins: 0,
                top1: 0,
                placement_sum: 0,
            });
            e.games += 1;
            if win != 0 {
                e.wins += 1;
            }
            if place == 1 {
                e.top1 += 1;
            }
            e.placement_sum += place;
        }
    }
    let mut out: Vec<_> = agg.into_values().collect();
    out.sort_by(|a, b| b.games.cmp(&a.games));
    out
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhChampStat {
    pub champion_id: i64,
    pub games: i64,
    pub wins: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub placement_sum: i64,
    pub arena_games: i64,
}

/// Per-champion aggregates for the self player, optionally filtered by queue (same -1700 arena
/// convention). Arena placement only contributes from CHERRY games.
pub fn champion_stats(owner: &str, queue_id: Option<i64>) -> Vec<MhChampStat> {
    let c = match db().lock() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let where_q = match queue_id {
        None => String::new(),
        Some(-1700) => " AND m.queue_id IN (1700,1704,1710)".to_string(),
        Some(q) => format!(" AND m.queue_id={q}"),
    };
    let sql = format!(
        "SELECT p.champion_id,
                COUNT(*) AS games,
                SUM(CASE WHEN p.win<>0 THEN 1 ELSE 0 END) AS wins,
                SUM(p.kills), SUM(p.deaths), SUM(p.assists),
                SUM(CASE WHEN m.game_mode='CHERRY' THEN COALESCE(p.placement,0) ELSE 0 END) AS place_sum,
                SUM(CASE WHEN m.game_mode='CHERRY' THEN 1 ELSE 0 END) AS arena_games
         FROM participants p
         JOIN matches m ON m.game_id=p.game_id AND m.puuid=p.owner_puuid
         WHERE p.owner_puuid=?1 AND p.is_self=1{where_q}
         GROUP BY p.champion_id
         ORDER BY games DESC"
    );
    let mut stmt = match c.prepare(&sql) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    stmt.query_map(params![owner], |r| {
        Ok(MhChampStat {
            champion_id: r.get(0)?,
            games: r.get(1)?,
            wins: r.get(2)?,
            kills: r.get(3)?,
            deaths: r.get(4)?,
            assists: r.get(5)?,
            placement_sum: r.get(6)?,
            arena_games: r.get(7)?,
        })
    })
    .map(|it| it.filter_map(|x| x.ok()).collect())
    .unwrap_or_else(|e| sql_empty("champion_stats", e))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhWinCount {
    pub games: i64,
    pub wins: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhArenaSummary {
    pub games: i64,
    pub top1: i64,
    pub top4: i64,
    pub placement_sum: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MhSummary {
    pub games: i64,
    pub wins: i64,
    pub last20: MhWinCount,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub arena: MhArenaSummary,
    pub top_champions: Vec<MhChampStat>,
}

pub fn summary(owner: &str) -> MhSummary {
    let c = match db().lock() {
        Ok(c) => c,
        Err(_) => {
            return MhSummary {
                games: 0,
                wins: 0,
                last20: MhWinCount { games: 0, wins: 0 },
                kills: 0,
                deaths: 0,
                assists: 0,
                arena: MhArenaSummary { games: 0, top1: 0, top4: 0, placement_sum: 0 },
                top_champions: Vec::new(),
            }
        }
    };

    let overall = c
        .query_row(
            "SELECT COUNT(*),
                    SUM(CASE WHEN p.win<>0 THEN 1 ELSE 0 END),
                    SUM(p.kills), SUM(p.deaths), SUM(p.assists)
             FROM participants p WHERE p.owner_puuid=?1 AND p.is_self=1",
            params![owner],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                ))
            },
        )
        .unwrap_or((0, 0, 0, 0, 0));

    // Last 20 by recency.
    let last20 = c
        .query_row(
            "SELECT COUNT(*), SUM(CASE WHEN win<>0 THEN 1 ELSE 0 END) FROM (
                SELECT p.win FROM participants p
                JOIN matches m ON m.game_id=p.game_id AND m.puuid=p.owner_puuid
                WHERE p.owner_puuid=?1 AND p.is_self=1
                ORDER BY m.game_creation_ms DESC LIMIT 20)",
            params![owner],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0))),
        )
        .unwrap_or((0, 0));

    let arena = c
        .query_row(
            "SELECT COUNT(*),
                    SUM(CASE WHEN p.placement=1 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN p.placement<=4 AND p.placement>=1 THEN 1 ELSE 0 END),
                    SUM(COALESCE(p.placement,0))
             FROM participants p
             JOIN matches m ON m.game_id=p.game_id AND m.puuid=p.owner_puuid
             WHERE p.owner_puuid=?1 AND p.is_self=1 AND m.game_mode='CHERRY'",
            params![owner],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                ))
            },
        )
        .unwrap_or((0, 0, 0, 0));

    drop(c); // champion_stats re-locks
    let mut top = champion_stats(owner, None);
    top.truncate(5);

    MhSummary {
        games: overall.0,
        wins: overall.1,
        last20: MhWinCount { games: last20.0, wins: last20.1 },
        kills: overall.2,
        deaths: overall.3,
        assists: overall.4,
        arena: MhArenaSummary {
            games: arena.0,
            top1: arena.1,
            top4: arena.2,
            placement_sum: arena.3,
        },
        top_champions: top,
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
