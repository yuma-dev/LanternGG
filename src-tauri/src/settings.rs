//! Persistent user settings (toggles) for the standalone app.
//!
//! Stored as JSON in the app config dir and mirrored in a process-global so the orchestrator, the
//! overlay tracker, and the auto-scan loop can read them cheaply on their hot paths. New fields are
//! forward-compatible: `#[serde(default)]` fills anything missing from a file written by an older
//! build, so adding a toggle never invalidates a user's saved settings.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tauri::Manager;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Automatically apply the locked champion's build on champ-select lock.
    pub auto_apply: bool,
    /// Which parts of a build get imported (applies to BOTH auto-apply and the manual Re-apply).
    pub import_runes: bool,
    pub import_items: bool,
    pub import_spells: bool,
    /// Delete every OTHER app's on-disk item set (Blitz, OP.GG, your own) so ours is guaranteed the
    /// focused one in the in-game shop. Destructive - off by default; ours already sorts to the top
    /// via `priority`, this is the belt-and-suspenders guarantee + shop cleanup.
    pub clear_other_item_sets: bool,
    /// Show the docked overlay over the League client (lobby / champ select).
    pub overlay_on_client: bool,
    /// Show the overlay in-game (Arena augment chips + draggable build modules).
    pub overlay_in_game: bool,
    /// Automatically detect Arena augments on the selection screen (vs. F8 manual scan only).
    pub auto_scan_augments: bool,
    /// Relaunch elevated (UAC prompt) on every start. Needed ONLY when League/Riot itself runs
    /// as administrator - UIPI otherwise hides key-state and blocks capture while the elevated
    /// game has focus, killing Tab-hold and the augment scanner. See elevation.rs.
    pub run_as_admin: bool,
    /// `EnvFilter` directives for the log, e.g. `info`, `debug`, `overlay=trace,mh=debug`.
    /// Applied at startup and live-reloadable from the Diagnostics panel. The `LANTERN_LOG` env
    /// var wins at startup when set. See log/mod.rs.
    pub log_filter: String,
    /// Send the visible lobby/game roster (Riot IDs, team, champion) to the LanternGG server for
    /// player-card stats. Off = cards show only local match history. Disclosed in PRIVACY.md.
    pub player_cards_server: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_apply: true,
            import_runes: true,
            import_items: true,
            import_spells: true,
            clear_other_item_sets: false,
            overlay_on_client: true,
            overlay_in_game: true,
            auto_scan_augments: true,
            run_as_admin: false,
            log_filter: "info".into(),
            player_cards_server: true,
        }
    }
}

fn cell() -> &'static Mutex<Settings> {
    static C: OnceLock<Mutex<Settings>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Settings::default()))
}

/// A clone of the current settings.
pub fn get() -> Settings {
    cell().lock().map(|s| s.clone()).unwrap_or_default()
}

fn set_inner(s: Settings) {
    if let Ok(mut g) = cell().lock() {
        *g = s;
    }
}

// Cheap single-flag reads for the hot loops (overlay tracker / auto-scan) that don't want to clone.
pub fn overlay_on_client() -> bool {
    cell().lock().map(|s| s.overlay_on_client).unwrap_or(true)
}
pub fn overlay_in_game() -> bool {
    cell().lock().map(|s| s.overlay_in_game).unwrap_or(true)
}
pub fn auto_scan_augments() -> bool {
    cell().lock().map(|s| s.auto_scan_augments).unwrap_or(true)
}

fn file_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

// ---- Overlay layout (which in-game modules are pinned and where) ----
//
// Kept in its OWN file/global rather than folded into `Settings`: only the overlay window writes it,
// and the main window's Settings panel writes `Settings` - separate stores mean neither can clobber
// the other's last write. Persisted to disk synchronously (`fs::write`) so it survives a crash or a
// fast quit, unlike the WebView `localStorage` this replaced (which flushes lazily).

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Pos {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayLayout {
    /// Module id -> last dragged position (client px).
    pub module_pos: HashMap<String, Pos>,
    /// Which module ids are currently enabled (shown).
    pub modules_on: Vec<String>,
}

fn layout_cell() -> &'static Mutex<OverlayLayout> {
    static C: OnceLock<Mutex<OverlayLayout>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(OverlayLayout::default()))
}

/// A clone of the current overlay layout.
pub fn get_layout() -> OverlayLayout {
    layout_cell().lock().map(|l| l.clone()).unwrap_or_default()
}

fn layout_file_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("overlay.json"))
}

/// Load the overlay layout from disk into the global (no-op when missing/invalid → defaults).
pub fn load_layout(app: &tauri::AppHandle) {
    if let Some(p) = layout_file_path(app) {
        if let Ok(txt) = std::fs::read_to_string(&p) {
            match serde_json::from_str::<OverlayLayout>(&txt) {
                Ok(l) => {
                    if let Ok(mut g) = layout_cell().lock() {
                        *g = l;
                    }
                    tracing::info!(target: "settings", path = %p.display(), "loaded overlay layout");
                }
                Err(e) => tracing::warn!(target: "settings", error = %e, "overlay layout parse failed; using defaults"),
            }
        }
    }
}

/// Update the global and persist the overlay layout to disk.
pub fn save_layout(app: &tauri::AppHandle, l: OverlayLayout) {
    if let Ok(mut g) = layout_cell().lock() {
        *g = l.clone();
    }
    if let Some(p) = layout_file_path(app) {
        if let Some(dir) = p.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                tracing::warn!(target: "settings", error = %e, dir = %dir.display(), "could not create config dir");
            }
        }
        match serde_json::to_string_pretty(&l) {
            // The WRITE was the unchecked one: a read-only config dir meant the layout silently
            // failed to persist forever, while the only logged failure (serialize) is the one
            // thing that cannot happen.
            Ok(txt) => {
                if let Err(e) = std::fs::write(&p, txt) {
                    tracing::error!(target: "settings", error = %e, path = %p.display(), "overlay layout write FAILED - changes will not persist");
                }
            }
            Err(e) => tracing::error!(target: "settings", error = %e, "overlay layout serialize failed"),
        }
    }
}

/// Load settings from disk into the global (no-op when the file is missing/invalid → defaults).
pub fn load(app: &tauri::AppHandle) {
    if let Some(p) = file_path(app) {
        if let Ok(txt) = std::fs::read_to_string(&p) {
            match serde_json::from_str::<Settings>(&txt) {
                Ok(s) => {
                    set_inner(s);
                    tracing::info!(target: "settings", path = %p.display(), "loaded settings");
                }
                Err(e) => tracing::warn!(target: "settings", error = %e, "settings parse failed; using defaults"),
            }
        }
    }
}

/// Update the global and persist the given settings to disk.
pub fn save(app: &tauri::AppHandle, s: Settings) {
    set_inner(s.clone());
    if let Some(p) = file_path(app) {
        if let Some(dir) = p.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                tracing::warn!(target: "settings", error = %e, dir = %dir.display(), "could not create config dir");
            }
        }
        match serde_json::to_string_pretty(&s) {
            Ok(txt) => {
                if let Err(e) = std::fs::write(&p, txt) {
                    tracing::error!(target: "settings", error = %e, path = %p.display(), "settings write FAILED - changes will not persist");
                }
            }
            Err(e) => tracing::error!(target: "settings", error = %e, "settings serialize failed"),
        }
    }
}
