//! Live filter reload and flood suppression, against a real global subscriber.
//!
//! Both behaviours are the kind that only break in production: the filter has the reload layer,
//! the callsite interest cache and the static max-level fast path all interacting, and the rate
//! limiter's correctness depends on the dispatcher NOT having its recursion guard under a global
//! subscriber. A `with_default` test would pass for the wrong reasons, so this is its own binary.
//!
//! One test function, because a process can install the global subscriber only once.

use std::time::Duration;

fn read_log(scratch: &std::path::Path) -> String {
    tauri_app_lib::log::flush_blocking(Duration::from_secs(5));
    let logs = scratch.join("gg.lantern.app").join("logs");
    std::fs::read_dir(&logs)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("lantern-2"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
        .collect()
}

#[test]
fn filter_reloads_live_and_floods_collapse() {
    let scratch = std::env::temp_dir().join(format!("lanterngg-runtime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    std::env::set_var("APPDATA", &scratch);
    std::env::set_var("LANTERN_LOG", "info");

    tauri_app_lib::log::init();

    // ---- live filter reload -------------------------------------------------------------
    // Raising the level must take effect without a restart. Restarting to turn on debug logging
    // is how you lose the reproduction you were about to capture.

    tracing::debug!(target: "overlay", "debug-before-reload");
    tracing::info!(target: "overlay", "info-before-reload");
    let before = read_log(&scratch);
    assert!(before.contains("info-before-reload"), "info should pass the default filter");
    assert!(
        !before.contains("debug-before-reload"),
        "debug must be filtered out at the default level:\n{before}"
    );

    tauri_app_lib::log::set_filter("overlay=debug").expect("valid directives should apply");
    assert_eq!(tauri_app_lib::log::filter_string(), "overlay=debug");

    tracing::debug!(target: "overlay", "debug-after-reload");
    tracing::debug!(target: "mh::sync", "other-target-still-filtered");
    let after = read_log(&scratch);
    assert!(
        after.contains("debug-after-reload"),
        "the reload must reach the file sink with no restart:\n{after}"
    );
    assert!(
        !after.contains("other-target-still-filtered"),
        "a per-target directive must not raise every target:\n{after}"
    );

    // Bad directives are reported, not silently swallowed, and leave the old filter in place.
    assert!(tauri_app_lib::log::set_filter("=::nonsense::=").is_err());
    assert_eq!(tauri_app_lib::log::filter_string(), "overlay=debug");

    // ---- explicit throttling ------------------------------------------------------------
    // The shape of the line that produced 71,120 of 71,752 lines in one 23-minute log.

    for _ in 0..5_000 {
        tauri_app_lib::info_every!(
            Duration::from_secs(30),
            target: "overlay",
            "re-shown (OS had hidden it)"
        );
    }
    let throttled = read_log(&scratch);
    let reshown = throttled.matches("re-shown (OS had hidden it)").count();
    assert_eq!(reshown, 1, "5000 calls in one window should emit once, got {reshown}");
    assert!(
        throttled.contains("skipped=0"),
        "the emitted line should carry the suppression count:\n{throttled}"
    );

    // ---- global backstop ----------------------------------------------------------------
    // A hot line nobody thought to wrap must still not be able to fill the disk. 20/sec cap.

    let before_flood = read_log(&scratch).matches("unguarded hot line").count();
    for i in 0..2_000 {
        tracing::info!(target: "overlay", i, "unguarded hot line");
    }
    let flooded = read_log(&scratch).matches("unguarded hot line").count() - before_flood;
    assert!(
        flooded <= 40,
        "the backstop should cap a 2000-event burst to roughly 20/sec, got {flooded}"
    );
    assert!(flooded > 0, "the backstop must not silence the callsite entirely");

    tauri_app_lib::log::shutdown();
    let _ = std::fs::remove_dir_all(&scratch);
}
