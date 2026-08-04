//! Riot Data Dragon static data: champion id/key/slug, summoner-spell ids, and the
//! mode→map mapping. Loaded once per process (latest patch) and cached in memory.

use serde_json::Value;
use std::collections::HashMap;
use tokio::sync::OnceCell;

pub struct RiotData {
    pub version: String,
    /// data slug ("aurora", "masteryi") -> numeric champion key (e.g. 893)
    pub champ_slug_to_key: HashMap<String, i64>,
    /// numeric champion key -> data slug (for building homeserver URLs from LCU championId)
    pub champ_key_to_slug: HashMap<i64, String>,
    /// numeric champion key -> display name ("Master Yi") for rune-page / item-set titles
    pub champ_key_to_name: HashMap<i64, String>,
    /// numeric champion key -> Data Dragon internal id ("MasterYi") for icon URLs
    pub champ_key_to_internal: HashMap<i64, String>,
    /// summoner spell internal name ("SummonerFlash") -> numeric key (4)
    pub spell_name_to_key: HashMap<String, i64>,
}

impl RiotData {
    /// Data Dragon champion square-icon URL for a numeric champion key.
    pub fn champ_icon(&self, key: i64) -> Option<String> {
        self.champ_key_to_internal.get(&key).map(|id| {
            format!(
                "https://ddragon.leagueoflegends.com/cdn/{}/img/champion/{id}.png",
                self.version
            )
        })
    }

    /// Resolve a champion key from a slug, tolerant of separator differences so both our scheme
    /// ("leesin", "masteryi") and hyphenated variants the homeserver sometimes embeds
    /// ("lee-sin", "master-yi", "wukong") map to the same champion.
    pub fn resolve_champ_key(&self, slug: &str) -> Option<i64> {
        if let Some(k) = self.champ_slug_to_key.get(slug) {
            return Some(*k);
        }
        let norm = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
        let target = norm(slug);
        if target.is_empty() {
            return None;
        }
        self.champ_slug_to_key
            .iter()
            .find(|(k, _)| norm(k) == target)
            .map(|(_, v)| *v)
    }

    /// A {slug,name,id,icon} reference for a champion key (used in client-state payloads).
    pub fn champ_ref(&self, key: i64) -> Option<Value> {
        let slug = self.champ_key_to_slug.get(&key)?;
        Some(serde_json::json!({
            "slug": slug,
            "name": self.champ_key_to_name.get(&key).cloned().unwrap_or_else(|| slug.clone()),
            "id": key,
            "icon": self.champ_icon(key),
        }))
    }

    /// Every champion as {slug,name,id,icon}, sorted by display name - for the picker.
    pub fn champion_list(&self) -> Vec<Value> {
        let mut list: Vec<Value> = self
            .champ_key_to_slug
            .keys()
            .filter_map(|k| self.champ_ref(*k))
            .collect();
        list.sort_by(|a, b| {
            a.get("name").and_then(|v| v.as_str()).unwrap_or("")
                .cmp(b.get("name").and_then(|v| v.as_str()).unwrap_or(""))
        });
        list
    }
}

static DATA: OnceCell<RiotData> = OnceCell::const_new();

/// Homeserver build slug for a champion: the Data Dragon internal id, lowercased
/// (e.g. "MasterYi" -> "masteryi", "MonkeyKing" -> "monkeyking"). This is the slug the
/// homeserver uses in `/builds/<mode>/<slug>/<style>.json` and in `manifest.json`.
pub fn data_slug(internal_id: &str) -> String {
    internal_id.to_lowercase()
}

/// League gameMode (CLASSIC/ARAM/CHERRY/URF/...) -> homeserver mode segment + map id.
pub fn mode_info(game_mode: &str) -> (&'static str, i64) {
    match game_mode {
        "ARAM" => ("aram", 12),
        "CHERRY" => ("arena", 30),
        "URF" | "ARURF" => ("urf", 11),
        // ARAM Mayhem is gameMode "KIWI" internally - the ARAM variant with augments,
        // played on Howling Abyss (map 12). The homeserver's "mayhem" dataset is this mode.
        "KIWI" => ("mayhem", 12),
        _ => ("sr", 11), // CLASSIC and anything else default to Summoner's Rift
    }
}

pub async fn load() -> Result<&'static RiotData, String> {
    DATA.get_or_try_init(fetch).await
}

async fn fetch() -> Result<RiotData, String> {
    let client = reqwest::Client::new();
    let versions: Vec<String> = client
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let version = versions.into_iter().next().ok_or("no ddragon versions")?;

    let champ: Value = client
        .get(format!(
            "https://ddragon.leagueoflegends.com/cdn/{version}/data/en_US/champion.json"
        ))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let mut champ_slug_to_key = HashMap::new();
    let mut champ_key_to_slug = HashMap::new();
    let mut champ_key_to_name = HashMap::new();
    let mut champ_key_to_internal = HashMap::new();
    if let Some(data) = champ.get("data").and_then(|v| v.as_object()) {
        for (internal_id, info) in data {
            let key = info.get("key").and_then(|k| k.as_str()).and_then(|s| s.parse::<i64>().ok());
            let name = info.get("name").and_then(|n| n.as_str()).unwrap_or(internal_id);
            if let Some(key) = key {
                let slug = data_slug(internal_id);
                champ_slug_to_key.insert(slug.clone(), key);
                champ_key_to_slug.insert(key, slug);
                champ_key_to_name.insert(key, name.to_string());
                champ_key_to_internal.insert(key, internal_id.clone());
            }
        }
    }

    let spells: Value = client
        .get(format!(
            "https://ddragon.leagueoflegends.com/cdn/{version}/data/en_US/summoner.json"
        ))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let mut spell_name_to_key = HashMap::new();
    if let Some(data) = spells.get("data").and_then(|v| v.as_object()) {
        for (internal_id, info) in data {
            if let Some(key) = info.get("key").and_then(|k| k.as_str()).and_then(|s| s.parse::<i64>().ok()) {
                spell_name_to_key.insert(internal_id.clone(), key);
            }
        }
    }

    tracing::info!(
        target: "data",
        version = %version,
        champions = champ_slug_to_key.len(),
        spells = spell_name_to_key.len(),
        "loaded ddragon"
    );
    Ok(RiotData {
        version,
        champ_slug_to_key,
        champ_key_to_slug,
        champ_key_to_name,
        champ_key_to_internal,
        spell_name_to_key,
    })
}
