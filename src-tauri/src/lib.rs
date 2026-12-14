pub mod augment_cv;
#[cfg(windows)]
pub mod augment_ocr;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod hotkeys;
#[cfg(windows)]
mod wgc;
#[cfg(windows)]
mod flipbreak;
mod procs;
#[cfg(windows)]
mod fsopt;
mod elevation;
mod lcu;
/// App-wide logging. Declared here, but initialized as the very first thing `run()` does.
pub mod log;
mod liveclient;
mod match_sync;
mod player_cards;
mod overlay;
mod riotdata;
mod settings;
/// Public so `tests/store_early_access.rs` can assert the before-init path degrades rather than
/// aborting the process (the v0.10.0 instant-close crash).
pub mod store;

use riotdata::RiotData;
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

/// LanternGG homeserver: a public static file host serving build/augment JSON and mirrored
/// augment icons. This is the app's sole build-data source (replacing the old metasrc scraper).
const DATA_BASE: &str = "https://lantern.x.setsu.gg";

// Arena augment tier list + Aurora's prismatic items, baked into the binary as an offline
// fallback (the homeserver serves the live datasets at /augments.json).
const AUGMENTS_JSON: &str = include_str!("../../data/augments.json");
const AUGMENTS_MAYHEM_JSON: &str = include_str!("../../data/augments-mayhem.json");
const PRISMATIC_JSON: &str = include_str!("../../data/prismatic.json");

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// Shared HTTP client for homeserver + Data Dragon fetches.
fn http() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(reqwest::Client::new)
}

/// Last-known live client state, mirrored to the frontend via the `client-state` event and
/// readable on demand via the `get_client_state` command.
fn client_state_cell() -> &'static Mutex<Value> {
    static C: OnceLock<Mutex<Value>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(default_client_state()))
}

fn default_client_state() -> Value {
    json!({
        "connected": false,
        "phase": "None",
        "queueMode": null,
        "lockedChampion": null,
        "hoveredChampion": null,
        "ingameChampion": null,
        "championOverride": null,
        "autoApply": { "status": "idle", "lastChampion": null, "applied": null, "message": null }
    })
}

/// The in-game champion + game mode, detected from the Live Client API independently of the LCU
/// (see `ingame_champion_loop`). `{ "champion": {slug,name,id,icon}|null, "queueMode": str|null }`.
fn ingame_cell() -> &'static Mutex<Value> {
    static C: OnceLock<Mutex<Value>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(json!({ "champion": null, "queueMode": null })))
}

/// Manual per-match champion override (a champ ref, Null = none), set from the standalone app
/// when live-client detection is wrong or blocked (firewall). Wins over the detected champion
/// everywhere the in-game champion is read; cleared when the match ends (live-client clear or
/// gameflow leaving InProgress) or manually.
fn override_cell() -> &'static Mutex<Value> {
    static C: OnceLock<Mutex<Value>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Value::Null))
}

/// The champion to treat as "in game": the manual override when set, else the detected one.
fn effective_ingame_champion() -> Value {
    if let Ok(o) = override_cell().lock() {
        if !o.is_null() {
            return o.clone();
        }
    }
    ingame_cell().lock().ok().and_then(|c| c.get("champion").cloned()).unwrap_or(Value::Null)
}

/// The override's slug as a JSON value (string or null) - surfaced on client-state so the UI can
/// tell a pinned champion from a detected one.
fn override_slug() -> Value {
    override_cell()
        .lock()
        .ok()
        .and_then(|o| o.get("slug").cloned())
        .unwrap_or(Value::Null)
}

/// Drop the override (if any) and put the overlay + client-state back on the detected champion.
fn clear_champion_override() {
    let had = override_cell().lock().map(|mut o| {
        let had = !o.is_null();
        *o = Value::Null;
        had
    });
    if had.unwrap_or(false) {
        let detected = ingame_cell()
            .lock()
            .ok()
            .and_then(|c| c.pointer("/champion/slug").and_then(|v| v.as_str()).map(String::from));
        emit_overlay_champion(detected);
        refresh_client_state_champion();
    }
}

/// Re-emit the last client-state snapshot with the current effective champion + override slug, so
/// an override change reflects immediately instead of waiting for the next orchestrate poll.
fn refresh_client_state_champion() {
    let mut v = client_state_cell().lock().map(|g| g.clone()).unwrap_or_else(|_| default_client_state());
    v["ingameChampion"] = effective_ingame_champion();
    v["championOverride"] = override_slug();
    set_client_state(v);
}

/// Client-state to push when the LCU is unreachable. The client may be closed *during a game*
/// (single-monitor "close client during game"), so still surface the in-game champion detected via
/// the Live Client API - that's what lets the overlay + standalone app work with the client closed.
fn disconnected_state() -> Value {
    let ig = ingame_cell().lock().ok().map(|c| c.clone()).unwrap_or(Value::Null);
    // The manual override counts as "in game" too - it exists precisely for the case where the
    // Live Client API is blocked, so detection alone can't be the gate.
    let champ = effective_ingame_champion();
    let qmode = ig.get("queueMode").cloned().unwrap_or(Value::Null);
    let ingame = !champ.is_null();
    json!({
        "connected": false,
        "phase": if ingame { "InProgress" } else { "None" },
        "queueMode": qmode,
        "lockedChampion": null,
        "hoveredChampion": null,
        "ingameChampion": champ,
        "championOverride": override_slug(),
        "autoApply": { "status": "idle", "lastChampion": null, "applied": null, "message": null }
    })
}

/// Store the latest client state and push it to the UI.
fn set_client_state(v: Value) {
    if let Some(app) = APP.get() {
        let _ = app.emit("client-state", v.clone());
    }
    if let Ok(mut g) = client_state_cell().lock() {
        *g = v;
    }
}

// The metasrc DOM harvester (a hidden WebView2 that loaded build pages and scraped them)
// has been removed. Build data now comes from the LanternGG homeserver as ready-made JSON.

/// Fetch a single build from the homeserver: GET /builds/<mode>/<slug>/<style>.json.
/// Returns the raw build JSON (champion is a slug string; enrich_build attaches the object).
async fn fetch_build(slug: &str, mode: &str, style: &str) -> Option<Value> {
    let style = if style.is_empty() { "recommended" } else { style };
    let url = format!("{DATA_BASE}/builds/{mode}/{slug}/{style}.json");
    let resp = match http().get(&url).send().await {
        Ok(r) => r,
        Err(e) => {
            // The orchestrator polls every 700ms during champ select, so a homeserver outage
            // would otherwise be one line per attempt.
            crate::warn_every!(Duration::from_secs(30), target: "data", %url, error = %e, "GET failed");
            return None;
        }
    };
    if !resp.status().is_success() {
        crate::warn_every!(Duration::from_secs(30), target: "data", %url, status = %resp.status(), "GET non-success");
        return None;
    }
    match resp.json::<Value>().await {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!(target: "data", %url, error = %e, "bad JSON");
            None
        }
    }
}

/// Arena and Mayhem use separate augment id/slug namespaces, served as two files with the same
/// shape. Everything augment-related resolves against the file for the mode being played.
fn augment_dataset_file(mode: &str) -> &'static str {
    if mode == "mayhem" { "augments-mayhem.json" } else { "augments.json" }
}

/// Baked-in offline fallback for the per-mode augment dataset.
fn baked_augments(mode: &str) -> &'static str {
    if mode == "mayhem" { AUGMENTS_MAYHEM_JSON } else { AUGMENTS_JSON }
}

/// Last successfully fetched augment dataset per mode ("arena"/"mayhem"), as serialized JSON.
/// Lets the CV dictionary use live data (fresher than the baked files) without a blocking fetch.
fn augment_live_cache() -> &'static Mutex<std::collections::HashMap<String, String>> {
    static C: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Fetch the augment tier list for a mode from the homeserver, rewriting each relative icon path
/// to an absolute homeserver URL so the UI can use it directly. Caches the raw JSON per mode for
/// the CV dictionary.
async fn fetch_augments(mode: &str) -> Option<Value> {
    let url = format!("{DATA_BASE}/{}", augment_dataset_file(mode));
    let resp = http().get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        tracing::warn!(target: "data", %url, status = %resp.status(), "GET non-success");
        return None;
    }
    let mut v: Value = resp.json().await.ok()?;
    absolutize_augment_icons(&mut v);
    if let Ok(mut c) = augment_live_cache().lock() {
        c.insert(mode.to_string(), v.to_string());
    }
    Some(v)
}

/// Rewrite augment `icon` fields from a site-relative path ("/assets/augments/x.png") to an
/// absolute homeserver URL. Already-absolute URLs are left untouched.
fn absolutize_augment_icons(v: &mut Value) {
    if let Some(arr) = v.as_array_mut() {
        for a in arr.iter_mut() {
            if let Some(icon) = a.get("icon").and_then(|i| i.as_str()) {
                if icon.starts_with('/') {
                    let abs = format!("{DATA_BASE}{icon}");
                    a["icon"] = Value::String(abs);
                }
            }
        }
    }
}

