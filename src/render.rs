//! Render Advent of Code puzzle pages as readable terminal text.

use crate::html::{self, Element, Node};

/// How to render: whether to emit ANSI colors, and the wrap width in columns.
pub struct Style {
    pub color: bool,
    pub width: usize,
}

const YELLOW: u8 = 33;
const CYAN: u8 = 36;
const BRIGHT_WHITE: u8 = 97;

/// One text style. A stack of these lets nested elements restore the outer style.
#[derive(Clone, Copy, Default, PartialEq)]
struct Sty {
    bold: bool,
    dim: bool,
    underline: bool,
    fg: Option<u8>,
}

impl Sty {
    fn codes(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.bold {
            parts.push("1".into());
        }
        if self.dim {
            parts.push("2".into());
        }
        if self.underline {
            parts.push("4".into());
        }
        if let Some(c) = self.fg {
            parts.push(c.to_string());
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("\x1b[{}m", parts.join(";"))
        }
    }
}

struct Ctx {
    color: bool,
    stack: Vec<Sty>,
    titles: Vec<String>,
    /// A collapsed space is waiting to be written before the next visible text.
    pending_space: bool,
    /// Some visible text has been written in the current block.
    any_text: bool,
}

impl Ctx {
    fn top(&self) -> Sty {
        self.stack.last().copied().unwrap_or_default()
    }

    fn push(&mut self, s: Sty, out: &mut String) {
        // Write a waiting space before the style opens, so it is not underlined.
        if self.pending_space {
            out.push(' ');
            self.pending_space = false;
        }
        self.stack.push(s);
        if self.color {
            out.push_str("\x1b[0m");
            out.push_str(&s.codes());
        }
    }

    fn pop(&mut self, out: &mut String) {
        self.stack.pop();
        if self.color {
            out.push_str("\x1b[0m");
            out.push_str(&self.top().codes());
        }
    }

    fn start_block(&mut self) {
        self.pending_space = false;
        self.any_text = false;
    }

    /// Append text with HTML whitespace collapsing. Leading and trailing
    /// spaces of a block are dropped because a space is only written once
    /// more visible text follows it.
    fn text(&mut self, s: &str, out: &mut String) {
        for ch in s.chars() {
            if ch.is_whitespace() {
                if self.any_text {
                    self.pending_space = true;
                }
            } else {
                if self.pending_space {
                    out.push(' ');
                    self.pending_space = false;
                }
                out.push(ch);
                self.any_text = true;
            }
        }
    }
}

/// Render the <article class="day-desc"> elements of an AoC puzzle page to terminal text.
pub fn render_puzzle(html: &str, style: &Style) -> String {
    let doc = html::parse(html);
    let width = style.width.max(20);
    let mut ctx = Ctx {
        color: style.color,
        stack: vec![Sty::default()],
        titles: Vec::new(),
        pending_space: false,
        any_text: false,
    };

    let mut articles = Vec::new();
    for art in doc.find_all(|e| e.is("article") && e.has_class("day-desc")) {
        let mut blocks: Vec<String> = Vec::new();
        for child in &art.children {
            match child {
                Node::Element(el) => {
                    let block = match el.tag.as_str() {
                        "h2" => heading(el, &mut ctx),
                        "pre" => pre(el, &mut ctx),
                        "ul" | "ol" => list(el, 0, width, &mut ctx),
                        _ => paragraph(el, width, &mut ctx),
                    };
                    if !block.is_empty() {
                        blocks.push(block);
                    }
                }
                Node::Text(t) if !t.trim().is_empty() => {
                    ctx.start_block();
                    let mut s = String::new();
                    ctx.text(t, &mut s);
                    blocks.push(wrap(&s, width, "", ""));
                }
                Node::Text(_) => {}
            }
        }
        articles.push(blocks.join("\n\n"));
    }

    let mut out = articles.join("\n\n");
    if !ctx.titles.is_empty() {
        let dim = Sty { dim: true, ..Sty::default() };
        out.push_str("\n\n");
        if style.color {
            out.push_str(&dim.codes());
        }
        out.push_str("Hidden hover text:");
        for t in &ctx.titles {
            out.push('\n');
            out.push_str(&wrap(t, width, "- ", "  "));
        }
        if style.color {
            out.push_str("\x1b[0m");
        }
    }
    out.push('\n');
    out
}

