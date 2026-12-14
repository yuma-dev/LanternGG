//! Session-scoped roster discovery and EUW SGP history. Credentials never cross IPC.
use crate::lcu::{self, Lcu};
use serde_json::{json, Value};
use tauri::Emitter;

fn display_snapshot() -> &'static Mutex<Option<Value>> {
    static SNAPSHOT: OnceLock<Mutex<Option<Value>>> = OnceLock::new();
    SNAPSHOT.get_or_init(|| Mutex::new(None))
}
#[tauri::command]
pub fn publish_player_cards(window: tauri::Window, app: tauri::AppHandle, data: Value) -> Result<(), String> {
    if window.label() != "main" { return Err("Only the main window publishes player cards".into()); }
    if data.to_string().len() > 2_000_000 { return Err("Player card snapshot too large".into()); }
    let mut saved = display_snapshot().lock().map_err(|_| "Snapshot unavailable")?;
    let revision = saved.as_ref().and_then(|s| s["revision"].as_u64()).unwrap_or(0) + 1;
    let snapshot = json!({"revision": revision, "data": data});
    *saved = Some(snapshot.clone());
    app.emit_to("overlay", "player-cards-state", snapshot).map_err(|e| e.to_string())
}
#[tauri::command]
pub fn get_player_cards_snapshot() -> Option<Value> {
    display_snapshot().lock().ok().and_then(|s| s.clone())
}
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Default)]
struct Session {
    scope: String,
    identities: HashMap<String, Value>,
    pages: HashMap<String, (Instant, Value)>,
    visible: HashSet<String>,
    phase: String,
    cooldown: Option<Instant>,
}
fn session() -> &'static Mutex<Session> {
    static SESSION: OnceLock<Mutex<Session>> = OnceLock::new();
    SESSION.get_or_init(|| Mutex::new(Session::default()))
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s != "00000000-0000-0000-0000-000000000000"
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn riot_id(v: &Value) -> Option<String> {
    let name = v["gameName"].as_str().or(v["riotIdGameName"].as_str())?;
    let tag = v["tagLine"].as_str().or(v["riotIdTagline"].as_str())?;
    (!name.is_empty() && !tag.is_empty()).then(|| format!("{name}#{tag}"))
}
async fn connection() -> Result<(Lcu, u16), String> {
    let lock = tokio::task::spawn_blocking(lcu::discover)
        .await
        .map_err(|_| "Client discovery failed")?
        .ok_or("League client is closed")?;
    Ok((
        Lcu::connect(&lock).ok_or("Cannot connect to League client")?,
        lock.port,
    ))
}
fn platform(region: &str) -> Option<&'static str> {
    match region.to_ascii_uppercase().as_str() {
        "EUW" | "EUW1" => Some("euw1"),
        "EUNE" | "EUN1" => Some("eun1"),
        "NA" | "NA1" => Some("na1"),
        "KR" => Some("kr"),
        "JP" | "JP1" => Some("jp1"),
        "BR" | "BR1" => Some("br1"),
        "LAN" | "LA1" => Some("la1"),
        "LAS" | "LA2" => Some("la2"),
        "OCE" | "OC1" => Some("oc1"),
        "TR" | "TR1" => Some("tr1"),
        "RU" => Some("ru"),
        "SG" | "SG2" => Some("sg2"),
        "TW" | "TW2" => Some("tw2"),
        "VN" | "VN2" => Some("vn2"),
        "ME" | "ME1" => Some("me1"),
        _ => None,
    }
}