/// The homeserver manifest lists, per champion+mode, ONLY the styles that actually have a build
/// (empty / "no data" styles are omitted, unlike a build's own `availableStyles`, which is the
/// full menu). Returns that authoritative `[{param,label}]` list. Cached briefly so rapid hovers
/// don't refetch the manifest.
async fn manifest_styles(slug: &str, mode: &str) -> Option<Vec<Value>> {
    static CACHE: OnceLock<tokio::sync::Mutex<Option<(Instant, Value)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| tokio::sync::Mutex::new(None));
    let mut g = cache.lock().await;
    let fresh = g
        .as_ref()
        .map(|(t, _)| t.elapsed() < Duration::from_secs(60))
        .unwrap_or(false);
    if !fresh {
        let url = format!("{DATA_BASE}/manifest.json");
        if let Ok(resp) = http().get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    *g = Some((Instant::now(), v));
                }
            }
        }
    }
    g.as_ref()?
        .1
        .pointer(&format!("/champions/{slug}/modes/{mode}/styles"))?
        .as_array()
        .cloned()
}

/// Pull labeled item blocks [(title, [ids])] out of a build JSON's `itemBlocks`.
/// Arena prismatic items (Anvil-only, ids in the ~44xxxx range) aren't purchasable from the
/// shop. The LCU item-set endpoint rejects the WHOLE set if it contains such ids, so we drop
/// them (and the display-only "Prismatic Items" block) before pushing.
const ARENA_PRISMATIC_ID_FLOOR: i64 = 400_000;

fn build_item_blocks(b: &Value) -> Vec<(String, Vec<i64>)> {
    b.get("itemBlocks")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|blk| {
                    let title = blk.get("title")?.as_str()?.to_string();
                    if title == "Prismatic Items" {
                        return None; // display-only; not buyable from the shop
                    }
                    let ids: Vec<i64> = blk
                        .get("items")?
                        .as_array()?
                        .iter()
                        .filter_map(|x| x.as_i64())
                        .filter(|id| *id < ARENA_PRISMATIC_ID_FLOOR)
                        .collect();
                    if ids.is_empty() {
                        return None;
                    }
                    Some((title, ids))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The champion slug of a build, from either shape it comes in: raw off the homeserver
/// (`champion` is the slug string) or enriched for the UI (`champion` is an object).
fn build_slug(b: &Value) -> Option<String> {
    b.pointer("/champion/slug")
        .and_then(|v| v.as_str())
        .or_else(|| b.get("champion").and_then(|v| v.as_str()))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

/// Every item set to write for this champion+mode: the build being applied, plus one per other
/// style the manifest lists. The alternates are fetched concurrently - this runs on champ-select
/// lock, where a serial round trip per style would add most of a second before the applied set
/// lands on disk.
///
/// A style whose build has no buyable blocks is dropped rather than written as an empty set.
#[cfg(windows)]
async fn style_item_sets(build: &Value, slug: &str, name: &str, mode: &str) -> Vec<DiskItemSet> {
    let active = build.get("style").and_then(|v| v.as_str()).unwrap_or("recommended").to_string();
    let mut sets = vec![DiskItemSet {
        style: active.clone(),
        title: format!("{name} \u{b7} {} \u{b7} {}", mode_label(mode), style_label(build)),
        blocks: build_item_blocks(build),
        active: true,
    }];

    // manifest_styles lists only styles that actually have a build, so this never fetches a
    // known-empty one. No manifest (homeserver down) just means "applied style only".
    let Some(styles) = manifest_styles(slug, mode).await else {
        return sets;
    };
    let mut tasks = Vec::new();
    for st in styles {
        let Some(param) = st.get("param").and_then(|v| v.as_str()).map(|s| s.to_string()) else {
            continue;
        };
        if param == active {
            continue;
        }
        let (slug, mode) = (slug.to_string(), mode.to_string());
        tasks.push(tokio::spawn(async move {
            fetch_build(&slug, &mode, &param).await.map(|b| (param, b))
        }));
    }
    for t in tasks {
        let Ok(Some((param, b))) = t.await else { continue };
        let blocks = build_item_blocks(&b);
        if blocks.is_empty() {
            continue;
        }
        sets.push(DiskItemSet {
            style: param,
            title: format!("{name} \u{b7} {} \u{b7} {}", mode_label(mode), style_label(&b)),
            blocks,
            active: false,
        });
    }
    sets
}

/// Write our builds as item sets into the on-disk `Config` files the in-game shop actually reads,
/// and (optionally) clear the sets other apps left behind.
///
/// All styles must exist before the game starts. Priority/sortrank alone did not select the
/// applied style in the live Malzahar test: AD won instead. Prefix only the applied build filename and title with 0
/// to put it first so alphabetical fallback agrees with our requested priority.
/// This does not control an already-open shop or override a user's in-game selection.
/// `wipe_others` is opt-in; otherwise only our previous exports are removed.
#[cfg(windows)]
struct DiskItemSet {
    /// Style param ("recommended", "ap", ...); also the filename suffix.
    style: String,
    title: String,
    blocks: Vec<(String, Vec<i64>)>,
    /// The style actually being applied: gets `priority` + the top sortrank.
    active: bool,
}

#[cfg(windows)]
fn write_disk_item_sets(
    install: &std::path::Path,
    internal_name: &str,
    champ_id: i64,
    map_id: i64,
    sets: &[DiskItemSet],
    wipe_others: bool,
) -> std::io::Result<usize> {
    use std::fs;
    let config = install.join("Config");

    // Delete every *.json in a directory (ignores a missing dir).
    let clear_all = |dir: &std::path::Path| {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
                    let _ = fs::remove_file(&p);
                }
            }
        }
    };
    // Delete only OUR sets in a directory - files whose JSON title looks like "Champ · Mode · Style"
    // (two " · " separators). Leaves every other app's set untouched.
    let clear_ours = |dir: &std::path::Path| {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if !p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
                    continue;
                }
                let ours = fs::read_to_string(&p)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(|s| s.matches(" · ").count() >= 2))
                    .unwrap_or(false);
                if ours {
                    let _ = fs::remove_file(&p);
                }
            }
        }
    };

    // 1. Remove our own previously-written copies (the LCU may have synced one into the champion
    //    folder; we keep a single Global file) so we never show a duplicate of ourselves.
    let champ_dir = config.join("Champions").join(internal_name).join("Recommended");
    clear_ours(&champ_dir);

    // Keep all exports in the location the game already reads.
    let global = config.join("Global").join("Recommended");
    fs::create_dir_all(&global)?;
    if wipe_others {
        clear_all(&global);
        clear_all(&champ_dir);
    } else {
        clear_ours(&global);
    }

    // The applied style sits on top; the alternates follow in order, all still above Blitz's
    // 1_000_000_000 so our group stays together rather than being scattered through the list.
    const RANK_ACTIVE: i64 = 1_000_000_101;
    const RANK_ALT_TOP: i64 = 1_000_000_100;

    // Sort before writing: neither manifest order nor async fetch completion determines focus.
    let mut ordered: Vec<_> = sets.iter()
        .filter(|set| set.blocks.iter().any(|(_, ids)| !ids.is_empty()))
        .collect();
    ordered.sort_by(|a, b| (!a.active, &a.title, &a.style).cmp(&(!b.active, &b.title, &b.style)));
    let mut written = 0usize;
    let mut alt = 0i64;
    for set in ordered {
        let blocks_json: Vec<Value> = set
            .blocks
            .iter()
            .filter(|(_, ids)| !ids.is_empty())
            .map(|(label, ids)| {
                let items: Vec<Value> =
                    ids.iter().map(|id| json!({ "id": id.to_string(), "count": 1 })).collect();
                json!({ "type": label, "items": items })
            })
            .collect();
        if blocks_json.is_empty() {
            continue; // nothing buyable in this style; an empty set is just noise in the shop
        }
        let sortrank = if set.active {
            RANK_ACTIVE
        } else {
            let r = RANK_ALT_TOP - alt;
            alt += 1;
            r
        };
        // Keep IDs independent of order and priority when the applied style changes.
        let stem: String = set.style.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        let stem = if stem.is_empty() { "style".to_string() } else { stem };
        let prefix = if set.active { "0-" } else { "" };
        let json = json!({
            "title": if set.active { format!("0 {}", set.title) } else { set.title.clone() },
            "uid": format!("LanternGG-{champ_id}-{map_id}-{stem}"),
            "championKey": internal_name,  // legacy disk-format scoping (what Blitz uses)
            "associatedChampions": [champ_id],
            "associatedMaps": [map_id],
            "map": "any",
            "mode": "any",
            "type": "custom",
            "priority": set.active,        // a preference, not a guaranteed selection API
            "sortrank": sortrank,
            "startedFrom": "blank",
            "blocks": blocks_json,
        });
        fs::write(global.join(format!("LanternGG-{prefix}{stem}.json")), serde_json::to_vec_pretty(&json)?)?;
        written += 1;
    }
    Ok(written)
}


