//! UTC timestamps for the log, with no date crate.
//!
//! `tracing_subscriber::fmt::time::FormatTime` is NOT feature-gated (only the `time`/`chrono`
//! *implementations* are), so a hand-rolled impl lets us keep the no-chrono stance the overlay
//! logger already took. The civil-date math below is Howard Hinnant's `civil_from_days`, moved
//! here from `overlay.rs` along with its tests.
//!
//! Format is `YYYY-MM-DDTHH:MM:SS.mmmZ`. The full date matters because a log can span midnight;
//! the milliseconds matter because the overlay tracker ticks every 16ms and the old 1-second
//! resolution made interleaved lines from three threads impossible to order.

use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since the unix epoch, or 0 if the system clock is before it.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `(year, month, day, hour, minute, second, milli)` in UTC from unix milliseconds.
///
/// Howard Hinnant's civil_from_days, shifted so the era starts on 0000-03-01.
pub fn civil_from_millis(ms: u64) -> (i64, u64, i64, u64, u64, u64, u64) {
    let (secs, milli) = (ms / 1000, ms % 1000);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (h, m, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mth <= 2 { y + 1 } else { y };
    (y, mth as u64, d, h, m, s, milli)
}

/// `YYYYMMDD-HHMMSS` (UTC) from unix seconds - the log file name stamp.
pub fn utc_stamp(secs: u64) -> String {
    let (y, mth, d, h, m, s, _) = civil_from_millis(secs.saturating_mul(1000));
    format!("{y:04}{mth:02}{d:02}-{h:02}{m:02}{s:02}")
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` for right now - used by the panic hook, which must not depend on
/// the subscriber being alive.
pub fn stamp_now() -> String {
    let (y, mth, d, h, m, s, ms) = civil_from_millis(now_ms());
    format!("{y:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}.{ms:03}Z")
}

/// The `FormatTime` impl the fmt layers use.
#[derive(Clone, Copy, Debug, Default)]
pub struct LanternTime;

impl tracing_subscriber::fmt::time::FormatTime for LanternTime {
    fn format_time(&self, w: &mut tracing_subscriber::fmt::format::Writer<'_>) -> std::fmt::Result {
        let (y, mth, d, h, m, s, ms) = civil_from_millis(now_ms());
        write!(w, "{y:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}.{ms:03}Z")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_stamp_matches_known_dates() {
        assert_eq!(utc_stamp(1_751_700_000), "20250705-072000");
        assert_eq!(utc_stamp(951_847_200), "20000229-180000"); // leap day
        assert_eq!(utc_stamp(0), "19700101-000000");
    }

    #[test]
    fn millis_are_carried_and_do_not_disturb_the_date() {
        // 999ms must not roll the second over.
        let (y, mo, d, h, m, s, ms) = civil_from_millis(1_751_700_000_999);
        assert_eq!((y, mo, d, h, m, s, ms), (2025, 7, 5, 7, 20, 0, 999));
        // Exactly on a second boundary.
        let (.., ms) = civil_from_millis(1_751_700_001_000);
        assert_eq!(ms, 0);
        // Epoch.
        assert_eq!(civil_from_millis(0), (1970, 1, 1, 0, 0, 0, 0));
    }
}
