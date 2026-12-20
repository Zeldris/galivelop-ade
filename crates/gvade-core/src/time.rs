//! How long ago something happened, as a unit and a count (Q-90). The words are the interface's.

use std::time::SystemTime;

/// The unit of a [`RelativeTime`]. A week is 7 days, a month 30 and a year 365.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeUnit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

/// An age in whole units of the largest unit that fits in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelativeTime {
    pub unit: TimeUnit,
    pub count: u64,
}

/// How long before `now` `then` was. A time after `now` (a commit from a machine whose clock runs ahead) is zero
/// seconds old.
pub fn relative_time(then: SystemTime, now: SystemTime) -> RelativeTime {
    const DAY: u64 = 24 * 60 * 60;
    const UNITS: [(TimeUnit, u64); 6] = [
        (TimeUnit::Year, 365 * DAY),
        (TimeUnit::Month, 30 * DAY),
        (TimeUnit::Week, 7 * DAY),
        (TimeUnit::Day, DAY),
        (TimeUnit::Hour, 60 * 60),
        (TimeUnit::Minute, 60),
    ];
    let age = now
        .duration_since(then)
        .map_or(0, |between| between.as_secs());
    let (unit, length) = UNITS
        .into_iter()
        .find(|(_, length)| age >= *length)
        .unwrap_or((TimeUnit::Second, 1));
    RelativeTime {
        unit,
        count: age / length,
    }
}