/// The local player's LOCKED-IN champion (0 until they actually lock). We intentionally
/// ignore `championPickIntent` (hover) here so merely hovering never triggers an auto-PUSH.
fn local_champion_id(session: &Value) -> i64 {
    local_cell_field(session, "championId")
}

/// The local player's HOVERED champion (their pick intent before locking), 0 when none.
/// Used to preview a build in the overlay; it never drives an auto-push.
fn local_pick_intent(session: &Value) -> i64 {
    local_cell_field(session, "championPickIntent")
}

/// Read an integer field from the local player's own cell in `myTeam`.
fn local_cell_field(session: &Value, field: &str) -> i64 {
    let cell = session.get("localPlayerCellId").and_then(|v| v.as_i64());
    if let (Some(cell), Some(team)) = (cell, session.get("myTeam").and_then(|v| v.as_array())) {
        for p in team {
            if p.get("cellId").and_then(|v| v.as_i64()) == Some(cell) {
                return p.get(field).and_then(|v| v.as_i64()).unwrap_or(0);
            }
        }
    }
    0
}


fn mode_label(mode: &str) -> &'static str {
    match mode {
        "arena" => "Arena",
        "aram" => "ARAM",
        "urf" => "URF",
        "mayhem" => "Mayhem",
        _ => "SR",
    }
}

/// Human label for the build's style, for the rune-page / item-set title (e.g. "AP", "On-Hit",
/// "Recommended"). Resolved from `availableStyles`, falling back to a capitalized param.
fn style_label(build: &Value) -> String {
    let param = build.get("style").and_then(|v| v.as_str()).unwrap_or("recommended");
    if param == "recommended" {
        return "Recommended".to_string();
    }
    build
        .get("availableStyles")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find(|s| s.get("param").and_then(|p| p.as_str()) == Some(param))
                .and_then(|s| s.get("label").and_then(|l| l.as_str()))
        })
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let mut c = param.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => "Recommended".to_string(),
            }
        })
}

/// Which parts of a build to import, resolved from the user's settings. Applies to both the
/// auto-apply orchestrator and the manual Re-apply command.
#[derive(Clone, Copy)]
struct ApplyFlags {
    runes: bool,
    items: bool,
    spells: bool,
    clear_other_item_sets: bool,
}
impl ApplyFlags {
    fn from_settings(s: &settings::Settings) -> Self {
        Self {
            runes: s.import_runes,
            items: s.import_items,
            spells: s.import_spells,
            clear_other_item_sets: s.clear_other_item_sets,
        }
    }
}

/// Push a scraped build into the client: rune page (active, via LCU), item set (written to the
/// on-disk Config files the in-game shop reads, with `priority` so it auto-selects), and spells.
/// Each category is gated by `flags`. Returns `{ runes, items, spells }` flags for what landed
/// (spells only apply in champ select). A disabled category is simply skipped (returns false).
async fn push_build(conn: &lcu::Lcu, build: &Value, champ_id: i64, name: &str, mode: &str, map_id: i64, flags: ApplyFlags) -> Value {
    let title = format!("{name} · {} · {}", mode_label(mode), style_label(build));
    let (mut runes_ok, mut items_ok, mut spells_ok) = (false, false, false);

    if flags.runes {
        if let Some(r) = build.get("runes").filter(|r| !r.is_null()) {
            let p = r.get("primaryStyleId").and_then(|v| v.as_i64()).unwrap_or(0);
            let s = r.get("subStyleId").and_then(|v| v.as_i64()).unwrap_or(0);
            let perks: Vec<i64> = r.get("selectedPerkIds").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default();
            if perks.len() == 9 {
                match conn.push_rune_page(&title, p, s, &perks).await {
                    Ok(_) => { runes_ok = true; tracing::info!(target: "push", %title, "runes active"); }
                    Err(e) => tracing::error!(target: "push", error = %e, "runes FAILED"),
                }
            } else {
                tracing::warn!(target: "push", mode, "runes absent in scrape");
            }
        } else {
            tracing::warn!(target: "push", mode, "runes absent in scrape");
        }
    }

    if flags.items {
        // Remove our own set from the LCU account store first (non-destructive: keeps the user's own
        // sets) so the client never re-syncs a stale copy of ours onto disk as a duplicate. Then
        // write to the on-disk Config files the in-game shop reads - the only place `priority` (what
        // auto-selects ours) is honored.
        if let Ok(summ) = conn.current_summoner().await {
            if let Some(sid) = summ.get("summonerId").and_then(|v| v.as_i64()) {
                // Unchecked before, even though every other step of push_build reported itself:
                // a failure here leaves a stale copy of our set that the client re-syncs to disk.
                if let Err(e) = conn.clear_item_sets(sid).await {
                    tracing::warn!(target: "push", error = %e, "clearing our LCU item sets failed; a stale copy may re-sync");
                }
            }
        }
        #[cfg(windows)]
        match (lcu::install_dir(), riotdata::load().await.ok().and_then(|rd| rd.champ_key_to_internal.get(&champ_id).cloned())) {
            (Some(install), Some(internal)) => {
                // Every style, not just the applied one - the client only reads item sets at game
                // start, so this is the one chance to make mid-game switching possible.
                let sets = match build_slug(build) {
                    Some(slug) => style_item_sets(build, &slug, name, mode).await,
                    None => {
                        tracing::warn!(target: "push", "build has no champion slug; writing the applied style only");
                        vec![DiskItemSet {
                            style: build.get("style").and_then(|v| v.as_str()).unwrap_or("recommended").to_string(),
                            title: title.clone(),
                            blocks: build_item_blocks(build),
                            active: true,
                        }]
                    }
                };
                tracing::info!(target: "push", styles = ?sets.iter().map(|s| s.style.clone()).collect::<Vec<_>>(), "item sets to write");
                match write_disk_item_sets(&install, &internal, champ_id, map_id, &sets, flags.clear_other_item_sets) {
                    Ok(n) => {
                        items_ok = n > 0;
                        tracing::info!(target: "push", %internal, sets = n, champ_id, map_id, wipe_others = flags.clear_other_item_sets, "item sets on disk");
                    }
                    Err(e) => tracing::error!(target: "push", error = %e, "item set disk write FAILED"),
                }
            }
            (install, internal) => tracing::warn!(target: "push", install_dir = install.is_some(), internal_name = internal.is_some(), "item set skipped"),
        }
    }

    // Summoner spells (champ select only - fails gracefully otherwise).
    if flags.spells {
        if let (Ok(rd), Some(spells)) = (riotdata::load().await, build.get("summonerSpells").and_then(|v| v.as_array())) {
            let keys: Vec<i64> = spells.iter()
                .filter_map(|s| s.as_str()).filter_map(|n| rd.spell_name_to_key.get(n).copied()).collect();
            if keys.len() == 2 {
                match conn.set_summoner_spells(keys[0], keys[1]).await {
                    Ok(_) => { spells_ok = true; tracing::info!(target: "push", ?keys, "spells set"); }
                    Err(e) => tracing::error!(target: "push", error = %e, "spells FAILED"),
                }
            }
        }
    }

    json!({ "runes": runes_ok, "items": items_ok, "spells": spells_ok })
}

fn mode_map_id(mode: &str) -> i64 {
    match mode {
        "aram" => 12,
        "arena" => 30,
        "mayhem" => 12, // ARAM Mayhem - Howling Abyss
        _ => 11,
    }
}

/// Attach a {slug,name,id,icon} champion object to a fetched build. The build's own `champion`
/// field is an UNRELIABLE slug - the homeserver sometimes embeds a hyphenated variant
/// ("lee-sin", "wukong") that differs from the path/request slug - so resolve by the slug we
/// actually requested first, then fall back to the embedded field.
fn enrich_build(mut b: Value, requested_slug: &str, rd: &RiotData) -> Value {
    let field_slug = b.get("champion").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let key = rd
        .resolve_champ_key(requested_slug)
        .or_else(|| rd.resolve_champ_key(&field_slug));
    b["champion"] = key.and_then(|k| rd.champ_ref(k)).unwrap_or_else(|| {
        json!({ "slug": requested_slug, "name": null, "id": 0, "icon": null })
    });
    b
}

