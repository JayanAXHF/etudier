//! Wall-clock helpers. All persisted times are unix seconds; "today" is computed in the local
//! timezone. The local UTC offset is captured once at startup (before any thread is spawned),
//! because `time` refuses to read it from a multi-threaded process on Unix.

use std::sync::OnceLock;

use time::{Date, OffsetDateTime, UtcOffset};

static LOCAL_OFFSET: OnceLock<UtcOffset> = OnceLock::new();

/// Call once from `main` before spawning threads. Later calls are ignored.
pub fn init_local_offset() {
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let _ = LOCAL_OFFSET.set(offset);
}

pub fn offset() -> UtcOffset {
    *LOCAL_OFFSET.get().unwrap_or(&UtcOffset::UTC)
}

pub fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

pub fn local_date(ts: i64) -> Date {
    OffsetDateTime::from_unix_timestamp(ts)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
        .to_offset(offset())
        .date()
}

/// Unix timestamp of local midnight at the start of the day containing `ts`.
pub fn day_start(ts: i64) -> i64 {
    local_date(ts)
        .midnight()
        .assume_offset(offset())
        .unix_timestamp()
}

/// Unix timestamp of the end of the local day containing `ts` (exclusive: next midnight).
pub fn day_end(ts: i64) -> i64 {
    day_start(ts) + 86_400
}

/// Short human form of how far away `ts` is from `now`: `now`, `5m`, `3h`, `4d`, `2mo`.
pub fn humanize_until(ts: i64, now: i64) -> String {
    let d = ts - now;
    if d <= 60 {
        return "now".into();
    }
    match d {
        d if d < 3_600 => format!("{}m", d / 60),
        d if d < 86_400 => format!("{}h", d / 3_600),
        d if d < 86_400 * 60 => format!("{}d", d / 86_400),
        d => format!("{}mo", d / (86_400 * 30)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_bounds_wrap_a_timestamp() {
        let t = 1_765_000_000;
        assert!(day_start(t) <= t && t < day_end(t));
        assert_eq!(day_end(t) - day_start(t), 86_400);
    }

    #[test]
    fn humanize_picks_units() {
        assert_eq!(humanize_until(0, 0), "now");
        assert_eq!(humanize_until(600, 0), "10m");
        assert_eq!(humanize_until(7_200, 0), "2h");
        assert_eq!(humanize_until(86_400 * 3, 0), "3d");
        assert_eq!(humanize_until(86_400 * 90, 0), "3mo");
    }
}
