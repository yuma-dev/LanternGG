//! League Client Update (LCU) API connector.
//!
//! Discovers the running League client (via its lockfile, located next to the
//! `LeagueClientUx.exe` process), authenticates, and exposes the read endpoints we need
//! to drive auto-push: gameflow phase, queue/mode, and champ-select session. The client
//! uses a self-signed localhost cert, so TLS verification is disabled for 127.0.0.1.

use base64::Engine;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Lockfile {
    pub port: u16,
    pub password: String,
}

/// Locate and parse the League client lockfile. Returns None if the client isn't running.
pub fn discover() -> Option<Lockfile> {
    let path = lockfile_path()?;
    let raw = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None, // client simply isn't running
        Err(e) => {
            // Permission denied here means the client is running elevated while we are not - the
            // exact UIPI trap elevation.rs warns about, and previously invisible.
            crate::warn_every!(
                std::time::Duration::from_secs(60),
                target: "lcu",
                error = %e,
                path = %path.display(),
                "lockfile exists but cannot be read (elevated client while we are not?)"
            );
            return None;
        }
    };
    parse_lockfile(&raw)
}

fn lockfile_path() -> Option<PathBuf> {
    // Cache only the location, never credentials. Every discover() still rereads the lockfile.
    // Avoid enumerating every Windows process on each fast champion-select poll.
    static PATH: std::sync::OnceLock<std::sync::Mutex<Option<(std::time::Instant, PathBuf)>>> = std::sync::OnceLock::new();
    let cache = PATH.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(saved) = cache.lock() {
        if let Some((at, path)) = saved.as_ref() {
            if at.elapsed() < std::time::Duration::from_secs(5) && path.exists() { return Some(path.clone()); }
        }
    }
    let found = find_lockfile_path();
    if let Ok(mut saved) = cache.lock() { *saved = found.clone().map(|p| (std::time::Instant::now(), p)); }
    found
}

fn find_lockfile_path() -> Option<PathBuf> {
    // Find LeagueClientUx.exe and read the lockfile sitting in its install dir.
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for proc in sys.processes().values() {
        if proc.name().to_string_lossy().contains("LeagueClient") {
            if let Some(exe) = proc.exe() {
                if let Some(dir) = exe.parent() {
                    let lf = dir.join("lockfile");
                    if lf.exists() {
                        return Some(lf);
                    }
                }
            }
        }
    }
    // The UX can exit during a match, and an elevated LeagueClient may hide its exe path.
    // Riot's installation registry still identifies the lockfile without scanning drives.
    let program_data = std::env::var_os("ProgramData").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/ProgramData"));
    if let Ok(raw) = std::fs::read_to_string(program_data.join("Riot Games/RiotClientInstalls.json")) {
        if let Ok(installs) = serde_json::from_str::<Value>(&raw) {
            if let Some(paths) = installs["associated_client"].as_object() {
                for dir in paths.keys() {
                    let root = PathBuf::from(dir);
                    if !root.join("LeagueClient.exe").exists() { continue; }
                    let lf = root.join("lockfile");
                    if let Ok(raw) = std::fs::read_to_string(&lf) {
                        let pid = raw.split(':').nth(1).and_then(|p| p.parse::<u32>().ok());
                        if pid.and_then(|p| sys.process(sysinfo::Pid::from_u32(p)))
                            .is_some_and(|p| p.name().to_string_lossy().contains("LeagueClient")) {
                            return Some(lf);
                        }
                    }
                }
            }
        }
    }
    // Fallback: default install location.
    let default = PathBuf::from("C:/Riot Games/League of Legends/lockfile");
    default.exists().then_some(default)
}

fn parse_lockfile(raw: &str) -> Option<Lockfile> {
    // Format: LeagueClient:<pid>:<port>:<password>:<protocol>
    let parts: Vec<&str> = raw.trim().split(':').collect();
    if parts.len() < 5 {
        return None;
    }
    Some(Lockfile {
        port: parts[2].parse().ok()?,
        password: parts[3].to_string(),
    })
}

