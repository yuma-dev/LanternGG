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
    let raw = std::fs::read_to_string(&path).ok()?;
    parse_lockfile(&raw)
}

fn lockfile_path() -> Option<PathBuf> {
    // Find LeagueClientUx.exe and read the lockfile sitting in its install dir.
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    for proc in sys.processes().values() {
        if proc.name().to_string_lossy().contains("LeagueClientUx") {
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
            .header("Authorization", &self.auth)
            .send()
            .await
            .map_err(|e| e.to_string())?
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
        // same title — otherwise each champion adds a page and we hit "Max pages reached".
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

    /// Replace our item set (matched by `title`) with one built from labeled blocks, and
    /// PUT the whole collection back (the endpoint replaces all sets atomically).
    pub async fn push_item_set(
        &self,
        summoner_id: i64,
        title: &str,
        champ_ids: &[i64],
        map_ids: &[i64],
        blocks: &[(String, Vec<i64>)],
    ) -> Result<(), String> {
        let path = format!("/lol-item-sets/v1/item-sets/{summoner_id}/sets");
        let existing = self.get(&path).await.unwrap_or(Value::Null);

        // Drop ALL of our previous sets (titled "Champ · Mode · Style"), not just the same
        // title, so we never accumulate and blow past the LCU item-set size limit.
        let mut sets: Vec<Value> = existing
            .get("itemSets")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| {
                let t = s.get("title").and_then(|t| t.as_str()).unwrap_or("");
                t.matches(" · ").count() < 2 // keep only the user's own sets
            })
            .collect();

        let blocks_json: Vec<Value> = blocks
            .iter()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(label, ids)| {
                let items: Vec<Value> = ids
                    .iter()
                    .map(|id| json!({ "id": id.to_string(), "count": 1 }))
                    .collect();
                json!({ "type": label, "items": items })
            })
            .collect();

        sets.push(json!({
            "title": title,
            "type": "custom",
            "map": "any",
            "mode": "any",
            "sortrank": 0,
            "startedFrom": "blank",
            "associatedMaps": map_ids,
            "associatedChampions": champ_ids,
            "blocks": blocks_json
        }));

        let body = json!({
            "accountId": existing.get("accountId").cloned().unwrap_or(json!(0)),
            "itemSets": sets,
            "timestamp": existing.get("timestamp").cloned().unwrap_or(json!(0))
        });
        self.put(&path, body).await
    }

    /// Debug probe: replace any sets whose title starts with `prefix` with `new_sets`, keeping
    /// every other (user) set. Used to test which item-set scopings the Arena shop surfaces.
    pub async fn replace_prefixed_sets(
        &self,
        summoner_id: i64,
        prefix: &str,
        new_sets: Vec<Value>,
    ) -> Result<(), String> {
        let path = format!("/lol-item-sets/v1/item-sets/{summoner_id}/sets");
        let existing = self.get(&path).await.unwrap_or(Value::Null);
        let mut sets: Vec<Value> = existing
            .get("itemSets")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !s.get("title").and_then(|t| t.as_str()).unwrap_or("").starts_with(prefix))
            .collect();
        sets.extend(new_sets);
        let body = json!({
            "accountId": existing.get("accountId").cloned().unwrap_or(json!(0)),
            "itemSets": sets,
            "timestamp": existing.get("timestamp").cloned().unwrap_or(json!(0))
        });
        self.put(&path, body).await
    }
}