/// Watches the client; mirrors live state to the UI and, on champ-select lock, scrapes the
/// locked champion's build and auto-pushes it.
async fn orchestrate() {
    let mut last_phase = String::new();
    let mut last_pushed: i64 = 0;
    // autoApply persists across loop iterations so the UI keeps the "✓ applied" badge.
    let mut auto = json!({ "status": "idle", "lastChampion": null, "applied": null, "message": null });
    // Cache the LCU connection so we only run the (expensive) all-process scan in
    // lcu::discover() when we have NO connection - not on every poll.
    let mut cached: Option<lcu::Lcu> = None;

    loop {
        // Poll fast while connected (champ-select responsiveness); back off when the client
        // is closed so the process scan isn't hammering the CPU.
        tokio::time::sleep(Duration::from_millis(if cached.is_some() { 700 } else { 2500 })).await;

        if cached.is_none() {
            cached = lcu::discover().and_then(|l| lcu::Lcu::connect(&l));
            if cached.is_none() {
                last_pushed = 0;
                set_client_state(disconnected_state());
                continue;
            }
        }
        let phase = match cached.as_ref().unwrap().gameflow_phase().await {
            Ok(p) => p,
            Err(_) => {
                // Client likely closed / port rotated - drop the cached conn and rediscover.
                cached = None;
                last_pushed = 0;
                set_client_state(disconnected_state());
                continue;
            }
        };
        let conn = cached.as_ref().unwrap();
        if phase != last_phase {
            tracing::info!(target: "orch", phase, "gameflow phase");
            // The manual champion override is per-match: leaving InProgress ends it. (The
            // live-client loop clears it too, but that path never fires when the Live Client
            // API is blocked - the exact case the override exists for.)
            if last_phase == "InProgress" {
                clear_champion_override();
            }
            last_phase = phase.clone();
        }

        let rd = riotdata::load().await.ok();

        // Resolve queue mode + locked/hovered champion while in champ select.
        let mut queue_mode: Option<String> = None;
        let mut locked_ref = Value::Null;
        let mut hovered_ref = Value::Null;
        let mut champ_id = 0;
        if phase == "ChampSelect" {
            if let Ok(session) = conn.champ_select_session().await {
                champ_id = local_champion_id(&session);
                let hovered_id = local_pick_intent(&session);
                if let Some(rd) = rd {
                    if champ_id != 0 {
                        locked_ref = rd.champ_ref(champ_id).unwrap_or(Value::Null);
                    }
                    // Preview the hovered champ only while nothing is locked yet.
                    if champ_id == 0 && hovered_id != 0 {
                        hovered_ref = rd.champ_ref(hovered_id).unwrap_or(Value::Null);
                    }
                }
            }
        } else {
            last_pushed = 0;
        }
        // Queue/mode is needed in champ select AND in-game, so the standalone app can show the
        // played champion's build in the right mode (e.g. Arena) while the game is running.
        if phase == "ChampSelect" || phase == "InProgress" {
            queue_mode = conn.gameflow_session().await.ok()
                .and_then(|s| s.pointer("/gameData/queue/gameMode").and_then(|m| m.as_str().map(String::from)));
        }

        // The in-game champion is detected separately (Live Client API, LCU-independent) and stashed
        // in `ingame_cell`; surface it here (manual override wins) so the snapshot carries it even
        // when the client is open.
        let ingame_champ = effective_ingame_champion();

        set_client_state(json!({
            "connected": true,
            "phase": phase,
            "queueMode": queue_mode,
            "lockedChampion": locked_ref,
            "hoveredChampion": hovered_ref,
            "ingameChampion": ingame_champ,
            "championOverride": override_slug(),
            "autoApply": auto,
        }));

        if phase != "ChampSelect" || champ_id == 0 || champ_id == last_pushed {
            continue; // nothing to push
        }

        // Respect the auto-apply master toggle. We don't mark last_pushed, so flipping it back on
        // mid-champ-select applies on the next poll.
        let cfg = settings::get();
        if !cfg.auto_apply {
            continue;
        }

        let Some(rd) = rd else { continue; };
        let Some(slug) = rd.champ_key_to_slug.get(&champ_id).cloned() else { continue; };
        let name = rd.champ_key_to_name.get(&champ_id).cloned().unwrap_or_else(|| slug.clone());
        let game_mode = queue_mode.clone().unwrap_or_else(|| "CLASSIC".into());
        let (mode, map_id) = riotdata::mode_info(&game_mode);

        auto = json!({ "status": "scraping", "lastChampion": locked_ref.clone(), "applied": null,
            "message": format!("Fetching {name} build…") });
        set_client_state(json!({ "connected": true, "phase": phase, "queueMode": queue_mode,
            "lockedChampion": locked_ref, "hoveredChampion": null, "autoApply": auto }));

        tracing::info!(target: "orch", %name, %slug, mode, "champ-select lock - fetching build");
        let started = Instant::now();
        match fetch_build(&slug, mode, "recommended").await {
            Some(build) => {
                tracing::info!(target: "orch", ms = started.elapsed().as_millis(), "build fetched; pushing");
                let applied = push_build(conn, &build, champ_id, &name, mode, map_id, ApplyFlags::from_settings(&cfg)).await;
                last_pushed = champ_id;
                auto = json!({ "status": "applied", "lastChampion": locked_ref.clone(), "applied": applied,
                    "message": format!("{name} · {} · Recommended", mode_label(mode)) });
            }
            None => {
                tracing::warn!(target: "orch", %slug, mode, "no build available");
                auto = json!({ "status": "error", "lastChampion": locked_ref.clone(), "applied": null,
                    "message": "Build unavailable - retry" });
            }
        }
        set_client_state(json!({ "connected": true, "phase": phase, "queueMode": queue_mode,
            "lockedChampion": locked_ref, "hoveredChampion": null, "autoApply": auto }));
    }
}

// ---------------------------------------------------------------------------
// Tauri commands exposed to the Svelte frontend.
// ---------------------------------------------------------------------------

/// Fetch a build on demand for a champion × mode × style. The homeserver serves one build per
/// (champion, mode, style); lane/rank/region/patch are accepted for API compatibility but the
/// homeserver dataset does not split on them, so they're ignored.
#[tauri::command]
async fn get_build(
    champion: String,
    mode: String,
    lane: Option<String>,
    style: Option<String>,
    rank: Option<String>,
    region: Option<String>,
    patch: Option<String>,
) -> Result<Value, String> {
    let _ = (lane, rank, region, patch);
    let rd = riotdata::load().await?;
    let style = style.unwrap_or_else(|| "recommended".into());
    let raw = fetch_build(&champion, &mode, &style)
        .await
        .ok_or_else(|| format!("no build available for {champion} ({mode} / {style})"))?;
    let mut build = enrich_build(raw, &champion, rd);
    // A build's own `availableStyles` is the full menu and can include styles with no data.
    // The manifest lists only styles that actually have a build, so prefer it when available.
    if let Some(styles) = manifest_styles(&champion, &mode).await {
        if !styles.is_empty() {
            build["availableStyles"] = Value::Array(styles);
        }
    }
    Ok(build)
}

/// Every champion as {slug,name,id,icon}, sorted by name - for the champion picker.
#[tauri::command]
async fn list_champions() -> Result<Vec<Value>, String> {
    Ok(riotdata::load().await?.champion_list())
}

/// Snapshot of the live client state (the `client-state` event streams updates).
#[tauri::command]
fn get_client_state() -> Value {
    client_state_cell().lock().map(|g| g.clone()).unwrap_or_else(|_| default_client_state())
}

/// The augment tier list for a mode ("arena" default, or "mayhem" - separate id/slug namespaces).
/// Served live from the homeserver with the baked-in dataset as an offline fallback.
#[tauri::command]
async fn get_augments(mode: Option<String>) -> Result<Value, String> {
    let mode = match mode.as_deref() {
        Some("mayhem") => "mayhem",
        _ => "arena",
    };
    if let Some(v) = fetch_augments(mode).await {
        return Ok(v);
    }
    tracing::warn!(target: "data", mode, "augments: homeserver unreachable, using baked fallback");
    serde_json::from_str(baked_augments(mode)).map_err(|e| e.to_string())
}

/// Aurora's Arena prismatic items (baked-in sample).
#[tauri::command]
fn get_prismatic() -> Result<Value, String> {
    serde_json::from_str(PRISMATIC_JSON).map_err(|e| e.to_string())
}