/// A connected LCU session: base URL + auth header + a TLS-relaxed HTTP client.
pub struct Lcu {
    base: String,
    auth: String,
    client: reqwest::Client,
}

impl Lcu {
    pub fn connect(lock: &Lockfile) -> Option<Self> {
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .ok()?;
        let auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("riot:{}", lock.password))
        );
        Some(Self {
            base: format!("https://127.0.0.1:{}", lock.port),
            auth,
            client,
        })
    }

    pub async fn get(&self, path: &str) -> Result<Value, String> {
        self.client
            .get(format!("{}{}", self.base, path))
            .timeout(std::time::Duration::from_secs(5))
            .header("Authorization", &self.auth)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| format!("LCU HTTP {}", e.status().map(|s| s.as_u16()).unwrap_or(0)))?
            .json::<Value>()
            .await
            .map_err(|e| e.to_string())
    }

    /// Gameflow phase: None, Lobby, Matchmaking, ReadyCheck, ChampSelect, InProgress, ...
    pub async fn gameflow_phase(&self) -> Result<String, String> {
        // This endpoint returns a bare JSON string.
        let v = self.get("/lol-gameflow/v1/gameflow-phase").await?;
        Ok(v.as_str().unwrap_or("Unknown").to_string())
    }

    /// Current game mode/queue info during/while entering a game (CLASSIC/ARAM/CHERRY/URF).
    pub async fn gameflow_session(&self) -> Result<Value, String> {
        self.get("/lol-gameflow/v1/session").await
    }

    pub async fn champ_select_session(&self) -> Result<Value, String> {
        self.get("/lol-champ-select/v1/session").await
    }

    pub async fn current_summoner(&self) -> Result<Value, String> {
        self.get("/lol-summoner/v1/current-summoner").await
    }

    /// A page of the match list for `puuid`. Response shape: `{ games: { games: [...] } }`,
    /// where each game carries ONLY the local player's participant - the per-game detail
    /// endpoint is needed for the full scoreboard. `beg`/`end` are inclusive indices
    /// (newest-first): 0..99, 100..199, … Deep offsets may be rejected by the service; the
    /// caller treats an error/empty page as the cap.
    pub async fn match_list(&self, puuid: &str, beg: u32, end: u32) -> Result<Value, String> {
        self.get(&format!(
            "/lol-match-history/v1/products/lol/{puuid}/matches?begIndex={beg}&endIndex={end}"
        ))
        .await
    }

    /// Full detail for one game: all `participants` + `participantIdentities` (puuid, gameName,
    /// tagLine). This is the canonical record we persist as `detail='full'`.
    pub async fn match_detail(&self, game_id: i64) -> Result<Value, String> {
        self.get(&format!("/lol-match-history/v1/games/{game_id}")).await
    }

    /// End-of-game stats block, available the instant a game ends (404 before). Its shape differs
    /// from match-history; normalize best-effort. Returns an error before the block exists.
    pub async fn eog_stats_block(&self) -> Result<Value, String> {
        self.get("/lol-end-of-game/v1/eog-stats-block").await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        let resp = self
            .client
            .post(format!("{}{}", self.base, path))
            .header("Authorization", &self.auth)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let v: Value = resp.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            Ok(v)
        } else {
            Err(format!("POST {path} -> {status}: {v}"))
        }
    }

    async fn put(&self, path: &str, body: Value) -> Result<(), String> {
        let resp = self
            .client
            .put(format!("{}{}", self.base, path))
            .header("Authorization", &self.auth)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let v: Value = resp.json().await.unwrap_or(Value::Null);
            Err(format!("PUT {path} -> {status}: {v}"))
        }
    }

    async fn patch(&self, path: &str, body: Value) -> Result<(), String> {
        let resp = self
            .client
            .patch(format!("{}{}", self.base, path))
            .header("Authorization", &self.auth)
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            let v: Value = resp.json().await.unwrap_or(Value::Null);
            Err(format!("PATCH {path} -> {status}: {v}"))
        }
    }

    /// Set the active summoner spells. Only valid during champ select.
    pub async fn set_summoner_spells(&self, spell1: i64, spell2: i64) -> Result<(), String> {
        self.patch(
            "/lol-champ-select/v1/session/my-selection",
            json!({ "spell1Id": spell1, "spell2Id": spell2 }),
        )
        .await
    }

    async fn delete(&self, path: &str) -> Result<(), String> {
        self.client
            .delete(format!("{}{}", self.base, path))
            .header("Authorization", &self.auth)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Replace our dedicated rune page (named `name`) with the given page and select it.
    /// Only ever deletes a page with the EXACT same name, so the user's pages are untouched.
    pub async fn push_rune_page(
        &self,
        name: &str,
        primary_style: i64,
        sub_style: i64,
        perk_ids: &[i64],
    ) -> Result<Value, String> {
        // Delete ALL of our previous pages (titled "Champ · Mode · Style"), not just the
        // same title - otherwise each champion adds a page and we hit "Max pages reached".
        // This keeps exactly one dedicated LanternGG page, renamed per champion.
        if let Ok(pages) = self.get("/lol-perks/v1/pages").await {
            if let Some(arr) = pages.as_array() {
                for p in arr {
                    let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let deletable = p.get("isDeletable").and_then(|v| v.as_bool()).unwrap_or(true);
                    if deletable && pname.matches(" · ").count() >= 2 {
                        if let Some(id) = p.get("id").and_then(|v| v.as_i64()) {
                            let _ = self.delete(&format!("/lol-perks/v1/pages/{id}")).await;
                        }
                    }
                }
            }
        }
        let body = json!({
            "name": name,
            "primaryStyleId": primary_style,
            "subStyleId": sub_style,
            "selectedPerkIds": perk_ids,
            "current": true
        });
        self.post("/lol-perks/v1/pages", body).await
    }

    /// Remove only OUR sets (titled "Champ · Mode · Style") from the LCU account store, keeping the
    /// user's own. Non-destructive on purpose.
    ///
    /// We drive item sets through the on-disk `Config` files instead (see
    /// `lib::write_disk_item_set`): the in-game shop reads those and honors `priority`/`sortrank`,
    /// which THIS endpoint silently strips - so it can never make a set auto-select or outrank a
    /// `priority:true` set another app dropped on disk. Pruning our account copy here stops the
    /// client re-syncing a stale account set back onto disk as a duplicate of the file we write.
    pub async fn clear_item_sets(&self, summoner_id: i64) -> Result<(), String> {
        let path = format!("/lol-item-sets/v1/item-sets/{summoner_id}/sets");
        // A failed read degrades to Null -> no sets found -> the `kept.len() == all.len()`
        // guard below skips the write, so nothing is clobbered. But it also means the prune
        // silently did nothing, which is worth knowing when a stale set keeps coming back.
        let existing = match self.get(&path).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(target: "lcu", error = %e, "reading existing item sets failed; skipping the prune");
                Value::Null
            }
        };
        let all = existing.get("itemSets").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let kept: Vec<Value> = all
            .iter()
            .cloned()
            .filter(|s| {
                let t = s.get("title").and_then(|t| t.as_str()).unwrap_or("");
                t.matches(" · ").count() < 2 // ours have two " · "; keep everything that isn't ours
            })
            .collect();
        if kept.len() == all.len() {
            return Ok(()); // nothing of ours to prune - skip the write
        }
        let body = json!({
            "accountId": existing.get("accountId").cloned().unwrap_or(json!(0)),
            "itemSets": kept,
            "timestamp": existing.get("timestamp").cloned().unwrap_or(json!(0))
        });
        self.put(&path, body).await
    }
}

/// The League install directory - parent of the lockfile, e.g. `D:\Riot Games\League of Legends`.
/// None when the client isn't running. The in-game item-set files live under `<dir>\Config`.
pub fn install_dir() -> Option<PathBuf> {
    lockfile_path()?.parent().map(|d| d.to_path_buf())
}
