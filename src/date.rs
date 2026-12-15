//! Puzzle dates. Advent of Code unlocks each puzzle at midnight US Eastern
//! (UTC-5), so every date check here runs on that clock.

use anyhow::{bail, Result};
use chrono::{DateTime, Datelike, Duration, FixedOffset, TimeZone, Utc};

pub const FIRST_YEAR: i32 = 2015;

fn eastern() -> FixedOffset {
    FixedOffset::west_opt(5 * 3600).expect("valid offset")
}

pub fn now() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&eastern())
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
pub fn latest_year(now: DateTime<FixedOffset>) -> i32 {
    if now.month() == 12 {
        now.year()
    } else {
        now.year() - 1
    }
}

fn unlock_time(year: i32, day: u32) -> DateTime<FixedOffset> {
    eastern()
        .with_ymd_and_hms(year, 12, day, 0, 0, 0)
        .single()
        .expect("valid date")
}

/// Work out which puzzle the user means, and check it exists and is unlocked.
pub fn resolve(year: Option<i32>, day: Option<u32>) -> Result<(i32, u32)> {
    resolve_at(now(), year, day)
}

pub fn resolve_year(year: Option<i32>) -> Result<i32> {
    let now = now();
    let year = year.unwrap_or_else(|| latest_year(now));
    if year < FIRST_YEAR || year > latest_year(now) {
        bail!(
            "no event for {year}: Advent of Code runs {FIRST_YEAR}-{}",
            latest_year(now)
        );
    }
    Ok(year)
}

fn resolve_at(now: DateTime<FixedOffset>, year: Option<i32>, day: Option<u32>) -> Result<(i32, u32)> {
    let year = year.unwrap_or_else(|| latest_year(now));
    if year < FIRST_YEAR {
        bail!("Advent of Code started in {FIRST_YEAR}");
    }
    let max = max_day(year);
    let day = match day {
        Some(d) => d,
        None => {
            let today = now.day();
            if now.year() == year && now.month() == 12 && today <= max {
                today
            } else {
                bail!(
                    "no puzzle today, so pass a day: `aocli view 3` or `aocli view 3 -y {year}` \
                     ({year} has days 1-{max})"
                );
            }
        }
    };
    if day == 0 || day > max {
        bail!("{year} has days 1-{max}, not day {day}");
    }
    let unlock = unlock_time(year, day);
    if now < unlock {
        let left = unlock - now;
        bail!("day {day} of {year} unlocks in {}", human(left));
    }
    Ok((year, day))
}

fn human(d: Duration) -> String {
    let s = d.num_seconds().max(0);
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

    fn at(y: i32, mo: u32, d: u32, h: u32) -> DateTime<FixedOffset> {
        eastern().with_ymd_and_hms(y, mo, d, h, 0, 0).unwrap()
    }

    #[test]
    fn defaults_to_today_in_december() {
        assert_eq!(resolve_at(at(2024, 12, 5, 1), None, None).unwrap(), (2024, 5));
    }

    #[test]
    fn no_default_after_short_event_ends() {
        assert!(resolve_at(at(2026, 12, 15, 1), None, None).is_err());
        assert_eq!(resolve_at(at(2026, 12, 15, 1), None, Some(12)).unwrap(), (2026, 12));
    }

    #[test]
    fn outside_december_uses_last_year() {
        assert_eq!(resolve_at(at(2026, 3, 1, 0), None, Some(4)).unwrap(), (2025, 4));
    }

    #[test]
    fn locked_and_out_of_range() {
        assert!(resolve_at(at(2026, 12, 3, 23), None, Some(4)).is_err());
        assert!(resolve_at(at(2026, 12, 4, 0), None, Some(4)).is_ok());
        assert!(resolve_at(at(2026, 12, 20, 0), Some(2025), Some(13)).is_err());
        assert!(resolve_at(at(2026, 12, 20, 0), Some(2024), Some(25)).is_ok());
        assert!(resolve_at(at(2026, 12, 20, 0), Some(2014), Some(1)).is_err());
    }
}
