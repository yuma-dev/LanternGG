//! The on-disk log file for one app run: naming, in-run rotation, and retention.
//!
//! One *run* can span several *part* files once it exceeds [`PART_MAX_BYTES`]:
//!
//! ```text
//! %APPDATA%\gg.lantern.app\logs\
//!     lantern-20260801-183147-24188.log        <- part 0
//!     lantern-20260801-183147-24188.001.log    <- part 1
//! ```
//!
//! The pid is in the name for two reasons: two instances can start in the same second (the
//! elevated-relaunch path does exactly that), and it lets us tell a crashed run apart from a
//! clean one when reading a user's log folder.
//!
//! Retention deletes whole RUNS, never individual parts - a truncated run whose tail is missing
//! is worse than no run at all, because you can't tell the truncation from a hang.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Roll to the next part past this size. Big enough that a normal session is one file, small
/// enough that a runaway loop doesn't produce a file no editor will open.
const PART_MAX_BYTES: u64 = 32 * 1024 * 1024;
/// Keep this many runs. A user reporting a bug has usually restarted a few times since.
const KEEP_RUNS: usize = 20;
/// Hard cap on the whole log directory, enforced newest-first after the run cap.
const DIR_MAX_BYTES: u64 = 512 * 1024 * 1024;

const PREFIX: &str = "lantern-";
const SUFFIX: &str = ".log";
/// The panic hook's own file. Never rotated, never pruned, never counted against the caps: it is
/// tiny and it is the one file a user must always be able to hand us.
pub const PANIC_FILE: &str = "lantern-panic.log";

/// `%APPDATA%\gg.lantern.app\logs`, created if missing.
pub fn log_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?)
        .join("gg.lantern.app")
        .join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// The append-only file the writer thread owns. Not `Sync`; only the writer thread touches it.
pub struct RunFile {
    dir: PathBuf,
    /// `<stamp>-<pid>` - identifies this run across its parts.
    run_key: String,
    part: u32,
    file: Option<File>,
    written: u64,
}

impl RunFile {
    /// Open part 0 for this run and prune older runs. Returns a sink that silently discards if
    /// the log directory is unavailable (APPDATA unset, read-only disk) - logging must never be
    /// the reason the app fails to start.
    pub fn open_for_this_run() -> Self {
        match log_dir() {
            Some(dir) => Self::open_in(dir),
            None => Self::disabled(),
        }
    }

    /// Open a run in a specific directory. Split out from [`RunFile::open_for_this_run`] so tests
    /// can drive a temp dir instead of writing into the user's real log folder.
    pub fn open_in(dir: PathBuf) -> Self {
        prune(&dir);
        let secs = super::time::now_ms() / 1000;
        let run_key = format!("{}-{}", super::time::utc_stamp(secs), std::process::id());
        let mut me = Self { dir, run_key, part: 0, file: None, written: 0 };
        me.open_part();
        me
    }

    /// A sink that discards everything - used when the log directory is unavailable (APPDATA
    /// unset, read-only disk). Logging must never be the reason the app fails to start.
    pub fn disabled() -> Self {
        Self { dir: PathBuf::new(), run_key: String::new(), part: 0, file: None, written: 0 }
    }

    /// Path of the part currently being written (`None` if logging to disk is disabled).
    pub fn current_path(&self) -> Option<PathBuf> {
        self.file.as_ref().map(|_| self.dir.join(part_name(&self.run_key, self.part)))
    }

    fn open_part(&mut self) {
        let path = self.dir.join(part_name(&self.run_key, self.part));
        self.file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
        self.written = 0;
    }

    fn roll(&mut self) {
        if let Some(f) = self.file.take() {
            let _ = f.sync_all();
        }
        self.part += 1;
        self.open_part();
    }

    /// Force everything handed to the OS out to the platter. Called only on an explicit
    /// [`super::flush_blocking`], not on the steady-state path.
    pub fn sync(&mut self) {
        if let Some(f) = self.file.as_ref() {
            let _ = f.sync_data();
        }
    }
}

impl Write for RunFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(f) = self.file.as_mut() else { return Ok(buf.len()) };
        // Errors are swallowed on purpose: a full disk must not turn into an error path that
        // itself tries to log. The dropped bytes show up as a gap, which is diagnostic enough.
        let _ = f.write_all(buf);
        self.written += buf.len() as u64;
        if self.written >= PART_MAX_BYTES {
            self.roll();
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(f) = self.file.as_mut() {
            let _ = f.flush();
        }
        Ok(())
    }
}

fn part_name(run_key: &str, part: u32) -> String {
    if part == 0 {
        format!("{PREFIX}{run_key}{SUFFIX}")
    } else {
        format!("{PREFIX}{run_key}.{part:03}{SUFFIX}")
    }
}

