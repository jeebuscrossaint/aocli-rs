//! Working out which puzzle you mean when you give no day and there is no
//! puzzle today: from the folder you are in, the newest file in it with a day
//! in its name (`day05.rs`, `d5.py`, `dayuno.cc`), then the last puzzle used.

use crate::store;
use std::env;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

/// Days worth trying for `year`, best evidence first, each with where it came from.
pub fn candidates(year: i32) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        if let Some(d) = cwd.file_name().and_then(|n| n.to_str()).and_then(day_in_name) {
            out.push((d, "from the folder name".to_string()));
        }
        if let Some((d, name)) = newest_file_day(&cwd) {
            out.push((d, format!("from {name}")));
        }
    }
    if let Some((y, d)) = store::last_puzzle() {
        if y == year {
            out.push((d, "the last puzzle you used".to_string()));
        }
    }
    out
}

/// The most recently changed file in `dir` that names a day.
fn newest_file_day(dir: &Path) -> Option<(u32, String)> {
    let mut best: Option<(SystemTime, u32, String)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten().take(2000) {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let Some(day) = day_in_name(&name) else { continue };
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(t, _, _)| modified > *t) {
            best = Some((modified, day, name));
        }
    }
    best.map(|(_, d, n)| (d, n))
}

/// The day a file or folder name points at: `day05`, `day_5`, `aoc-day-5`,
/// `d05`, `05`, `dayone`, `day-twenty-one`, `dayuno`, `dia_doce`.
pub fn day_in_name(name: &str) -> Option<u32> {
    let stem = name.split('.').next()?.to_lowercase();
    let stem = unaccent(&stem);
    if (1..=2).contains(&stem.len()) && stem.bytes().all(|b| b.is_ascii_digit()) {
        return valid(stem.parse().ok()?);
    }
    let after_d = stem
        .strip_prefix('d')
        .filter(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let rest = match after_d {
        Some(r) => r,
        None => ["day", "dia"]
            .iter()
            .find_map(|w| stem.find(w).map(|i| &stem[i + w.len()..]))?,
    };
    let rest: String = rest.chars().filter(|c| !matches!(c, '_' | '-' | ' ')).collect();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let n = if digits.is_empty() { word_number(&rest)? } else { digits.parse().ok()? };
    valid(n)
}

fn valid(n: u32) -> Option<u32> {
    (1..=25).contains(&n).then_some(n)
}

fn unaccent(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            c => c,
        })
        .collect()
}

const ENGLISH: [&str; 20] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    "twenty",
];
const SPANISH: [&str; 25] = [
    "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once",
    "doce", "trece", "catorce", "quince", "dieciseis", "diecisiete", "dieciocho", "diecinueve",
    "veinte", "veintiuno", "veintidos", "veintitres", "veinticuatro", "veinticinco",
];

/// A number word at the start of `s`, longest match first, so `seventeen`
/// is 17 and not 7.
fn word_number(s: &str) -> Option<u32> {
    let mut words: Vec<(String, u32)> = Vec::new();
    for (i, w) in ENGLISH.iter().enumerate() {
        words.push((w.to_string(), i as u32 + 1));
    }
    for (i, w) in ENGLISH[..5].iter().enumerate() {
        words.push((format!("twenty{w}"), 21 + i as u32));
    }
    for (i, w) in SPANISH.iter().enumerate() {
        words.push((w.to_string(), i as u32 + 1));
    }
    words
        .into_iter()
        .filter(|(w, _)| s.starts_with(w.as_str()))
        .max_by_key(|(w, _)| w.len())
        .map(|(_, n)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_in_names() {
        let cases = [
            ("day05.rs", Some(5)),
            ("day_5.py", Some(5)),
            ("aoc-day-12", Some(12)),
            ("Day3Part2.java", Some(3)),
            ("d07.cc", Some(7)),
            ("09", Some(9)),
            ("dayuno.cc", Some(1)),
            ("dayuno", Some(1)),
            ("DayOne.kt", Some(1)),
            ("day-seventeen.go", Some(17)),
            ("day_twenty_one.rs", Some(21)),
            ("dia_doce.rs", Some(12)),
            ("diaDieciséis.cc", Some(16)),
            ("day26.rs", None),
            ("day0.rs", None),
            ("today.md", None),
            ("input.txt", None),
            ("aoc26", None),
            ("2024", None),
            ("dist", None),
        ];
        for (name, want) in cases {
            assert_eq!(day_in_name(name), want, "{name}");
        }
    }
}