/// Save a captured BGRA frame to a gitignored PNG (tests/augments/.work/) for offline analysis
/// of real card geometry. Returns the path.
#[cfg(windows)]
fn save_capture_png(w: i32, h: i32, bgra: &[u8]) -> Result<String, String> {
    let mut rgba = vec![0u8; bgra.len()];
    for i in (0..bgra.len()).step_by(4) {
        rgba[i] = bgra[i + 2];
        rgba[i + 1] = bgra[i + 1];
        rgba[i + 2] = bgra[i];
        rgba[i + 3] = 255;
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("bad image dims")?;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/augments/.work");
    let _ = std::fs::create_dir_all(&dir);
    // Keep a rotating numbered set (so several scans accumulate) plus `capture.png` = latest.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let numbered = dir.join(format!("capture-{n:02}.png"));
    img.save(&numbered).map_err(|e| e.to_string())?;
    let _ = img.save(dir.join("capture.png"));
    Ok(numbered.to_string_lossy().into_owned())
}

/// Capture the source for an augment scan: the whole screen in debug mode (e.g. an Arena VOD),
/// otherwise the running game window's client area.
#[cfg(windows)]
fn capture_for_scan(debug: bool) -> Result<(i32, i32, Vec<u8>), String> {
    if debug {
        // Debug full-screen mode: the overlay covers the whole monitor, so capture the monitor.
        // Prefer GPU capture (WGC); fall back to GDI if WGC hasn't produced a frame yet.
        wgc::start();
        if let Some(frame) = wgc::latest_frame() {
            return Ok(frame);
        }
        capture::capture_primary_monitor_bgra()
    } else {
        let hwnd = capture::find_game_window().ok_or("game window not found")?;
        capture::capture_window_bgra(hwnd)
    }
}

/// The homeserver mode segment of the game being played right now ("arena", "mayhem", ...),
/// from the Live Client gameMode stashed in `ingame_cell`. Defaults to "arena" when unknown
/// (debug mode, or no game) - the historical behavior.
#[cfg(windows)]
fn ingame_data_mode() -> &'static str {
    let qm = ingame_cell()
        .lock()
        .ok()
        .and_then(|c| c.get("queueMode").and_then(|v| v.as_str().map(String::from)));
    match qm.as_deref() {
        Some(m) => riotdata::mode_info(m).0,
        None => "arena",
    }
}

/// True only when the live game is a mode with augment-selection screens (Arena, ARAM Mayhem).
/// Unknown mode (Live Client API not answering yet) counts as false: no scan beats a wasted one.
#[cfg(windows)]
fn ingame_is_augment_mode() -> bool {
    let qm = ingame_cell()
        .lock()
        .ok()
        .and_then(|c| c.get("queueMode").and_then(|v| v.as_str().map(String::from)));
    qm.is_some_and(|m| matches!(riotdata::mode_info(&m).0, "arena" | "mayhem"))
}

/// Build the CV match dictionary for the mode being played. Mayhem resolves against the mayhem
/// augment namespace (no prismatic ITEMS - those pickers are Arena-only); everything else uses
/// the Arena set. Prefers the live-fetched dataset over the baked fallback. Cheap enough to build
/// on demand - OCR only runs when the augment screen actually changes.
#[cfg(windows)]
fn cv_dict() -> Result<augment_cv::Dict, String> {
    let mode = match ingame_data_mode() {
        "mayhem" => "mayhem",
        _ => "arena",
    };
    let live = augment_live_cache().lock().ok().and_then(|c| c.get(mode).cloned());
    let aug = live.as_deref().unwrap_or_else(|| baked_augments(mode));
    let pris = if mode == "mayhem" { "{}" } else { PRISMATIC_JSON };
    augment_cv::Dict::from_json(aug, pris)
}

/// OCR + match each detected card. Returns the `cards` array for the scan result.
#[cfg(windows)]
fn scan_cards(
    frame: &augment_cv::Frame,
    det: &augment_cv::Detection,
    dict: &augment_cv::Dict,
    w: i32,
    h: i32,
) -> Vec<Value> {
    det.cards
        .iter()
        .map(|c| {
            let name_r = augment_cv::name_rect(c, w, h);
            let (cw, ch, crop) = frame.crop_bgra(name_r);
            let text = match augment_ocr::ocr_bgra(cw, ch, &crop) {
                Ok(t) => t,
                Err(e) => {
                    // Downstream this empty string fails the dictionary match and is discarded as
                    // a mid-fade garbled frame - so without this line, a machine missing the OCR
                    // language pack looks identical to one that simply never saw an augment screen.
                    crate::warn_every!(
                        Duration::from_secs(30),
                        target: "cv",
                        error = %e,
                        "OCR failed - augment names cannot be read on this machine"
                    );
                    String::new()
                }
            };
            let hit = dict.best_match(&text, Some(&c.rarity));
            json!({
                "slot": c.slot,
                "rarity": c.rarity,
                "cardRect": augment_cv::card_rect(c, w, h),
                "ocr": text,
                "match": hit,
            })
        })
        .collect()
}

/// One-shot augment scan: capture, run the CV+OCR pipeline, and return the augments/items on
/// offer with their static tier + description and on-screen card rect for the overlay to anchor
/// chips. Returns `{ present: false }` when no selection screen is visible. Used for the manual
/// F8 force-rescan; the automatic path is `auto_scan_loop`.
///
/// ToS: identification + static (pre-game) tier/description only - never live win rates or
/// "pick this" suggestions (see docs/ingame-overlay-plan.md).
#[tauri::command]
async fn scan_augments() -> Result<Value, String> {
    #[cfg(windows)]
    {
        let debug = overlay::debug_on();
        let (w, h, buf) = capture_for_scan(debug)?;
        // In debug, dump the exact captured frame so card geometry can be analyzed offline.
        if debug {
            match save_capture_png(w, h, &buf) {
                Ok(p) => tracing::debug!(target: "autoscan", w, h, path = %p, "saved capture"),
                Err(e) => tracing::warn!(target: "autoscan", error = %e, "capture save failed"),
            }
        }
        let frame = augment_cv::Frame { buf: &buf, w, h, order: augment_cv::Order::Bgra };
        let Some(det) = augment_cv::detect_screen(&frame) else {
            return Ok(json!({ "present": false }));
        };
        let dict = cv_dict()?;
        let cards = scan_cards(&frame, &det, &dict, w, h);
        Ok(json!({ "present": true, "layout": det.id, "clientW": w, "clientH": h, "cards": cards }))
    }
    #[cfg(not(windows))]
    {
        Err("augment scan is Windows-only".into())
    }
}