/// `lantern-20260801-183147-24188.001.log` -> `Some("20260801-183147-24188")`.
///
/// Returns `None` for the panic file and for anything we didn't write, so a stray file in the
/// folder is never deleted.
fn run_key_of(name: &str) -> Option<String> {
    if name == PANIC_FILE {
        return None;
    }
    let stem = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    // Strip a `.NNN` part suffix if present.
    let key = match stem.rsplit_once('.') {
        Some((head, tail)) if tail.len() == 3 && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => stem,
    };
    // `<YYYYMMDD-HHMMSS>-<pid>`: three dash-separated fields, all digits.
    let mut it = key.split('-');
    let (date, time, pid) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || date.len() != 8 || time.len() != 6 {
        return None;
    }
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (all_digits(date) && all_digits(time) && all_digits(pid)).then(|| key.to_string())
}

/// Delete the oldest runs until at most `KEEP_RUNS` remain and the directory is under
/// `DIR_MAX_BYTES`. Also removes `overlay-*.log` left by the pre-tracing logger.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };

    // (run_key, [(path, size)]) - grouped so we can delete by run.
    let mut runs: Vec<(String, Vec<(PathBuf, u64)>)> = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };

        // Legacy files from the overlay-only logger this module replaced.
        if name.starts_with("overlay-") && name.ends_with(SUFFIX) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let Some(key) = run_key_of(name) else { continue };
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        match runs.iter_mut().find(|(k, _)| *k == key) {
            Some((_, parts)) => parts.push((path, size)),
            None => runs.push((key, vec![(path, size)])),
        }
    }

    // Run keys start with `YYYYMMDD-HHMMSS`, so lexicographic descending is newest first.
    runs.sort_by(|a, b| b.0.cmp(&a.0));

    let mut kept_bytes = 0u64;
    for (i, (_, parts)) in runs.iter().enumerate() {
        let run_bytes: u64 = parts.iter().map(|(_, s)| *s).sum();
        // The +1 leaves room for the run we are about to create.
        let over_count = i + 1 >= KEEP_RUNS;
        let over_size = kept_bytes + run_bytes > DIR_MAX_BYTES;
        if over_count || over_size {
            for (p, _) in parts {
                let _ = std::fs::remove_file(p);
            }
        } else {
            kept_bytes += run_bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_key_parses_parts_and_rejects_strangers() {
        assert_eq!(run_key_of("lantern-20260801-183147-24188.log").as_deref(), Some("20260801-183147-24188"));
        assert_eq!(run_key_of("lantern-20260801-183147-24188.001.log").as_deref(), Some("20260801-183147-24188"));
        // Same run, different part -> same key, which is what groups them.
        assert_eq!(run_key_of("lantern-20260801-183147-24188.012.log"), run_key_of("lantern-20260801-183147-24188.log"));

        assert_eq!(run_key_of(PANIC_FILE), None);
        assert_eq!(run_key_of("overlay-20260801-183147.log"), None);
        assert_eq!(run_key_of("notes.txt"), None);
        assert_eq!(run_key_of("lantern-nope.log"), None);
        assert_eq!(run_key_of("lantern-2026-183147-24188.log"), None); // short date
        assert_eq!(run_key_of("lantern-20260801-183147-24188-extra.log"), None);
    }

    #[test]
    fn part_names_sort_within_a_run() {
        let k = "20260801-183147-24188";
        assert_eq!(part_name(k, 0), "lantern-20260801-183147-24188.log");
        assert_eq!(part_name(k, 7), "lantern-20260801-183147-24188.007.log");
        // Every part maps back to the run it belongs to.
        for p in [0, 1, 42, 999] {
            assert_eq!(run_key_of(&part_name(k, p)).as_deref(), Some(k));
        }
    }

    #[test]
    fn prune_keeps_newest_runs_whole_and_drops_older_ones() {
        let dir = std::env::temp_dir().join(format!("lanterngg-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 25 runs, each two parts, oldest first.
        for i in 0..25u32 {
            let key = format!("2026080{}-18{:04}-{i}", i / 10, i);
            for part in 0..2 {
                std::fs::write(dir.join(part_name(&key, part)), b"x").unwrap();
            }
        }
        std::fs::write(dir.join(PANIC_FILE), b"panic").unwrap();
        std::fs::write(dir.join("overlay-20260101-000000.log"), b"legacy").unwrap();
        std::fs::write(dir.join("unrelated.txt"), b"keep me").unwrap();

        prune(&dir);

        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();

        // KEEP_RUNS - 1 survivors (room reserved for the run about to start), both parts each.
        let surviving_runs: std::collections::HashSet<_> =
            names.iter().filter_map(|n| run_key_of(n)).collect();
        assert_eq!(surviving_runs.len(), KEEP_RUNS - 1);
        for key in &surviving_runs {
            assert!(names.contains(&part_name(key, 0)), "part 0 of {key} was deleted without part 1");
            assert!(names.contains(&part_name(key, 1)), "part 1 of {key} was deleted without part 0");
        }
        assert!(names.contains(&PANIC_FILE.to_string()), "panic log must never be pruned");
        assert!(names.contains(&"unrelated.txt".to_string()), "foreign files must not be touched");
        assert!(!names.iter().any(|n| n.starts_with("overlay-")), "legacy logs should be swept");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