#[tauri::command]
pub async fn player_roster() -> Result<Value, String> {
    let (conn, port) = match connection().await {
        Ok(c) => c,
        Err(_) => {
            *session().lock().map_err(|_| "Session unavailable")? = Session::default();
            return Ok(json!({"scope":"", "platform":null, "phase":"None", "players":[]}));
        }
    };
    let (own, region, phase) = tokio::try_join!(conn.current_summoner(), conn.get("/riotclient/region-locale"), conn.gameflow_phase())?;
    let account = text(&own, "puuid");
    if !valid_id(account) {
        return Err("League identity unavailable".into());
    }
    let platform = platform(text(&region, "region")).ok_or("Unsupported League region")?;
    let scope = format!("{port}:{platform}:{account}");
    {
        let mut s = session().lock().map_err(|_| "Session unavailable")?;
        if s.scope != scope {
            *s = Session {
                scope: scope.clone(),
                ..Session::default()
            };
        }
    }
    if let Ok(mut s) = session().lock() {
        if matches!(s.phase.as_str(), "InProgress" | "Reconnect")
            && !matches!(phase.as_str(), "InProgress" | "Reconnect")
        {
            s.pages.clear();
        }
        s.phase = phase.clone();
    }
    let mut candidates = Vec::new();
    let mut queue = Value::Null;
    if matches!(
        phase.as_str(),
        "ChampSelect" | "InProgress" | "Reconnect" | "GameStart"
    ) {
        let flow = conn.gameflow_session().await?;
        queue = flow
            .pointer("/gameData/queue/id")
            .cloned()
            .unwrap_or(Value::Null);
        if phase == "ChampSelect" {
            let select = conn.champ_select_session().await?;
            // Only the visible side during selection; never resolve anonymous opponents.
            if let Some(team) = select["myTeam"].as_array() {
                for p in team {
                    candidates.push((p.clone(), 100));
                }
            }
        } else {
            for (key, side) in [("teamOne", 100), ("teamTwo", 200)] {
                if let Some(team) = flow["gameData"][key].as_array() {
                    for p in team {
                        candidates.push((p.clone(), side));
                    }
                }
            }
        }
    } else if matches!(phase.as_str(), "Matchmaking" | "ReadyCheck") {
        let lobby = conn.get("/lol-lobby/v2/lobby").await?;
        queue = lobby["gameConfig"]["queueId"].clone();
        if let Some(members) = lobby["members"].as_array() {
            for p in members {
                candidates.push((p.clone(), 100));
            }
        }
    }
    let mut players = Vec::new();
    let mut seen = HashSet::new();
    for (p, side) in candidates.into_iter().take(50) {
        let puuid = text(&p, "puuid");
        let sid = p["summonerId"].as_u64().unwrap_or(0);
        if !valid_id(puuid) && sid == 0 {
            continue;
        }
        let key = if valid_id(puuid) {
            puuid.to_string()
        } else {
            format!("summoner:{sid}")
        };
        let cached = session()
            .lock()
            .ok()
            .and_then(|s| s.identities.get(&key).cloned());
        let identity = if let Some(v) = cached {
            v
        } else {
            let path = if sid > 0 {
                format!("/lol-summoner/v1/summoners/{sid}")
            } else {
                format!("/lol-summoner/v2/summoners/puuid/{puuid}")
            };
            match conn.get(&path).await {
                Ok(v) => v,
                Err(_) => continue,
            }
        };
        let resolved = text(&identity, "puuid");
        let Some(name) = riot_id(&identity) else {
            continue;
        };
        if !valid_id(resolved)
            || (valid_id(puuid) && puuid != resolved)
            || !seen.insert(resolved.to_string())
        {
            continue;
        }
        if let Ok(mut s) = session().lock() {
            s.identities.insert(key, identity.clone());
        }
        let champion = p["championId"].as_u64().filter(|id| *id > 0)
            .or_else(|| p["championPickIntent"].as_u64()).unwrap_or(0);
        // The summoner record we already resolved carries the player's chosen icon and level;
        // both are cheap identity fields, so the card never needs a second lookup for them.
        players.push(json!({"id":resolved, "clientPuuid":resolved, "riotId":name,
            "teamId":side, "championId":champion, "isSelf":resolved == account,
            "profileIconId":identity["profileIconId"].as_i64().filter(|id| *id > 0),
            "summonerLevel":identity["summonerLevel"].as_i64().filter(|n| *n > 0)}));
    }
    if let Ok(mut s) = session().lock() {
        s.visible = seen;
    }
    let in_game_phase = matches!(phase.as_str(), "InProgress" | "Reconnect");
    if !in_game_phase {
        crate::liveclient::reset_gameplay_started();
    }
    let gameplay_started = in_game_phase && crate::liveclient::gameplay_started().await;
    Ok(json!({"scope":scope,"platform":platform,"phase":phase,"queueId":queue,"players":players,"gameplayStarted":gameplay_started}))
}

