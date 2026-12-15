//! Talking to adventofcode.com. HTTPS goes through the system `curl`, so
//! aocli carries no TLS stack of its own. Request details (including the
//! session cookie) go to curl on stdin, never on the command line where other
//! users could see them in `ps`.

use crate::parse::Verdict;
use crate::Result;
use std::io::Write;
use std::process::{Command, Stdio};

const BASE: &str = "https://adventofcode.com";
/// The site asks automated tools to say who they are.
const USER_AGENT: &str = concat!(
    "github.com/jeebuscrossaint/aocli-rs v",
    env!("CARGO_PKG_VERSION")
);

pub struct Client {
    session: Option<String>,
}

pub fn url(year: i32, day: Option<u32>) -> String {
    match day {
        Some(d) => format!("{BASE}/{year}/day/{d}"),
        None => format!("{BASE}/{year}"),
    }
}

/// Quote a value for a curl config file.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Client {
    pub fn new(session: Option<String>) -> Self {
        Self { session }
    }

    pub fn logged_in(&self) -> bool {
        self.session.is_some()
    }

    fn require_session(&self) -> Result<()> {
        if self.session.is_none() {
            bail!("not logged in. Run `aocli login` first (it asks for your session cookie)");
        }
        Ok(())
    }

    /// Run one request. `form` makes it a POST with those url-encoded fields.
    fn request(&self, url: &str, form: &[(&str, &str)], what: &str) -> Result<String> {
        let mut config = format!(
            "url = {}\nuser-agent = {}\nsilent\nshow-error\nlocation\nmax-time = 30\nwrite-out = \"\\n%{{http_code}}\"\n",
            quote(url),
            quote(USER_AGENT)
        );
        if let Some(s) = &self.session {
            config += &format!("cookie = {}\n", quote(&format!("session={s}")));
        }
        for (k, v) in form {
            config += &format!("data-urlencode = {}\n", quote(&format!("{k}={v}")));
        }

        let mut child = Command::new("curl")
            .args(["--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| err!("aocli needs `curl` installed to reach adventofcode.com ({e})"))?;
        child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(config.as_bytes())?;
        let out = child.wait_with_output()?;
        let body = String::from_utf8_lossy(&out.stdout);
        let (body, code) = body.rsplit_once('\n').unwrap_or(("", &body));
        if !out.status.success() {
            let msg = String::from_utf8_lossy(&out.stderr);
            bail!("could not reach adventofcode.com: {}", msg.trim().trim_start_matches("curl: "));
        }
        match code.trim() {
            "200" => Ok(body.to_string()),
            "400" => bail!(
                "the site rejected your session while getting {what}. It may have expired: run `aocli login`"
            ),
            "404" => bail!("{what} not found (is it unlocked yet?)"),
            other => bail!("adventofcode.com returned HTTP {other} for {what}"),
        }
    }

    pub fn input(&self, year: i32, day: u32) -> Result<String> {
        self.require_session()?;
        let url = format!("{}/input", url(year, Some(day)));
        self.request(&url, &[], &format!("the input for {year} day {day}"))
    }

    pub fn puzzle_page(&self, year: i32, day: u32) -> Result<String> {
        self.request(&url(year, Some(day)), &[], &format!("the puzzle for {year} day {day}"))
    }

    pub fn year_page(&self, year: i32) -> Result<String> {
        self.request(&url(year, None), &[], &format!("the {year} calendar"))
    }

    pub fn submit(&self, year: i32, day: u32, part: u8, answer: &str) -> Result<Verdict> {
        self.require_session()?;
        let url = format!("{}/answer", url(year, Some(day)));
        let level = part.to_string();
        let html = self.request(&url, &[("level", &level), ("answer", answer)], "the submission")?;
        Ok(Verdict::parse(&html))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(quote(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(quote("x\ny"), r#""x\ny""#);
    }
}
