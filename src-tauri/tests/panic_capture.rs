//! The bug that motivated the logging system: the app started and instantly closed, and left
//! nothing on disk at all.
//!
//! This runs as its own process (integration tests are separate binaries), so it can point
//! `APPDATA` at a scratch directory and drive the real `log::init()` end to end - including the
//! global subscriber, the async file sink, and the panic hook. A unit test could not do that
//! without polluting the user's actual log folder or fighting another test over the global
//! subscriber.

use std::time::Duration;

#[test]
fn a_panic_in_a_background_thread_is_recorded_on_disk() {
    let scratch = std::env::temp_dir().join(format!("lanterngg-panictest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    // init() derives the log directory from APPDATA. Safe here: this binary runs only this test.
    std::env::set_var("APPDATA", &scratch);
    // Force a level that keeps everything, independent of whatever the developer has exported.
    std::env::set_var("LANTERN_LOG", "trace");

    tauri_app_lib::log::init();

    // A panic on a named worker - the shape that used to kill a subsystem silently while the app
    // carried on looking healthy.
    let worker = std::thread::Builder::new()
        .name("test-worker".into())
        .spawn(|| panic!("deliberate test panic: the augment scanner exploded"))
        .unwrap();
    assert!(worker.join().is_err(), "the thread should have panicked");

    assert!(
        tauri_app_lib::log::flush_blocking(Duration::from_secs(5)),
        "flush_blocking must confirm the panic reached disk"
    );

    let logs = scratch.join("gg.lantern.app").join("logs");

    // 1. The dedicated panic file: the one a user can always be told to send. It must exist even
    //    though the normal sink is asynchronous.
    let panic_file = std::fs::read_to_string(logs.join("lantern-panic.log"))
        .expect("lantern-panic.log should exist after a panic");
    assert!(panic_file.contains("deliberate test panic"), "payload missing:\n{panic_file}");
    assert!(panic_file.contains("test-worker"), "thread name missing:\n{panic_file}");
    assert!(panic_file.contains("panic_capture.rs"), "panic location missing:\n{panic_file}");

    // 2. The run log, so the panic also sits in context next to whatever led up to it.
    let run_log: String = std::fs::read_dir(&logs)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("lantern-2"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
        .collect();
    assert!(run_log.contains("LanternGG starting"), "session header missing:\n{run_log}");
    assert!(run_log.contains("PANIC"), "panic missing from the run log:\n{run_log}");
    // The session header must come first - that is the whole point of initializing before
    // anything that can fail.
    let header_at = run_log.find("LanternGG starting").unwrap();
    let panic_at = run_log.find("PANIC").unwrap();
    assert!(header_at < panic_at, "the session header should precede any failure");

    tauri_app_lib::log::shutdown();
    let _ = std::fs::remove_dir_all(&scratch);
}