fn metric(v: &Value, key: &str) -> Value {
    v[key]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map_or(Value::Null, |n| json!(n))
}
fn timestamp(v: &Value) -> Option<u64> {
    v.as_u64()
        .filter(|t| *t >= 1_000_000_000_000 && *t <= 4_102_444_800_000)
}
pub fn normalize(entry: &Value, target: &str, platform: &str, fetched_at: u64) -> Option<Value> {
    let g = entry.get("json")?;
    if g["queueId"].as_u64()? != 2400 {
        return None;
    }
    let game_id = g["gameId"].as_u64().filter(|n| *n > 0)?;
    if let Some(p) = g["platformId"].as_str() {
        if !p.eq_ignore_ascii_case(platform) {
            return None;
        }
    }
    let duration = g["gameDuration"]
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0 && *n <= 14400.0)?;
    let start = timestamp(&g["gameStartTimestamp"]).or_else(|| timestamp(&g["gameCreation"]));
    // Explicit timestamps in the wrong unit are schema failures, not guessed seconds.
    for field in ["gameStartTimestamp", "gameCreation", "gameEndTimestamp"] {
        if !g[field].is_null() && timestamp(&g[field]).is_none() {
            return None;
        }
    }
    let end =
        timestamp(&g["gameEndTimestamp"]).or_else(|| start.map(|s| s + (duration * 1000.0) as u64));
    if let (Some(s), Some(e)) = (start, end) {
        if e < s {
            return None;
        }
    }
    let participants = g["participants"].as_array()?;
    if participants.is_empty() || participants.len() > 10 {
        return None;
    }
    if !participants.iter().any(|p| text(p, "puuid") == target) {
        return None;
    }
    let mut ids = HashSet::new();
    let participants: Vec<Value> = participants.iter().map(|p| {
        let mut augments = HashSet::new();
        for i in 1..=6 { if let Some(id) = p[format!("playerAugment{i}")].as_u64().filter(|v| *v > 0) { augments.insert(id); } }
        let mut augments: Vec<_> = augments.into_iter().collect(); augments.sort();
        ids.insert(text(p, "puuid").to_string());
        json!({"clientPuuid":text(p,"puuid"),"riotId":riot_id(p),
            "teamId":p["teamId"].as_u64().filter(|v| *v > 0),"playerSubteamId":p["playerSubteamId"],
            "championId":p["championId"],"championName":p["championName"],
            "win":p["win"].as_bool(),"kills":metric(p,"kills"),"deaths":metric(p,"deaths"),"assists":metric(p,"assists"),
            "damage":metric(p,"totalDamageDealtToChampions"),"gold":metric(p,"goldEarned"),
            "physicalDamage":metric(p,"physicalDamageDealtToChampions"),"magicDamage":metric(p,"magicDamageDealtToChampions"),"trueDamage":metric(p,"trueDamageDealtToChampions"),
            "healingToAllies":metric(p,"totalHealsOnTeammates"),"shieldingToAllies":metric(p,"totalDamageShieldedOnTeammates"),
            "augments":augments,"excludedFromPerformance":duration < 300.0 || p["gameEndedInEarlySurrender"].as_bool() == Some(true) || g["gameEndedInEarlySurrender"].as_bool() == Some(true)})
    }).collect();
    if ids.len() != participants.len() || ids.contains("") {
        return None;
    }
    Some(
        json!({"schemaVersion":1,"source":"riot_sgp","fetchedAt":fetched_at,
        "platform":platform.to_ascii_uppercase(),"matchId":format!("{}_{game_id}",platform.to_ascii_uppercase()),
        "queueId":2400,"startAt":start,"endAt":end,"durationSeconds":duration,"gameVersion":g["gameVersion"],
        "timeQuality":if timestamp(&g["gameEndTimestamp"]).is_some() {"observed"} else if end.is_some() {"estimated"} else {"unknown"},
        "participants":participants}),
    )
}