/// Background loop that makes augment detection **automatic**: while the in-game (or debug)
/// overlay is active, it captures + runs the cheap `detect_screen` (pixel sampling, no OCR) a
/// few times a second. When an augment-selection screen appears it runs OCR once and emits the
/// result as an `augment-scan` event; when the screen changes it re-scans; when it disappears it
/// emits `{present:false}` to clear the chips. OCR (the expensive step) runs only on change.
#[cfg(windows)]
fn auto_scan_loop(app: tauri::AppHandle) {
    let mut last_sig = String::new(); // signature of the screen currently shown ("" = nothing shown)
    let mut active = false; // true while an augment screen is up → poll fast for rerolls/close
    let mut miss = 0u32;

    // Two cadences. Idle (no screen up - ~all of the match) polls lazily, so the always-on cost is
    // one cheap capture+detect a few times a second and no OCR. Once a screen appears we poll fast,
    // so a reroll (name-band fingerprint changes) re-OCRs within ~one ACTIVE_MS tick and the screen
    // closing clears the chips within MISS_LIMIT*ACTIVE_MS. OCR (the expensive step) still runs only
    // when the cheap signature changes, so fast polling doesn't mean constant OCR.
    const IDLE_MS: u64 = 350;
    const ACTIVE_MS: u64 = 90;
    // Empty fast-ticks tolerated before clearing - ~2*90ms ≈ 180ms hide latency, while still
    // bridging a single fade frame so the chips don't flicker.
    const MISS_LIMIT: u32 = 2;

    loop {
        std::thread::sleep(Duration::from_millis(if active { ACTIVE_MS } else { IDLE_MS }));

        // Only run while the in-game overlay (or debug full-screen) is actually showing AND the
        // user hasn't turned automatic augment detection off.
        // Augment screens only exist in Arena / ARAM Mayhem. Every other mode (and an unknown
        // mode) skips the capture entirely - it was a full-window PrintWindow + CV pass ~3x/s for
        // the whole match in modes that can never show an augment. Debug mode always scans.
        let augment_mode = overlay::debug_on() || ingame_is_augment_mode();
        if !settings::auto_scan_augments() || !overlay::game_overlay_active() || !augment_mode {
            if !last_sig.is_empty() {
                last_sig.clear();
                let _ = app.emit("augment-scan", json!({ "present": false }));
            }
            overlay::set_augment_on_screen(false);
            active = false;
            miss = 0;
            continue;
        }

        // Cheap tier: capture + detect + name-band fingerprint (no OCR). `detect_screen` validates a
        // clean 2/3-card selection layout, so a partial/false screen returns None. The signature is
        // layout + per-slot rarity + fingerprint, so it changes on a reroll too (rerolls keep the
        // rarity, so rarity alone would miss them). `frame` borrows `buf`, so scope it before
        // returning the buffer for the OCR tier below.
        let probe: Option<(String, augment_cv::Detection, i32, i32, Vec<u8>)> = (|| {
            let (w, h, buf) = match capture_for_scan(overlay::debug_on()) {
                Ok(v) => v,
                Err(e) => {
                    // capture.rs writes real diagnostics here (black frame, no game window,
                    // UIPI-blocked capture) and the `.ok()?` that used to be on this line
                    // discarded all of them, 11 times a second.
                    crate::warn_every!(
                        Duration::from_secs(30),
                        target: "capture",
                        error = %e,
                        "auto-scan capture failed"
                    );
                    return None;
                }
            };
            let (sig, det) = {
                let frame = augment_cv::Frame { buf: &buf, w, h, order: augment_cv::Order::Bgra };
                let det = augment_cv::detect_screen(&frame)?;
                let sig = format!(
                    "{}|{}",
                    det.id,
                    det.cards
                        .iter()
                        .map(|c| format!("{}{}:{}", c.slot, c.rarity, augment_cv::card_fingerprint(&frame, c)))
                        .collect::<Vec<_>>()
                        .join(",")
                );
                (sig, det)
            };
            Some((sig, det, w, h, buf))
        })();

        match probe {
            Some((sig, det, w, h, buf)) => {
                // A clean augment screen is up → keep polling fast.
                active = true;
                miss = 0;
                if sig == last_sig {
                    continue; // same screen already shown - no OCR, no re-emit
                }
                // Changed (new screen or reroll): expensive tier - OCR once, emit if names resolve.
                // The dictionary is built here (not once at thread start) so it tracks the mode
                // being played - mayhem augments live in a separate namespace from Arena's.
                let dict = match cv_dict() {
                    Ok(d) => d,
                    Err(e) => {
                        crate::warn_every!(Duration::from_secs(30), target: "autoscan", error = %e, "dict load failed - skipping scan");
                        continue;
                    }
                };
                let frame = augment_cv::Frame { buf: &buf, w, h, order: augment_cv::Order::Bgra };
                let cards = scan_cards(&frame, &det, &dict, w, h);
                // Only a frame where OCR matched a known augment/item name is a real selection
                // screen (mirrors the harness's `cards.some(c => c.name)`). A detect with no name
                // match is a mid-fade/garbled frame: stay fast and retry, don't clobber what's shown.
                if cards.iter().all(|c| c["match"].is_null()) {
                    continue;
                }
                tracing::debug!(
                    target: "autoscan",
                    layout = det.id,
                    cards = cards.len(),
                    matched = cards.iter().filter(|c| !c["match"].is_null()).count(),
                    "emitted scan"
                );
                let value = json!({ "present": true, "layout": det.id, "clientW": w, "clientH": h, "cards": cards });
                let _ = app.emit("augment-scan", value);
                overlay::set_augment_on_screen(true);
                last_sig = sig;
            }
            None => {
                if !last_sig.is_empty() {
                    // Was showing a screen → tolerate a couple of fast misses (fade) then clear.
                    // Stay `active` through the miss window so the clear lands quickly.
                    miss += 1;
                    if miss >= MISS_LIMIT {
                        last_sig.clear();
                        miss = 0;
                        active = false;
                        tracing::debug!(target: "autoscan", "emitted clear (screen gone)");
                        let _ = app.emit("augment-scan", json!({ "present": false }));
                        overlay::set_augment_on_screen(false);
                    }
                } else {
                    // Nothing shown, nothing detected → relax to the lazy idle cadence.
                    active = false;
                }
            }
        }
    }
}

/// Toggle debug full-screen overlay mode: the overlay covers the whole primary monitor (any app
/// focused) and `scan_augments` captures the screen instead of the game window - for testing the
/// augment UI/detection against Arena VODs without a live game.
#[tauri::command]
fn set_overlay_debug(enabled: bool) {
    #[cfg(windows)]
    {
        overlay::set_debug(enabled);
        // Run the GPU capture session only while debug mode is on, so we don't hold capture/D3D
        // resources (or capture the screen) when it isn't needed.
        if enabled {
            wgc::start();
        } else {
            wgc::stop();
        }
    }
    #[cfg(not(windows))]
    let _ = enabled;
}

/// Tell the in-game overlay which champion is being played, so it can show that champion's build
/// (Tab-hold) and rank the on-screen augments by the champion's per-augment tier. `None` clears
/// it. Set by the orchestrator in-game (from the Live Client API) and by the main window in debug
/// mode (a test champion). Emitted as an `overlay-champion` event.
fn emit_overlay_champion(slug: Option<String>) {
    if let Some(app) = APP.get() {
        let _ = app.emit("overlay-champion", json!({ "slug": slug }));
    }
}

/// Detect the played champion from the Live Client Data API (port 2999), independent of the LCU -
/// so it works even when the League client is closed during the game (the LCU is then unavailable,
/// which is why the LCU-gated path missed it). Emits `overlay-champion` and stashes the resolved
/// champion + game mode in `ingame_cell` for the client-state snapshot. Clears on game end.
async fn ingame_champion_loop() {
    let mut last_slug: Option<String> = None;
    let mut miss: u32 = 0;
    loop {
        // PERF: /allgamedata (every player, item, rune and the whole event log, served by the game
        // process) is only needed until the champion is known; it used to be fetched every 1.5 s
        // for the entire match. Once detected, a tiny /gamestats probe every 3 s detects game end.
        let known = last_slug.is_some();
        tokio::time::sleep(Duration::from_millis(if known { 3000 } else { 1500 })).await;
        let detected = if known {
            if liveclient::game_alive().await {
                miss = 0;
                continue;
            }
            None
        } else {
            liveclient::ingame_champion_and_mode().await
        };
        match detected {
            Some((slug, mode)) => {
                miss = 0;
                if last_slug.as_deref() != Some(slug.as_str()) {
                    tracing::info!(target: "ingame", %slug, ?mode, "champion detected");
                    // Warm the live augment cache for this mode so the CV scan dictionary uses
                    // fresh data instead of the baked fallback (fire and forget).
                    if let Some(m) = mode.as_deref() {
                        let seg: &'static str = riotdata::mode_info(m).0;
                        if seg == "arena" || seg == "mayhem" {
                            tokio::spawn(async move {
                                let _ = fetch_augments(seg).await;
                            });
                        }
                    }
                    let champ = riotdata::load()
                        .await
                        .ok()
                        .and_then(|r| r.resolve_champ_key(&slug).and_then(|k| r.champ_ref(k)))
                        .unwrap_or_else(|| json!({ "slug": slug.clone(), "name": slug.clone(), "id": 0, "icon": null }));
                    if let Ok(mut c) = ingame_cell().lock() {
                        *c = json!({ "champion": champ, "queueMode": mode });
                    }
                    // A manual override wins: keep detection updated in the cell, but don't let a
                    // detection change flip the overlay away from the pinned champion.
                    let overridden = override_cell().lock().map(|o| !o.is_null()).unwrap_or(false);
                    if !overridden {
                        emit_overlay_champion(Some(slug.clone()));
                    }
                    last_slug = Some(slug);
                }
            }
            // API unreachable = no game. Tolerate a couple of misses (transient) before clearing.
            None => {
                if last_slug.is_some() {
                    miss += 1;
                    if miss >= 2 {
                        liveclient::reset_gameplay_started();
                        if let Ok(mut c) = ingame_cell().lock() {
                            *c = json!({ "champion": null, "queueMode": null });
                        }
                        // Game over - the per-match override ends with it.
                        if let Ok(mut o) = override_cell().lock() {
                            *o = Value::Null;
                        }
                        emit_overlay_champion(None);
                        refresh_client_state_champion();
                        last_slug = None;
                        miss = 0;
                    }
                }
            }
        }
    }
}

#[tauri::command]
fn set_overlay_champion(slug: Option<String>) {
    emit_overlay_champion(slug);
}

/// Manually pin the champion being played this match (or clear with None). Wins over Live Client
/// detection in the client-state snapshot and the overlay; auto-cleared when the match ends.
#[tauri::command]
async fn set_champion_override(slug: Option<String>) -> Result<(), String> {
    match slug {
        Some(s) => {
            let rd = riotdata::load().await?;
            let champ = rd
                .resolve_champ_key(&s)
                .and_then(|k| rd.champ_ref(k))
                .ok_or_else(|| format!("unknown champion: {s}"))?;
            let norm = champ.get("slug").and_then(|v| v.as_str()).unwrap_or(&s).to_string();
            if let Ok(mut o) = override_cell().lock() {
                *o = champ;
            }
            tracing::info!(target: "orch", champion = %norm, "in-game champion pinned (manual override)");
            emit_overlay_champion(Some(norm));
            refresh_client_state_champion();
        }
        None => {
            tracing::info!(target: "orch", "in-game champion override cleared");
            clear_champion_override();
        }
    }
    Ok(())
}

