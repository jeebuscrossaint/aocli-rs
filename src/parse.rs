//! Reading what adventofcode.com sends back: answers, the user, the calendar,
//! and submission verdicts.

use crate::html::{self, Element, Node};

/// All descendant text with runs of whitespace collapsed to one space.
fn text_of(el: &Element) -> String {
    el.text().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Correct answers shown under a solved puzzle, in part order.
pub fn page_answers(html: &str) -> Vec<String> {
    let doc = html::parse(html);
    doc.find_all(|e| e.is("main"))
        .into_iter()
        .flat_map(|main| main.elements().filter(|e| e.is("p")))
        .filter(|p| text_of(p).starts_with("Your puzzle answer was"))
        .filter_map(|p| p.find(|e| e.is("code")).map(text_of))
        .collect()
}

/// Logged-in user name and star count, read from any event page.
pub fn page_user(html: &str) -> Option<(String, String)> {
    let doc = html::parse(html);
    let user = doc.find(|e| e.is("div") && e.has_class("user"))?;
    let stars = user
        .find(|e| e.has_class("star-count"))
        .map(text_of)
        .unwrap_or_else(|| "0*".into());
    let name = user
        .children
        .iter()
        .filter_map(|c| match c {
            Node::Text(t) => Some(t.trim().to_string()),
            Node::Element(_) => None,
        })
        .find(|t| !t.is_empty())
        .unwrap_or_else(|| "(anonymous)".into());
    Some((name, stars))
}

/// Stars per day from the calendar page: index 0 is day 1.
pub fn calendar_stars(html: &str, max_day: u32) -> Vec<u8> {
    let doc = html::parse(html);
    let mut stars = vec![0u8; max_day as usize];
    let links = doc
        .find_all(|e| e.is("main"))
        .into_iter()
        .flat_map(|main| main.find_all(|e| e.is("a")));
    for a in links {
        let Some(day) = a
            .classes()
            .find_map(|c| c.strip_prefix("calendar-day")?.parse::<usize>().ok())
        else {
            continue;
        };
        let label = a.attr("aria-label").unwrap_or("").to_lowercase();
        let n = if a.has_class("calendar-verycomplete") || label.contains("two stars") {
            2
        } else if a.has_class("calendar-complete") || label.contains("one star") {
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
        let doc = html::parse(html);
        let message = doc
            .find_all(|e| e.is("main"))
            .into_iter()
            .find_map(|main| main.find(|e| e.is("article")))
            .map(text_of)
            .unwrap_or_else(|| text_of(&doc));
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
        if let Verdict::Wrong { message, .. } = v {
            assert_eq!(message, "That's not the right answer; your answer is too high. Please wait one minute.");
        }
        let v = Verdict::parse(&wrap("<p>That's the right answer! You are one gold star closer.</p>"));
        assert!(matches!(v, Verdict::Correct(_)));
        let v = Verdict::parse(&wrap("<p>You gave an answer too recently; you have 41s left to wait.</p>"));
        assert!(matches!(v, Verdict::TooSoon(_)));
        let v = Verdict::parse(&wrap("<p>You don't seem to be solving the right level.  Did you already complete it?</p>"));
        assert!(matches!(v, Verdict::WrongLevel(_)));
        assert!(matches!(Verdict::parse("<p>huh</p>"), Verdict::Unknown(m) if m == "huh"));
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
        let no_stars = r#"<div class="user">someone</div>"#;
        assert_eq!(page_user(no_stars), Some(("someone".into(), "0*".into())));
        assert_eq!(page_user("<main></main>"), None);
    }

    #[test]
    fn calendar() {
        let html = r#"<main><pre><a aria-label="Day 1, two stars" class="calendar-day1 calendar-verycomplete">x</a>
        <a aria-label="Day 2, one star" class="calendar-day2 calendar-complete">x</a>
        <a aria-label="Day 3" class="calendar-day3">x</a></pre></main>"#;
        assert_eq!(calendar_stars(html, 4), vec![2, 1, 0, 0]);
    }
}
