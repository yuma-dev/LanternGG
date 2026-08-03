//! Regression test for the v0.10.0 instant-close crash.
//!
//! `ShellExecuteW("runas")` pumps the Windows message queue while the UAC dialog is up, so a
//! queued webview IPC call reached an `mh_*` command before `setup` had opened the match store.
//! `db()` was `DB.get().expect(...)`, the unwind crossed a Win32 window proc, and the process
//! aborted before the main window ever appeared.
//!
//! `lib.rs::run` now opens the store before the elevation relaunch, which is the actual fix. This
//! asserts the second half: even if some future reordering reintroduces an early access, it must
//! degrade rather than take the app down.
//!
//! Its own binary because the store is a process-global `OnceLock` - reaching it before `init`
//! is a once-per-process condition.

#[test]
fn reading_the_store_before_init_degrades_instead_of_panicking() {
    // Every mh_* command starts here, and this is exactly what the crashing `mh_status` call hit.
    let puuid = tauri_app_lib::store::active_puuid();
    assert!(puuid.is_none(), "an uninitialized store should read as empty, not fail");

    // Still usable afterwards, so the run continues in a degraded but working state.
    tauri_app_lib::store::meta_set("probe", "value");
    assert_eq!(tauri_app_lib::store::meta_get("probe").as_deref(), Some("value"));

    // And the counts helper the diagnostics export uses stays honest about what happened.
    let counts = tauri_app_lib::store::counts();
    assert_eq!(counts["initialized"], serde_json::json!(true));
    assert_eq!(counts["meta"], serde_json::json!(1));
}
