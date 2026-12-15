//! Talking to adventofcode.com and reading what it sends back.

use anyhow::{anyhow, bail, Result};
use scraper::{ElementRef, Html, Selector};
use std::time::Duration;

const BASE: &str = "https://adventofcode.com";
/// The site asks automated tools to say who they are.
const USER_AGENT: &str = concat!(
    "github.com/jeebuscrossaint/aocli-rs v",
    env!("CARGO_PKG_VERSION")
);

pub struct Client {
    agent: ureq::Agent,
    session: Option<String>,
}

pub fn url(year: i32, day: Option<u32>) -> String {
    match day {
        Some(d) => format!("{BASE}/{year}/day/{d}"),
        None => format!("{BASE}/{year}"),
    }
}

impl Client {
    pub fn new(session: Option<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .build();
        Self { agent, session }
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

    fn with_cookie(&self, req: ureq::Request) -> ureq::Request {
        match &self.session {
            Some(s) => req.set("Cookie", &format!("session={s}")),
            None => req,
        }
    }

    fn finish(&self, res: Result<ureq::Response, ureq::Error>, what: &str) -> Result<String> {
        match res {
            Ok(r) => Ok(r.into_string()?),
            Err(ureq::Error::Status(400, _)) => Err(anyhow!(
                "the site rejected your session while getting {what}. It may have expired: run `aocli login`"
            )),
            Err(ureq::Error::Status(404, _)) => Err(anyhow!("{what} not found (is it unlocked yet?)")),
            Err(ureq::Error::Status(code, _)) => Err(anyhow!("adventofcode.com returned HTTP {code} for {what}")),
            Err(e) => Err(anyhow!("could not reach adventofcode.com: {e}")),
        }
    }

    fn get(&self, url: &str, what: &str) -> Result<String> {
        let res = self.with_cookie(self.agent.get(url)).call();
        self.finish(res, what)
    }

    pub fn input(&self, year: i32, day: u32) -> Result<String> {
        self.require_session()?;
        let url = format!("{}/input", url(year, Some(day)));
        self.get(&url, &format!("the input for {year} day {day}"))
    }

    pub fn puzzle_page(&self, year: i32, day: u32) -> Result<String> {
        self.get(&url(year, Some(day)), &format!("the puzzle for {year} day {day}"))
    }

    pub fn year_page(&self, year: i32) -> Result<String> {
        self.get(&url(year, None), &format!("the {year} calendar"))
    }

    pub fn submit(&self, year: i32, day: u32, part: u8, answer: &str) -> Result<Verdict> {
        self.require_session()?;
        let url = format!("{}/answer", url(year, Some(day)));
        let level = part.to_string();
        let req = self.with_cookie(self.agent.post(&url));
        let res = req.send_form(&[("level", level.as_str()), ("answer", answer)]);
        let html = self.finish(res, "the submission")?;
        Ok(Verdict::parse(&html))
    }
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn text_of(el: ElementRef) -> String {
    el.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Correct answers shown under a solved puzzle, in part order.
pub fn page_answers(html: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let code = sel("code");
    doc.select(&sel("main > p"))
        .filter(|p| text_of(*p).starts_with("Your puzzle answer was"))
        .filter_map(|p| p.select(&code).next().map(text_of))
        .collect()
}

/// Logged-in user name and star count, read from any event page.
pub fn page_user(html: &str) -> Option<(String, String)> {
    let doc = Html::parse_document(html);
    let user = doc.select(&sel("div.user")).next()?;
    let stars = user
        .select(&sel(".star-count"))
        .next()
        .map(text_of)
        .unwrap_or_else(|| "0*".into());
    let name = user
        .children()
        .filter_map(|c| c.value().as_text().map(|t| t.trim().to_string()))
        .find(|t| !t.is_empty())
        .unwrap_or_else(|| "(anonymous)".into());
    Some((name, stars))
}

/// Stars per day from the calendar page: index 0 is day 1.
pub fn calendar_stars(html: &str, max_day: u32) -> Vec<u8> {
    let doc = Html::parse_document(html);
    let mut stars = vec![0u8; max_day as usize];
    for a in doc.select(&sel("main a")) {
        let el = a.value();
        let Some(day) = el
            .classes()
            .find_map(|c| c.strip_prefix("calendar-day")?.parse::<usize>().ok())
        else {
            continue;
        };
        let label = el.attr("aria-label").unwrap_or("").to_lowercase();
        let n = if el.has_class("calendar-verycomplete", scraper::CaseSensitivity::CaseSensitive)
            || label.contains("two stars")
        {
            2
        } else if el.has_class("calendar-complete", scraper::CaseSensitivity::CaseSensitive)
            || label.contains("one star")
        {
            1
        } else {
            0
        };
        if (1..=stars.len()).contains(&day) {
            stars[day - 1] = n;
        }
    }
    stars
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Correct(String),
    Wrong { too_high: bool, too_low: bool, message: String },
    TooSoon(String),
    WrongLevel(String),
    Unknown(String),
}

impl Verdict {
    pub fn parse(html: &str) -> Self {
        let doc = Html::parse_document(html);
        let message = doc
            .select(&sel("main article"))
            .next()
            .map(text_of)
            .unwrap_or_else(|| text_of(doc.root_element()));
        let message = match message.find("[Return to") {
            Some(i) => message[..i].trim().to_string(),
            None => message,
        };
        if message.contains("That's the right answer") {
            Verdict::Correct(message)
        } else if message.contains("That's not the right answer") {
            Verdict::Wrong {
                too_high: message.contains("too high"),
                too_low: message.contains("too low"),
                message,
            }
        } else if message.contains("You gave an answer too recently") {
            Verdict::TooSoon(message)
        } else if message.contains("You don't seem to be solving the right level") {
            Verdict::WrongLevel(message)
        } else {
            Verdict::Unknown(message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(article: &str) -> String {
        format!("<html><body><main><article>{article}</article></main></body></html>")
    }

    #[test]
    fn verdicts() {
        let v = Verdict::parse(&wrap("<p>That's not the right answer; your answer is too high. Please wait one minute. [Return to Day 1]</p>"));
        assert!(matches!(v, Verdict::Wrong { too_high: true, too_low: false, .. }));
        let v = Verdict::parse(&wrap("<p>That's the right answer! You are one gold star closer.</p>"));
        assert!(matches!(v, Verdict::Correct(_)));
        let v = Verdict::parse(&wrap("<p>You gave an answer too recently; you have 41s left to wait.</p>"));
        assert!(matches!(v, Verdict::TooSoon(_)));
        let v = Verdict::parse(&wrap("<p>You don't seem to be solving the right level.  Did you already complete it?</p>"));
        assert!(matches!(v, Verdict::WrongLevel(_)));
    }

    #[test]
    fn answers_and_user() {
        let html = r#"<html><body><header><div class="user">jeebus <span class="star-count">24*</span></div></header>
        <main><article class="day-desc"><h2>--- Day 1 ---</h2></article>
        <p>Your puzzle answer was <code>1234</code>.</p>
        <article class="day-desc"><h2 id="part2">--- Part Two ---</h2></article>
        <p>Your puzzle answer was <code>5678</code>.</p></main></body></html>"#;
        assert_eq!(page_answers(html), vec!["1234", "5678"]);
        assert_eq!(page_user(html), Some(("jeebus".into(), "24*".into())));
    }

    #[test]
    fn calendar() {
        let html = r#"<main><pre><a aria-label="Day 1, two stars" class="calendar-day1 calendar-verycomplete">x</a>
        <a aria-label="Day 2, one star" class="calendar-day2 calendar-complete">x</a>
        <a aria-label="Day 3" class="calendar-day3">x</a></pre></main>"#;
        assert_eq!(calendar_stars(html, 4), vec![2, 1, 0, 0]);
    }
}