fn heading(el: &Element, ctx: &mut Ctx) -> String {
    ctx.start_block();
    let mut s = String::new();
    let st = Sty { bold: true, fg: Some(YELLOW), ..Sty::default() };
    ctx.push(st, &mut s);
    inline(el, ctx, &mut s, false);
    ctx.pop(&mut s);
    s
}

fn paragraph(el: &Element, width: usize, ctx: &mut Ctx) -> String {
    ctx.start_block();
    let mut s = String::new();
    inline(el, ctx, &mut s, false);
    if !ctx.any_text {
        return String::new();
    }
    wrap(&s, width, "", "")
}

/// Walk inline content, applying styles. With `skip_lists`, nested ul/ol are left
/// out so list items can render them as their own indented lines.
fn inline(el: &Element, ctx: &mut Ctx, out: &mut String, skip_lists: bool) {
    for child in &el.children {
        match child {
            Node::Text(t) => ctx.text(t, out),
            Node::Element(e) => {
                let name = e.tag.as_str();
                if skip_lists && (name == "ul" || name == "ol") {
                    continue;
                }
                let top = ctx.top();
                let new = match name {
                    "em" if e.has_class("star") => Some(Sty {
                        bold: true,
                        fg: Some(YELLOW),
                        ..top
                    }),
                    "em" => Some(Sty {
                        bold: true,
                        fg: if top.fg == Some(CYAN) { Some(CYAN) } else { Some(BRIGHT_WHITE) },
                        ..top
                    }),
                    "code" => Some(Sty { fg: Some(CYAN), ..top }),
                    "a" => Some(Sty { underline: true, ..top }),
                    "span" => {
                        if let Some(t) = e.attr("title") {
                            ctx.titles.push(t.to_string());
                        }
                        None
                    }
                    _ => None,
                };
                match new {
                    Some(s) => {
                        ctx.push(s, out);
                        inline(e, ctx, out, skip_lists);
                        ctx.pop(out);
                    }
                    None => inline(e, ctx, out, skip_lists),
                }
            }
        }
    }
}

fn pre(el: &Element, ctx: &mut Ctx) -> String {
    let base = Sty { fg: Some(CYAN), ..Sty::default() };
    let saved = std::mem::replace(&mut ctx.stack, vec![Sty::default()]);
    let mut raw = String::new();
    ctx.push(base, &mut raw);
    pre_walk(el, ctx, &mut raw);
    ctx.stack = saved;

    // Drop one trailing newline, even if style codes were written after it.
    if let Some(pos) = raw.rfind('\n') {
        if is_code_tail(&raw[pos + 1..]) {
            raw.remove(pos);
        }
    }

    let mut out: Vec<String> = raw.split('\n').map(|l| format!("    {l}")).collect();
    if ctx.color {
        if let Some(last) = out.last_mut() {
            last.push_str("\x1b[0m");
        }
    }
    out.join("\n")
}

/// True if `s` is made only of ANSI SGR escape sequences (or is empty).
fn is_code_tail(s: &str) -> bool {
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("\x1b[") {
            match r.find('m') {
                Some(i) if r[..i].chars().all(|c| c.is_ascii_digit() || c == ';') => {
                    rest = &r[i + 1..];
                }
                _ => return false,
            }
        } else {
            return false;
        }
    }
    true
}

fn pre_walk(el: &Element, ctx: &mut Ctx, out: &mut String) {
    for child in &el.children {
        match child {
            Node::Text(t) => out.push_str(t),
            Node::Element(e) => {
                if let Some(t) = e.attr("title") {
                    ctx.titles.push(t.to_string());
                }
                if e.is("em") {
                    let s = Sty { bold: true, fg: Some(CYAN), ..ctx.top() };
                    ctx.push(s, out);
                    pre_walk(e, ctx, out);
                    ctx.pop(out);
                } else {
                    pre_walk(e, ctx, out);
                }
            }
        }
    }
}

fn list(el: &Element, depth: usize, width: usize, ctx: &mut Ctx) -> String {
    let pad = "  ".repeat(depth);
    let first = format!("{pad}  • ");
    let rest = format!("{pad}    ");
    let mut lines: Vec<String> = Vec::new();
    for li in el.elements().filter(|e| e.is("li")) {
        ctx.start_block();
        let mut s = String::new();
        inline(li, ctx, &mut s, true);
        if ctx.any_text {
            lines.push(wrap(&s, width, &first, &rest));
        }
        for sub in li.elements() {
            if sub.is("ul") || sub.is("ol") {
                let nested = list(sub, depth + 1, width, ctx);
                if !nested.is_empty() {
                    lines.push(nested);
                }
            }
        }
    }
    lines.join("\n")
}

