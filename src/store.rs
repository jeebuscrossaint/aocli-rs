//! Everything kept on disk: the session cookie, cached inputs and puzzle
//! pages, and the answers already tried for each puzzle.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn home_subdir(base: Option<PathBuf>, fallback: &str) -> PathBuf {
    base.unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(fallback)
    })
    .join("aocli")
}

pub fn config_dir() -> PathBuf {
    home_subdir(dirs::config_dir(), ".config")
}

pub fn cache_dir() -> PathBuf {
    home_subdir(dirs::cache_dir(), ".cache")
}

fn data_dir() -> PathBuf {
    home_subdir(dirs::data_dir(), ".local/share")
}

pub fn session_file() -> PathBuf {
    config_dir().join("session")
}

pub fn day_cache(year: i32, day: u32) -> PathBuf {
    cache_dir().join(year.to_string()).join(format!("{day:02}"))
}

/// Where a session came from, for `aocli status`.
pub enum SessionSource {
    Flag,
    File(PathBuf),
}

pub fn clean_session(raw: &str) -> String {
    let s = raw.trim();
    s.strip_prefix("session=").unwrap_or(s).trim().to_string()
}

/// The session from --session / AOC_SESSION, then our config file, then the
/// `~/.adventofcode.session` file other AoC tools use.
pub fn find_session(flag: Option<&str>) -> Option<(String, SessionSource)> {
    if let Some(s) = flag.map(clean_session).filter(|s| !s.is_empty()) {
        return Some((s, SessionSource::Flag));
    }
    let mut candidates = vec![session_file()];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".adventofcode.session"));
    }
    candidates.into_iter().find_map(|path| {
        let s = clean_session(&fs::read_to_string(&path).ok()?);
        (!s.is_empty()).then_some((s, SessionSource::File(path)))
    })
}

pub fn save_session(session: &str) -> Result<PathBuf> {
    let path = session_file();
    write(&path, session)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(path)
}

pub fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    fs::write(path, contents).with_context(|| format!("writing {}", path.display()))
}

pub fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// What we know about one part of a puzzle from earlier submissions.
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct PartState {
    pub correct: Option<String>,
    #[serde(default)]
    pub wrong: Vec<String>,
    /// Smallest answer the site called too high.
    pub too_high: Option<i128>,
    /// Largest answer the site called too low.
    pub too_low: Option<i128>,
}

#[derive(Default, Serialize, Deserialize, Debug)]
pub struct DayState {
    pub parts: [PartState; 2],
}

fn state_path(year: i32, day: u32) -> PathBuf {
    data_dir().join(year.to_string()).join(format!("{day:02}.json"))
}

impl DayState {
    pub fn load(year: i32, day: u32) -> Self {
        read(&state_path(year, day))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, year: i32, day: u32) -> Result<()> {
        write(&state_path(year, day), &serde_json::to_string_pretty(self)?)
    }

    /// Record the answers shown on the puzzle page ("Your puzzle answer was").
    pub fn sync_answers(&mut self, answers: &[String]) {
        for (part, answer) in self.parts.iter_mut().zip(answers) {
            part.correct = Some(answer.clone());
        }
    }
}

impl PartState {
    /// A reason not to send this answer, if we already know it is wrong.
    pub fn known_wrong(&self, answer: &str) -> Option<String> {
        if self.wrong.iter().any(|w| w == answer) {
            return Some(format!("you already tried {answer} and it was wrong"));
        }
        let n: i128 = answer.parse().ok()?;
        if let Some(high) = self.too_high.filter(|&h| n >= h) {
            return Some(format!("{high} was already too high, so {answer} is too"));
        }
        if let Some(low) = self.too_low.filter(|&l| n <= l) {
            return Some(format!("{low} was already too low, so {answer} is too"));
        }
        None
    }

    pub fn record_wrong(&mut self, answer: &str, too_high: bool, too_low: bool) {
        if !self.wrong.iter().any(|w| w == answer) {
            self.wrong.push(answer.to_string());
        }
        if let Ok(n) = answer.parse::<i128>() {
            if too_high {
                self.too_high = Some(self.too_high.map_or(n, |h| h.min(n)));
            }
            if too_low {
                self.too_low = Some(self.too_low.map_or(n, |l| l.max(n)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_block_repeat_guesses() {
        let mut p = PartState::default();
        p.record_wrong("100", true, false);
        p.record_wrong("10", false, true);
        p.record_wrong("abc", false, false);
        assert!(p.known_wrong("150").is_some());
        assert!(p.known_wrong("100").is_some());
        assert!(p.known_wrong("5").is_some());
        assert!(p.known_wrong("abc").is_some());
        assert!(p.known_wrong("50").is_none());
        p.record_wrong("80", true, false);
        assert!(p.known_wrong("90").is_some());
    }

    #[test]
    fn session_cleanup() {
        assert_eq!(clean_session("  session=abc123\n"), "abc123");
        assert_eq!(clean_session("abc123"), "abc123");
    }
}
