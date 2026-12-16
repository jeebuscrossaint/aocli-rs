//! Everything kept on disk: the session cookie, cached inputs and puzzle
//! pages, and the answers already tried for each puzzle.

use crate::Result;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `$XDG_*` if set, else `~/<fallback>` (or `%APPDATA%` / `%LOCALAPPDATA%` on Windows).
fn base(xdg: &str, windows: &str, fallback: &str) -> PathBuf {
    let from_env = |k: &str| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) { from_env(windows) } else { from_env(xdg) };
    dir.unwrap_or_else(|| home().join(fallback)).join("aocli")
}

pub fn config_dir() -> PathBuf {
    base("XDG_CONFIG_HOME", "APPDATA", ".config")
}

pub fn cache_dir() -> PathBuf {
    base("XDG_CACHE_HOME", "LOCALAPPDATA", ".cache")
}

fn data_dir() -> PathBuf {
    base("XDG_DATA_HOME", "LOCALAPPDATA", ".local/share")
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
    [session_file(), home().join(".adventofcode.session")]
        .into_iter()
        .find_map(|path| {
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

fn last_path() -> PathBuf {
    data_dir().join("last")
}

/// The puzzle a command last worked on, as `(year, day)`.
pub fn last_puzzle() -> Option<(i32, u32)> {
    let text = read(&last_path())?;
    let (y, d) = text.trim().split_once(' ')?;
    Some((y.parse().ok()?, d.parse().ok()?))
}

/// Remember the puzzle a command worked on. Best effort: a failure here
/// should never stop the command itself.
pub fn save_last(year: i32, day: u32) {
    if last_puzzle() != Some((year, day)) {
        let _ = write(&last_path(), &format!("{year} {day}\n"));
    }
}

pub fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| err!("creating {}: {e}", dir.display()))?;
    }
    fs::write(path, contents).map_err(|e| err!("writing {}: {e}", path.display()))
}

pub fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// What we know about one part of a puzzle from earlier submissions.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct PartState {
    pub correct: Option<String>,
    pub wrong: Vec<String>,
    /// Smallest answer the site called too high.
    pub too_high: Option<i128>,
    /// Largest answer the site called too low.
    pub too_low: Option<i128>,
}

#[derive(Default, Debug, PartialEq)]
pub struct DayState {
    pub parts: [PartState; 2],
}

fn state_path(year: i32, day: u32) -> PathBuf {
    data_dir().join(year.to_string()).join(format!("{day:02}.txt"))
}

impl DayState {
    pub fn load(year: i32, day: u32) -> Self {
        read(&state_path(year, day)).map(|s| Self::decode(&s)).unwrap_or_default()
    }

    pub fn save(&self, year: i32, day: u32) -> Result<()> {
        write(&state_path(year, day), &self.encode())
    }

    /// One fact per line: `<part> <correct|wrong|high|low> <value>`.
    fn encode(&self) -> String {
        let mut out = String::new();
        for (i, p) in self.parts.iter().enumerate() {
            let n = i + 1;
            if let Some(c) = &p.correct {
                out += &format!("{n} correct {c}\n");
            }
            for w in &p.wrong {
                out += &format!("{n} wrong {w}\n");
            }
            if let Some(h) = p.too_high {
                out += &format!("{n} high {h}\n");
            }
            if let Some(l) = p.too_low {
                out += &format!("{n} low {l}\n");
            }
        }
        out
    }

    fn decode(text: &str) -> Self {
        let mut state = Self::default();
        for line in text.lines() {
            let mut it = line.splitn(3, ' ');
            let (Some(part), Some(key), Some(value)) = (it.next(), it.next(), it.next()) else {
                continue;
            };
            let p = match part {
                "1" => &mut state.parts[0],
                "2" => &mut state.parts[1],
                _ => continue,
            };
            match key {
                "correct" => p.correct = Some(value.to_string()),
                "wrong" => p.wrong.push(value.to_string()),
                "high" => p.too_high = value.parse().ok(),
                "low" => p.too_low = value.parse().ok(),
                _ => {}
            }
        }
        state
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
    fn state_round_trip() {
        let mut s = DayState::default();
        s.parts[0].correct = Some("123".into());
        s.parts[1].record_wrong("9 9", false, false);
        s.parts[1].record_wrong("-40", true, false);
        assert_eq!(DayState::decode(&s.encode()), s);
    }

    #[test]
    fn session_cleanup() {
        assert_eq!(clean_session("  session=abc123\n"), "abc123");
        assert_eq!(clean_session("abc123"), "abc123");
    }
}