/// Bring the main companion window to the foreground (used by the overlay's "Open" action).
#[tauri::command]
fn show_main_window() {
    if let Some(app) = APP.get() {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
}

/// Manually push a (already-scraped) build into the running client. Respects the per-category
/// import toggles (a category turned off in settings is never applied, even manually).
#[tauri::command]
async fn apply_build(build: Value, mode: String) -> Result<Value, String> {
    let lock = lcu::discover().ok_or("League client is not running")?;
    let conn = lcu::Lcu::connect(&lock).ok_or("could not connect to the League client")?;
    let champ_id = build.pointer("/champion/id").and_then(|v| v.as_i64()).unwrap_or(0);
    let name = build.pointer("/champion/name").and_then(|v| v.as_str()).unwrap_or("Build").to_string();
    let map_id = mode_map_id(&mode);
    let flags = ApplyFlags::from_settings(&settings::get());
    Ok(push_build(&conn, &build, champ_id, &name, &mode, map_id, flags).await)
}

/// The current persisted settings (toggles). The UI reads this on open.
#[tauri::command]
fn get_settings() -> settings::Settings {
    settings::get()
}

/// Persist new settings (and update the in-memory global the loops read live).
#[tauri::command]
fn set_settings(app: tauri::AppHandle, settings: settings::Settings) {
    // The log level is live-reloadable, so honour it here too rather than only in
    // log_set_filter - otherwise a settings write from anywhere else would persist a level that
    // doesn't take effect until the next start.
    let filter = settings.log_filter.clone();
    crate::settings::save(&app, settings);
    if !filter.trim().is_empty() && filter != log::filter_string() {
        if let Err(e) = log::set_filter(&filter) {
            tracing::warn!(target: "settings", error = %e, filter, "ignoring invalid log filter");
        }
    }
}

/// The persisted overlay layout (pinned in-game modules + positions). The overlay reads this on mount.
#[tauri::command]
fn get_overlay_layout() -> settings::OverlayLayout {
    settings::get_layout()
}

/// Persist the overlay layout to disk (synchronous - survives a crash/fast quit, unlike localStorage).
#[tauri::command]
fn set_overlay_layout(app: tauri::AppHandle, layout: settings::OverlayLayout) {
    crate::settings::save_layout(&app, layout);
}

// ---------------------------------------------------------------------------
// Match history & personal stats (see docs/match-history-spec.md §3 - the contract).
// All shapes serialize camelCase via serde on the store structs; these commands are thin
// wrappers over the SQLite store and always work with the LCU disconnected (serving from the
// last-known `active_puuid`).
// ---------------------------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MhStatus {
    connected: bool,
    account: Option<store::MhAccount>,
    syncing: bool,
    backfill_done: bool,
    total_games: i64,
    full_games: i64,
    last_sync_ms: Option<i64>,
}

#[tauri::command]
fn mh_status() -> MhStatus {
    let puuid = store::active_puuid();
    let account = puuid.as_deref().and_then(store::account);
    let (total, full, backfill) = match puuid.as_deref() {
        Some(p) => (store::total_games(p), store::full_games(p), store::backfill_done(p)),
        None => (0, 0, false),
    };
    MhStatus {
        connected: match_sync::connected(),
        account,
        syncing: match_sync::syncing(),
        backfill_done: backfill,
        total_games: total,
        full_games: full,
        last_sync_ms: match_sync::last_sync_ms(),
    }
}

#[tauri::command]
fn mh_matches(offset: i64, limit: i64, queue_id: Option<i64>) -> store::MhPage {
    match store::active_puuid() {
        Some(p) => store::matches(&p, offset, limit, queue_id),
        None => store::MhPage { total: 0, matches: Vec::new() },
    }
}

#[tauri::command]
fn mh_teammates(limit: i64) -> Vec<store::MhTeammate> {
    match store::active_puuid() {
        Some(p) => store::teammates(&p, limit),
        None => Vec::new(),
    }
}

#[tauri::command]
fn mh_augment_stats() -> Vec<store::MhAugmentStat> {
    match store::active_puuid() {
        Some(p) => store::augment_stats(&p),
        None => Vec::new(),
    }
}

#[tauri::command]
fn mh_champion_stats(queue_id: Option<i64>) -> Vec<store::MhChampStat> {
    match store::active_puuid() {
        Some(p) => store::champion_stats(&p, queue_id),
        None => Vec::new(),
    }
}

#[tauri::command]
fn mh_summary() -> store::MhSummary {
    match store::active_puuid() {
        Some(p) => store::summary(&p),
        None => store::summary(""), // returns the empty summary
    }
}

/// Kick an out-of-band sync pass. No-op if disconnected (the loop simply finds no client).
#[tauri::command]
fn mh_force_sync() {
    match_sync::request_force_sync();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // FIRST, before anything that can fail. Everything below - the env var, the builder, the
    // whole setup hook - is now covered by the log and the panic hook. The logger this replaced
    // only opened its file once the overlay tracker started at the end of `setup()`, so a
    // startup failure left no file at all, which is the bug that motivated this module.
    log::init();

    // Disable Chromium's native window occlusion detection for our WebView2 windows. When a
    // foreground borderless/fullscreen game shares the monitor, that heuristic marks the
    // transparent always-on-top overlay as "occluded" and halts its renderer - the window stays
    // topmost and `shown=true` but paints nothing (the "overlay is up but invisible in-game"
    // report on some NVIDIA/borderless machines, where MPO/fullscreen-opt toggles change nothing).
    //
    // Set via the WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS env var, NOT
    // WebviewWindowBuilder::additional_browser_args - the builder option breaks WebView2 navigation
    // in this wry version (see docs/scraping-spec.md), which is what blanked the overlay in 0.8.1.
    // The env var is read by the WebView2 runtime directly, sidestepping that path, and the
    // runtime MERGES it with wry's own args (verified in the per-run log: one combined
    // --disable-features list). Must run before any webview is created, hence before the builder.
    //
    // NOTE: msWebView2UseVisualHostingForRootView is NOT wry's default and NOT needed for
    // transparency (wry only disables msWebOOUI/msPdfOOUI/msSmartScreenProtection; transparency
    // comes from the controller background color) - an earlier comment here claimed otherwise.
    // Disabling it opts the root view out of the runtime's visual-hosting mode; shipped since
    // 0.9.5 with no regression on a working machine, so it stays for now to keep the affected
    // machine's environment stable while the freeze diagnostics run.
    //
    // --disable-backgrounding-occluded-windows is the second lever on the same problem: even if a
    // window is detected as occluded, don't throttle/suspend its renderer. Belt-and-suspenders with
    // CalculateNativeWinOcclusion (the cost is the overlay/main webviews not throttling while hidden,
    // a small idle-CPU hit) - added so a single release has the best shot at fixing the affected
    // machine, since the test loop (cut release → user gets in-game) is slow.
    //
    // Any value already in the environment is kept and appended (e.g.
    // `--remote-debugging-port=9229` to attach DevTools/CDP when profiling the webviews).
    #[cfg(windows)]
    {
        let ours = "--disable-features=msWebView2UseVisualHostingForRootView,CalculateNativeWinOcclusion \
                    --disable-backgrounding-occluded-windows";
        let args = match std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
            Ok(extra) if !extra.trim().is_empty() => format!("{ours} {}", extra.trim()),
            _ => ours.to_string(),
        };
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", args);
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            get_build,
            list_champions,
            get_client_state,
            player_cards::player_roster,
            player_cards::publish_player_cards,
            player_cards::get_player_cards_snapshot,
            player_cards::player_history_page,
            get_augments,
            get_prismatic,
            apply_build,
            scan_augments,
            set_overlay_debug,
            set_overlay_champion,
            set_champion_override,
            show_main_window,
            get_settings,
            set_settings,
            get_overlay_layout,
            set_overlay_layout,
            overlay::overlay_set_hit_rects,
            overlay::overlay_heartbeat,
            log::frontend::app_log_batch,
            log::commands::log_status,
            log::commands::log_set_filter,
            log::commands::log_tail,
            log::commands::log_viewer_set_open,
            log::commands::log_open_dir,
            log::commands::export_diagnostics,
            elevation::get_elevation_status,
            elevation::restart_elevated,
            mh_status,
            mh_matches,
            mh_teammates,
            mh_augment_stats,
            mh_champion_stats,
            mh_summary,
            mh_force_sync,
        ])
        .setup(|app| {
            let _ = APP.set(app.handle().clone());
            settings::load(app.handle()); // hydrate the global before the loops below start reading it
            // Now that settings exist, refine the startup log filter and start the viewer pump.
            log::init_late(app.handle(), &settings::get().log_filter);
            settings::load_layout(app.handle()); // hydrate the overlay layout the overlay reads on mount

            // Open the local match-history store BEFORE anything that can pump the Windows
            // message queue - which means before the elevation relaunch below.
            //
            // The main window's webview already exists by the time `setup` runs, and its page is
            // loading. `ShellExecuteW("runas")` pumps messages while the UAC dialog is up, so
            // queued IPC calls get dispatched mid-setup: the profile page's `mh_status` lands
            // here, reaches `store::db()`, and used to panic straight into a Win32 window proc -
            // an unwind across the C ABI, which aborts. That was v0.10.0 closing instantly for
            // anyone with "start as administrator" on.
            //
            // A failure here (unwritable data dir) degrades to an in-memory store - the mh_*
            // commands are registered unconditionally, so `db()` must always be initialized.
            if let Err(e) = store::init(app.handle()) {
                tracing::error!(target: "mh::store", error = %e, "store init failed; falling back to a NON-PERSISTENT in-memory store");
                store::init_memory();
            }

            // Honor the remembered "start as administrator" choice before the loops spin up
            // (relaunches elevated + exits; a declined UAC falls through to a normal run).
            #[cfg(windows)]
            if elevation::auto_elevate_on_startup(app.handle()) {
                // The elevated instance is starting and this process is on its way out. Stop
                // here rather than spawning tasks and windows we are about to throw away.
                tracing::info!(target: "boot", "setup stopped early: handing off to the elevated instance");
                return Ok(());
            }
            tauri::async_runtime::spawn(match_sync::run(app.handle().clone()));
            tauri::async_runtime::spawn(orchestrate());
            // Detect the in-game champion from the Live Client API, independent of the LCU (works
            // with the League client closed during the game).
            tauri::async_runtime::spawn(ingame_champion_loop());

            // The main companion window owns the app lifecycle: closing it must shut everything
            // down (the always-on-top overlay webview otherwise keeps the process alive).
            if let Some(main) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                main.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                        #[cfg(windows)]
                        wgc::stop();
                        // Flush here as well as on RunEvent::Exit: `handle.exit` can reach
                        // `process::exit`, which runs no destructors, and the last lines before a
                        // shutdown are often the interesting ones.
                        log::shutdown();
                        handle.exit(0);
                    }
                });
            }

            #[cfg(desktop)]
            {
                // Docked client overlay: a single transparent always-on-top webview that the
                // tracker keeps positioned over the League client (and hidden when it isn't
                // the active window).
                match overlay::open_overlay(app.handle()) {
                    Ok(_) => overlay::start_tracker(app.handle().clone()),
                    Err(e) => tracing::error!(target: "overlay", error = %e, "failed to create the overlay webview - there will be no overlay this run"),
                }
                // Automatic augment detection: scans whenever the in-game/debug overlay is shown.
                #[cfg(windows)]
                {
                    let h = app.handle().clone();
                    let _ = std::thread::Builder::new()
                        .name("lantern-autoscan".into())
                        .spawn(move || auto_scan_loop(h));
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!());

    // `.expect(...)` here used to be the app's last word, and in a release build - no console -
    // it was no word at all. Log the failure and get it on disk before the process ends.
    match app {
        Ok(app) => app.run(|_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                log::shutdown();
            }
        }),
        Err(e) => {
            tracing::error!(target: "boot", error = %e, "failed to build the Tauri application");
            log::flush_blocking(std::time::Duration::from_secs(3));
            std::process::exit(1);
        }
    }
}

