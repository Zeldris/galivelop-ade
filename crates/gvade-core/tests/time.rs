//! How long ago a commit was, as a unit and a count.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gvade_core::time::{RelativeTime, TimeUnit, relative_time};

fn ago(seconds: u64) -> (TimeUnit, u64) {
    let then = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let RelativeTime { unit, count } = relative_time(then, then + Duration::from_secs(seconds));
    (unit, count)
}

#[test]
fn each_unit_starts_at_its_boundary_and_counts_whole_units() {
    use TimeUnit::*;
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    for (seconds, expected) in [
        (0, (Second, 0)),
        (MINUTE - 1, (Second, 59)),
        (MINUTE, (Minute, 1)),
        (HOUR - 1, (Minute, 59)),
        (HOUR, (Hour, 1)),
        (DAY - 1, (Hour, 23)),
        (DAY, (Day, 1)),
        (7 * DAY - 1, (Day, 6)),
        (7 * DAY, (Week, 1)),
        (30 * DAY - 1, (Week, 4)),
        (30 * DAY, (Month, 1)),
        (365 * DAY - 1, (Month, 12)),
        (365 * DAY, (Year, 1)),
        (800 * DAY, (Year, 2)),
    ] {
        assert_eq!(ago(seconds), expected, "{seconds} s");
    }
}

#[test]
fn a_commit_in_the_future_is_zero_seconds_old() {
    let now = SystemTime::now();
    for ahead in [Duration::from_millis(1), Duration::from_secs(400 * 86_400)] {
        assert_eq!(
            relative_time(now + ahead, now),
            RelativeTime {
                unit: TimeUnit::Second,
                count: 0
            }
        );
    }
}