#[tauri::command]
pub async fn player_history_page(
    scope: String,
    client_puuid: String,
    start_index: u32,
    count: u32,
) -> Result<Value, String> {
    static REQUESTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    let _permit = REQUESTS
        .acquire()
        .await
        .map_err(|_| "History scheduler unavailable")?;
    if !valid_id(&client_puuid)
        || ![0, 20].contains(&start_index)
        || count != (if start_index == 0 { 20 } else { 10 })
    {
        return Err("Invalid history page".into());
    }
    let key = format!("{scope}:{client_puuid}:2400:{start_index}:{count}:v1");
    {
        let s = session().lock().map_err(|_| "Session unavailable")?;
        if s.scope != scope || !s.visible.contains(&client_puuid) {
            return Err("Roster changed".into());
        }
        if let Some(until) = s.cooldown {
            if until > Instant::now() {
                return Err(format!(
                    "SGP rate limited; retry after {} seconds",
                    until.duration_since(Instant::now()).as_secs() + 1
                ));
            }
        }
        if let Some((at, value)) = s.pages.get(&key) {
            if at.elapsed() < Duration::from_secs(75) {
                let mut page = value.clone();
                page["cached"] = json!(true);
                return Ok(page);
            }
        }
    }
    let (conn, port) = connection().await?;
    let own = conn.current_summoner().await?;
    let region = conn.get("/riotclient/region-locale").await?;
    let platform = platform(text(&region, "region")).ok_or("Unsupported League region")?;
    if scope != format!("{port}:{platform}:{}", text(&own, "puuid")) {
        return Err("League account changed".into());
    }
    if platform != "euw1" {
        return Err("Local Mayhem history currently supports EUW only".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "SGP client unavailable")?;
    let url = format!("https://euc1-red.pp.sgp.pvp.net/match-history-query/v1/products/lol/player/{client_puuid}/SUMMARY");
    let mut refreshed = false;
    let mut retries = 0;
    let mut token = conn.get("/entitlements/v1/token").await?;
    let payload = loop {
        if session().lock().map_err(|_| "Session unavailable")?.scope != scope {
            return Err("Roster changed".into());
        }
        let access = token["accessToken"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("League session token unavailable")?;
        let response = client
            .get(&url)
            .bearer_auth(access)
            .query(&[
                ("startIndex", start_index.to_string()),
                ("count", count.to_string()),
                ("tag", "q_2400".to_string()),
            ])
            .send()
            .await;
        let response = match response {
            Ok(r) => r,
            Err(_) if retries < 1 => {
                retries += 1;
                tokio::time::sleep(Duration::from_millis(650)).await;
                continue;
            }
            Err(_) => return Err("SGP network request timed out or failed".into()),
        };
        match response.status().as_u16() {
            200 => {
                break response
                    .json::<Value>()
                    .await
                    .map_err(|_| "Invalid SGP JSON")?
            }
            401 if !refreshed => {
                refreshed = true;
                token = conn.get("/entitlements/v1/token").await?;
            }
            401 => return Err("League session expired".into()),
            403 => return Err("SGP history access denied".into()),
            404 => return Err("SGP history unavailable".into()),
            429 => {
                let seconds = response
                    .headers()
                    .get("retry-after")
                    .and_then(|h| h.to_str().ok())
                    .and_then(|h| h.parse::<u64>().ok())
                    .unwrap_or(60);
                if let Ok(mut s) = session().lock() {
                    s.cooldown = Instant::now().checked_add(Duration::from_secs(seconds));
                }
                return Err(format!("SGP rate limited; retry after {seconds} seconds"));
            }
            500..=599 if retries < 1 => {
                retries += 1;
                tokio::time::sleep(Duration::from_millis(850)).await;
            }
            status => return Err(format!("SGP HTTP {status}")),
        }
    };
    let games = payload["games"]
        .as_array()
        .ok_or("SGP schema changed: expected games array")?;
    if games.len() > count as usize {
        return Err("SGP schema changed: oversized page".into());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let matches: Vec<_> = games
        .iter()
        .filter_map(|g| normalize(g, &client_puuid, platform, now))
        .collect();
    let page = json!({"matches":matches,"consumed":games.len(),"rejected":games.len()-matches.len(),"cached":false,"fetchedAt":now});
    if let Ok(mut s) = session().lock() {
        if s.scope == scope {
            if s.pages.len() >= 100 {
                if let Some(oldest) = s
                    .pages
                    .iter()
                    .min_by_key(|(_, (at, _))| *at)
                    .map(|(k, _)| k.clone())
                {
                    s.pages.remove(&oldest);
                }
            }
            s.pages.insert(key, (Instant::now(), page.clone()));
        }
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captured_self_and_other_player_payloads_match_adapter() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../tests/player-cards/sgp-live-sanitized.json"
        ))
        .unwrap();
        for sample in fixture["samples"].as_array().unwrap() {
            let raw = &sample["games"][0];
            let normalized = normalize(raw, text(sample, "target"), "euw1", 1).unwrap();
            assert_eq!(normalized["participants"].as_array().unwrap().len(), 10);
            assert_eq!(normalized["timeQuality"], "observed");
            assert_eq!(normalized["endAt"], raw["json"]["gameEndTimestamp"]);
            let p = normalized["participants"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| text(p, "clientPuuid") == text(sample, "target"))
                .unwrap();
            if sample["isSelf"] == true {
                assert_eq!(p["kills"], 10.0);
                assert_eq!(p["deaths"], 6.0);
                assert_eq!(p["assists"], 44.0);
                assert_eq!(p["win"], false);
                assert_eq!(p["damage"], 81658.0);
            } else {
                assert_eq!(p["kills"], 11.0);
                assert_eq!(p["deaths"], 22.0);
                assert_eq!(p["assists"], 24.0);
            }
        }
    }
    #[tokio::test]
    #[ignore = "requires a running EUW League match; reads own and visible teammate history"]
    async fn live_roster_and_sgp() {
        let roster = player_roster().await.expect("live roster");
        let players = roster["players"].as_array().unwrap();
        assert!(!players.is_empty(), "visible roster must be available");
        println!("phase={} visiblePlayers={}", roster["phase"], players.len());
        let own = players
            .iter()
            .find(|p| p["isSelf"] == true)
            .expect("self in roster");
        let other = players
            .iter()
            .find(|p| p["isSelf"] == false)
            .expect("other visible player");
        for p in [own, other] {
            let started = Instant::now();
            let first = player_history_page(
                text(&roster, "scope").into(),
                text(p, "clientPuuid").into(),
                0,
                20,
            )
            .await
            .unwrap();
            let second = player_history_page(
                text(&roster, "scope").into(),
                text(p, "clientPuuid").into(),
                20,
                10,
            )
            .await
            .unwrap();
            assert_eq!(first["rejected"], 0);
            assert_eq!(second["rejected"], 0);
            let ids: HashSet<_> = first["matches"]
                .as_array()
                .unwrap()
                .iter()
                .chain(second["matches"].as_array().unwrap())
                .map(|m| text(m, "matchId"))
                .collect();
            assert_eq!(ids.len(), 30);
            assert!(first["matches"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["participants"].as_array().unwrap().len() == 10));
            let hit = player_history_page(
                text(&roster, "scope").into(),
                text(p, "clientPuuid").into(),
                0,
                20,
            )
            .await
            .unwrap();
            assert_eq!(hit["cached"], true);
            println!(
                "self={} matches={} latencyMs={} rejected=0 cacheHit=true",
                p["isSelf"],
                ids.len(),
                started.elapsed().as_millis()
            );
        }
    }
    fn fixture() -> Value {
        json!({"json":{"gameId":123456,"platformId":"EUW1","queueId":2400,
            "gameCreation":1788960000000u64,"gameDuration":1200,"participants":
            (0..10).map(|i| json!({"puuid":format!("p{i}"),"teamId":if i<5 {100} else {200},
                "championId":555,"win":i<5,"kills":0,"deaths":0,"assists":20,
                "playerAugment1":1001,"playerAugment2":1001})).collect::<Vec<_>>()}})
    }
    #[test]
    fn keeps_all_participants_and_metric_availability() {
        let m = normalize(&fixture(), "p0", "euw1", 1).unwrap();
        assert_eq!(m["participants"].as_array().unwrap().len(), 10);
        assert_eq!(m["matchId"], "EUW1_123456");
        assert_eq!(m["participants"][0]["kills"], 0.0);
        assert!(m["participants"][0]["damage"].is_null());
        assert!(m["participants"][0]["physicalDamage"].is_null());
        let mut f = fixture();
        f["json"]["participants"][0]["physicalDamageDealtToChampions"] = json!(123);
        f["json"]["participants"][0]["magicDamageDealtToChampions"] = json!(456);
        f["json"]["participants"][0]["trueDamageDealtToChampions"] = json!(0);
        let split = normalize(&f, "p0", "euw1", 1).unwrap();
        assert_eq!(split["participants"][0]["physicalDamage"], 123.0);
        assert_eq!(split["participants"][0]["magicDamage"], 456.0);
        assert_eq!(split["participants"][0]["trueDamage"], 0.0);
        assert_eq!(m["participants"][0]["augments"], json!([1001]));
        assert_eq!(m["timeQuality"], "estimated");
        assert_eq!(m["endAt"], 1788961200000u64);
    }
    #[test]
    fn rejects_wrong_queue_missing_id_target_and_wrong_units() {
        for (key, value) in [
            ("queueId", json!(450)),
            ("gameId", Value::Null),
            ("gameCreation", json!(1788960000)),
            ("gameDuration", json!(1200000)),
            ("platformId", json!("NA1")),
            ("participants", json!([])),
        ] {
            let mut f = fixture();
            f["json"][key] = value;
            assert!(normalize(&f, "p0", "euw1", 1).is_none(), "{key}");
        }
        assert!(normalize(&fixture(), "missing", "euw1", 1).is_none());
        let mut f = fixture();
        f["json"]["participants"][1]["puuid"] = json!("p0");
        assert!(normalize(&f, "p0", "euw1", 1).is_none());
    }
    #[test]
    fn preserves_unknown_outcomes_and_marks_short_games_and_remakes() {
        let mut f = fixture();
        f["json"]["participants"][0]["win"] = Value::Null;
        f["json"]["gameDuration"] = json!(200);
        let m = normalize(&f, "p0", "euw1", 1).unwrap();
        assert!(m["participants"][0]["win"].is_null());
        assert_eq!(m["participants"][0]["excludedFromPerformance"], true);
        f["json"]["gameDuration"] = json!(1200);
        f["json"]["gameEndedInEarlySurrender"] = json!(true);
        assert_eq!(
            normalize(&f, "p0", "euw1", 1).unwrap()["participants"][0]["excludedFromPerformance"],
            true
        );
    }
    #[test]
    fn region_and_identity_validation_never_default_to_euw() {
        assert_eq!(platform("EUW"), Some("euw1"));
        assert_eq!(platform("unknown"), None);
        assert!(!valid_id("../token"));
        assert!(!valid_id("00000000-0000-0000-0000-000000000000"));
        assert_eq!(
            riot_id(&json!({"gameName":"Name","tagLine":"EUW"})),
            Some("Name#EUW".into())
        );
        assert_eq!(riot_id(&json!({"gameName":"Name"})), None);
    }
}