/// Columns a string takes on screen: characters, not counting ANSI escapes.
fn visible_width(s: &str) -> usize {
    let mut n = 0;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // CSI: ESC [ params final-byte (0x40..=0x7e).
            if chars.next() == Some('[') {
                for c2 in chars.by_ref() {
                    if ('\x40'..='\x7e').contains(&c2) {
                        break;
                    }
                }
            }
        } else {
            n += 1;
        }
    }
    n
}

/// Greedy word wrap to `width` columns. Escape codes take no width, and a
/// word longer than the line goes on a line of its own, unbroken.
fn wrap(s: &str, width: usize, initial: &str, subsequent: &str) -> String {
    let mut out = String::new();
    let mut line = String::from(initial);
    let mut line_width = visible_width(initial);
    let mut indent_width = line_width;
    let mut has_word = false;
    for word in s.split_whitespace() {
        let w = visible_width(word);
        if has_word && line_width + 1 + w > width {
            out.push_str(line.trim_end());
            out.push('\n');
            line = String::from(subsequent);
            indent_width = visible_width(subsequent);
            line_width = indent_width;
            has_word = false;
        }
        if has_word {
            line.push(' ');
            line_width += 1;
        }
        line.push_str(word);
        line_width += w;
        has_word = has_word || w > 0 || line_width > indent_width;
    }
    out.push_str(line.trim_end());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY1: &str = r##"<article class="day-desc"><h2>--- Day 1: Historian Hysteria ---</h2><p>The <em>Chief Historian</em> is always present for the big Christmas sleigh launch, but nobody has seen him in months! Last anyone heard, he was visiting locations that are historically significant to the North Pole; a group of Senior Historians has asked you to accompany them as they check the places they think he was most likely to visit.</p>
<p>As each location is checked, they will mark it on their list with a <em class="star">star</em>. They figure the Chief Historian <em>must</em> be in one of the first fifty places they'll look, so in order to save Christmas, you need to help them get <em class="star">fifty stars</em> on their list before Santa takes off on December 25th.</p>
<p>Collect stars by solving puzzles.  Two puzzles will be made available on each day in the Advent calendar; the second puzzle is unlocked when you complete the first.  Each puzzle grants <em class="star">one star</em>. Good luck!</p>
<p>You haven't even left yet and the group of Elvish Senior Historians has already hit a problem: their list of locations to check is currently <em>empty</em>. Eventually, someone decides that the best place to check first would be the Chief Historian's office.</p>
<p>Upon pouring into the office, everyone confirms that the Chief Historian is indeed nowhere to be found. Instead, the Elves discover an assortment of notes and lists of historically significant locations! This seems to be the planning the Chief Historian was doing before he left. Perhaps these notes can be used to determine which locations to search?</p>
<p>Throughout the Chief's office, the historically significant locations are listed not by name but by a unique number called the <em>location ID</em>. To make sure they don't miss anything, The Historians split into two groups, each searching the office and trying to create their own complete list of location IDs.</p>
<p>There's just one problem: by holding the two lists up <em>side by side</em> (your puzzle input), it quickly becomes clear that the lists aren't very similar. Maybe you can help The Historians reconcile their lists?</p>
<p>For example:</p>
<pre><code>3   4
4   3
2   5
1   3
3   9
3   3
</code></pre>
<p>Maybe the lists are only off by a small amount! To find out, pair up the numbers and measure how far apart they are. Pair up the <em>smallest number in the left list</em> with the <em>smallest number in the right list</em>, then the <em>second-smallest left number</em> with the <em>second-smallest right number</em>, and so on.</p>
<p>Within each pair, figure out <em>how far apart</em> the two numbers are; you'll need to <em>add up all of those distances</em>. For example, if you pair up a <code>3</code> from the left list with a <code>7</code> from the right list, the distance apart is <code>4</code>; if you pair up a <code>9</code> with a <code>3</code>, the distance apart is <code>6</code>.</p>
<p>In the example list above, the pairs and distances would be as follows:</p>
<ul>
<li>The smallest number in the left list is <code>1</code>, and the smallest number in the right list is <code>3</code>. The distance between them is <code><em>2</em></code>.</li>
<li>The second-smallest number in the left list is <code>2</code>, and the second-smallest number in the right list is another <code>3</code>. The distance between them is <code><em>1</em></code>.</li>
<li>The third-smallest number in both lists is <code>3</code>, so the distance between them is <code><em>0</em></code>.</li>
<li>The next numbers to pair up are <code>3</code> and <code>4</code>, a distance of <code><em>1</em></code>.</li>
<li>The fifth-smallest numbers in each list are <code>3</code> and <code>5</code>, a distance of <code><em>2</em></code>.</li>
<li>Finally, the largest number in the left list is <code>4</code>, while the largest number in the right list is <code>9</code>; these are a distance <code><em>5</em></code> apart.</li>
</ul>
<p>To find the <em>total distance</em> between the left list and the right list, add up the distances between all of the pairs you found. In the example above, this is <code>2 + 1 + 0 + 1 + 2 + 5</code>, a total distance of <code><em>11</em></code>!</p>
<p>Your actual left and right lists contain many location IDs. <em>What is the total distance between your lists?</em></p>
</article>"##;

    /// Visible width of a line, ignoring ANSI SGR sequences.
    fn visible_width(line: &str) -> usize {
        let mut n = 0;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for c2 in chars.by_ref() {
                    if c2 == 'm' {
                        break;
                    }
                }
            } else {
                n += 1;
            }
        }
        n
    }

    #[test]
    fn render_plain_day1() {
        let width = 60;
        let out = render_puzzle(DAY1, &Style { color: false, width });
        assert!(out.contains("--- Day 1: Historian Hysteria ---"));
        assert!(out.lines().any(|l| l == "    3   4"));
        assert!(out.lines().any(|l| l == "    3   3"));
        assert!(!out.contains('\x1b'));
        assert!(out.contains("  • The smallest number in the left list is 1,"));
        let pre_lines = ["3   4", "4   3", "2   5", "1   3", "3   9", "3   3"];
        for line in out.lines() {
            if pre_lines.iter().any(|p| line.trim() == *p) {
                continue;
            }
            assert!(line.chars().count() <= width, "too long: {line:?}");
        }
        // Collapsed whitespace: no double spaces outside the pre block.
        for line in out.lines().filter(|l| !l.starts_with("    ")) {
            assert!(!line.trim_start().contains("  "), "double space: {line:?}");
        }
        // The pre block keeps its last line and drops only one trailing newline.
        assert!(out.contains("    3   3\n\n"));
    }

    #[test]
    fn render_color_day1() {
        let width = 60;
        let out = render_puzzle(DAY1, &Style { color: true, width });
        assert!(out.contains("\x1b[0m\x1b[1;33m--- Day 1: Historian Hysteria ---"));
        assert!(out.contains("\x1b[1;33mstar"));
        assert!(out.contains("\x1b[1;97mChief Historian"));
        assert!(out.contains("\x1b[1;36m2"));
        for line in out.lines().filter(|l| !l.starts_with("    ")) {
            assert!(visible_width(line) <= width, "too long: {line:?}");
        }
    }

    #[test]
    fn wrap_ignores_ansi_and_keeps_long_words() {
        let s = "\x1b[1mhello\x1b[0m world";
        assert_eq!(wrap(s, 11, "", "").lines().count(), 1);
        assert_eq!(wrap("aa bb cc", 5, "", ""), "aa bb\ncc");
        assert_eq!(wrap("a verylongword b", 5, "", ""), "a\nverylongword\nb");
        assert_eq!(wrap("one two three", 9, "- ", "  "), "- one two\n  three");
        assert_eq!(wrap("", 10, "", ""), "");
    }

    #[test]
    fn titles_and_nested_styles() {
        let html = r#"<article class="day-desc"><h2>--- Part Two ---</h2>
            <p>Hi <span title="secret joke">there</span> <em>big <code>x</code> deal</em> end</p>
            <ul><li>outer<ul><li>inner</li></ul></li></ul></article>"#;
        let plain = render_puzzle(html, &Style { color: false, width: 80 });
        assert!(plain.contains("Hi there big x deal end"));
        assert!(plain.contains("Hidden hover text:\n- secret joke"));
        assert!(plain.contains("  • outer\n    • inner"));
        let colored = render_puzzle(html, &Style { color: true, width: 80 });
        // After the inner code closes, the outer em style is re-applied.
        assert!(colored.contains("\x1b[1;36mx\x1b[0m\x1b[1;97m deal"));
    }
}