#[cfg(all(test, windows))]
mod item_set_tests {
    use super::*;

    fn tmp_install(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lantern-itemset-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Config").join("Global").join("Recommended")).unwrap();
        d
    }

    fn set(style: &str, label: &str, active: bool, items: Vec<i64>) -> DiskItemSet {
        DiskItemSet {
            style: style.into(),
            title: format!("Pyke \u{b7} ARAM: Mayhem \u{b7} {label}"),
            blocks: vec![("Core".to_string(), items)],
            active,
        }
    }

    fn read(dir: &std::path::Path, file: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap()
    }

    /// Only the applied style may carry `priority`;
    /// the alternates still have to be written, and ranked under it but above Blitz.
    #[test]
    fn writes_every_style_but_prioritizes_only_the_active_one() {
        let install = tmp_install("rank");
        let global = install.join("Config").join("Global").join("Recommended");
        let sets = vec![
            set("mpen", "MPen", true, vec![6655, 4645]),
            set("recommended", "Recommended", false, vec![126697]),
            set("ap", "AP", false, vec![6655]),
        ];
        let n = write_disk_item_sets(&install, "Pyke", 555, 12, &sets, false).unwrap();
        assert_eq!(n, 3);

        let active = read(&global, "LanternGG-0-mpen.json");
        assert_eq!(active["priority"], json!(true));
        let active_rank = active["sortrank"].as_i64().unwrap();

        for (file, label) in [("LanternGG-recommended.json", "Recommended"), ("LanternGG-ap.json", "AP")] {
            let alt = read(&global, file);
            assert_eq!(alt["priority"], json!(false), "{label} must not steal the focused slot");
            let rank = alt["sortrank"].as_i64().unwrap();
            assert!(rank < active_rank, "{label} outranks the applied style");
            assert!(rank > 1_000_000_000, "{label} sits below Blitz and breaks up our group");
        }
        let _ = std::fs::remove_dir_all(&install);
    }

    #[test]
    fn applied_style_wins_alphabetical_fallback_and_ids_survive_focus_changes() {
        let install = tmp_install("fallback");
        let global = install.join("Config/Global/Recommended");
        let mut sets = vec![
            set("ad", "AD", false, vec![3031]),
            set("cdr", "CDR", false, vec![6655]),
            set("recommended", "Recommended", true, vec![6655]),
        ];
        write_disk_item_sets(&install, "Malzahar", 90, 12, &sets, false).unwrap();
        let first_export = read(&global, "LanternGG-0-recommended.json");
        let mut names: Vec<_> = std::fs::read_dir(&global).unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names[0], "LanternGG-0-recommended.json");
        let mut titles: Vec<_> = names.iter().map(|name| read(&global, name)["title"].as_str().unwrap().to_owned()).collect();
        titles.sort();
        assert!(titles[0].ends_with("Recommended"));
        assert_ne!(first_export["uid"], read(&global, "LanternGG-ad.json")["uid"]);
        assert_eq!(read(&global, "LanternGG-ad.json")["title"], sets[0].title);
        assert_eq!(first_export["title"], format!("0 {}", sets[2].title));
        sets[1].active = true;
        sets[2].active = false;
        write_disk_item_sets(&install, "Malzahar", 90, 12, &sets, false).unwrap();
        assert!(read(&global, "LanternGG-0-cdr.json")["title"].as_str().unwrap().starts_with("0 "));
        assert_eq!(first_export["uid"], read(&global, "LanternGG-recommended.json")["uid"]);
        assert!(!global.join("LanternGG-0-recommended.json").exists());
        assert_eq!(std::fs::read_dir(&global).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&install);
    }

    /// An empty style is noise in the shop's dropdown, so it is dropped rather than written.
    #[test]
    fn skips_styles_with_nothing_buyable() {
        let install = tmp_install("empty");
        let global = install.join("Config").join("Global").join("Recommended");
        let sets = vec![set("recommended", "Recommended", true, vec![126697]), set("crit", "Crit", false, vec![])];
        let n = write_disk_item_sets(&install, "Pyke", 555, 12, &sets, false).unwrap();
        assert_eq!(n, 1);
        assert_eq!(std::fs::read_dir(&global).unwrap().count(), 1);
        assert!(global.join("LanternGG-0-recommended.json").exists());
        let _ = std::fs::remove_dir_all(&install);
    }

    /// Our previous per-style files must go (they are stale the moment the champion changes), but
    /// another app's set is left alone unless the user opted into the aggressive cleanup.
    #[test]
    fn sweeps_our_old_sets_and_leaves_other_apps_alone() {
        let install = tmp_install("sweep");
        let global = install.join("Config").join("Global").join("Recommended");
        std::fs::write(
            global.join("LanternGG-onhit.json"),
            serde_json::to_vec(&json!({ "title": "Ashe \u{b7} ARAM \u{b7} On-Hit" })).unwrap(),
        )
        .unwrap();
        std::fs::write(
            global.join("Blitz.json"),
            serde_json::to_vec(&json!({ "title": "Blitz Ashe ARAM" })).unwrap(),
        )
        .unwrap();

        write_disk_item_sets(&install, "Pyke", 555, 12, &[set("recommended", "Recommended", true, vec![126697])], false).unwrap();
        assert!(!global.join("LanternGG-onhit.json").exists(), "stale set of ours survived");
        assert!(global.join("Blitz.json").exists(), "another app's set was deleted");
        let _ = std::fs::remove_dir_all(&install);
    }
}
