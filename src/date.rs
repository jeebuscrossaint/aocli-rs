//! Puzzle dates. Advent of Code unlocks each puzzle at midnight US Eastern
//! (UTC-5), so every date check here runs on that clock.

use crate::Result;
use std::time::{SystemTime, UNIX_EPOCH};

pub const FIRST_YEAR: i32 = 2015;
const EASTERN_OFFSET: i64 = -5 * 3600;

/// A moment on the puzzle clock: seconds since 1970-01-01 00:00 Eastern.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub struct Moment(i64);

/// Days from 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (y, m, d)
}

impl Moment {
    pub fn at(y: i32, m: u32, d: u32, h: u32) -> Self {
        Moment(days_from_civil(y, m, d) * 86400 + i64::from(h) * 3600)
    }
    fn ymd(self) -> (i32, u32, u32) {
        civil_from_days(self.0.div_euclid(86400))
    }
}

pub fn now() -> Moment {
    let utc = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Moment(utc + EASTERN_OFFSET)
}

/// Events from 2025 on have 12 days instead of 25.
pub fn max_day(year: i32) -> u32 {
    if year >= 2025 {
        12
    } else {
        25
    }
}

/// The most recent event that has started.
pub fn latest_year(now: Moment) -> i32 {
    let (y, m, _) = now.ymd();
    if m == 12 {
        y
    } else {
        y - 1
    }
}

pub fn resolve_year(year: Option<i32>) -> Result<i32> {
    let latest = latest_year(now());
    let year = year.unwrap_or(latest);
    if !(FIRST_YEAR..=latest).contains(&year) {
        bail!("no event for {year}: Advent of Code runs {FIRST_YEAR}-{latest}");
    }
    Ok(year)
}

/// Today's puzzle, if `year` (default: the latest event) has one today.
pub fn today(year: Option<i32>) -> Option<(i32, u32)> {
    today_at(now(), year)
}

fn today_at(now: Moment, year: Option<i32>) -> Option<(i32, u32)> {
    let year = year.unwrap_or_else(|| latest_year(now));
    let (y, m, d) = now.ymd();
    (y == year && m == 12 && d <= max_day(year)).then_some((year, d))
}

/// Work out which puzzle the user means, and check it exists and is unlocked.
pub fn resolve(year: Option<i32>, day: Option<u32>) -> Result<(i32, u32)> {
    resolve_at(now(), year, day)
}

fn resolve_at(now: Moment, year: Option<i32>, day: Option<u32>) -> Result<(i32, u32)> {
    let year = year.unwrap_or_else(|| latest_year(now));
    if year < FIRST_YEAR {
        bail!("Advent of Code started in {FIRST_YEAR}");
    }
    let max = max_day(year);
    let day = match day {
        Some(d) => d,
        None => match today_at(now, Some(year)) {
            Some((_, d)) => d,
            None => bail!("no puzzle today ({year} has days 1-{max}), so pass a day"),
        },
    };
    if day == 0 || day > max {
        bail!("{year} has days 1-{max}, not day {day}");
    }
    let unlock = Moment::at(year, 12, day, 0);
    if now < unlock {
        bail!("day {day} of {year} unlocks in {}", human(unlock.0 - now.0));
    }
    Ok((year, day))
}

fn human(s: i64) -> String {
    let (days, h, m, sec) = (s / 86400, s % 86400 / 3600, s % 3600 / 60, s % 60);
    if days > 0 {
        format!("{days}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m {sec}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        for z in [-1000, 0, 1, 10957, 20000, 20807, 30000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
    }

    #[test]
    fn defaults_to_today_in_december() {
        assert_eq!(resolve_at(Moment::at(2024, 12, 5, 1), None, None).unwrap(), (2024, 5));
    }

    #[test]
    fn no_default_after_short_event_ends() {
        assert!(resolve_at(Moment::at(2026, 12, 15, 1), None, None).is_err());
        assert_eq!(resolve_at(Moment::at(2026, 12, 15, 1), None, Some(12)).unwrap(), (2026, 12));
    }

    #[test]
    fn outside_december_uses_last_year() {
        assert_eq!(resolve_at(Moment::at(2026, 3, 1, 0), None, Some(4)).unwrap(), (2025, 4));
    }

    #[test]
    fn locked_and_out_of_range() {
        assert!(resolve_at(Moment::at(2026, 12, 3, 23), None, Some(4)).is_err());
        assert!(resolve_at(Moment::at(2026, 12, 4, 0), None, Some(4)).is_ok());
        assert!(resolve_at(Moment::at(2026, 12, 20, 0), Some(2025), Some(13)).is_err());
        assert!(resolve_at(Moment::at(2026, 12, 20, 0), Some(2024), Some(25)).is_ok());
        assert!(resolve_at(Moment::at(2026, 12, 20, 0), Some(2014), Some(1)).is_err());
    }
}
