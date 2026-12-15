//! A tiny HTML parser, enough for adventofcode.com pages. It builds a tree of
//! elements and text, decodes common entities, skips comments, doctypes,
//! scripts and styles, and tolerates unclosed tags.

pub enum Node {
    Element(Element),
    Text(String),
}

pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
];

impl Element {
    fn new(tag: String, attrs: Vec<(String, String)>) -> Self {
        Self { tag, attrs, children: Vec::new() }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.attr("class").unwrap_or("").split_whitespace()
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes().any(|c| c == class)
    }

    pub fn is(&self, tag: &str) -> bool {
        self.tag == tag
    }

    /// Direct child elements.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    /// All descendant text, concatenated.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.collect_text(&mut out);
        out
    }

    fn collect_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => e.collect_text(out),
            }
        }
    }

    /// Descendant elements matching `pred`, depth first, in document order.
    pub fn find_all<'a>(&'a self, pred: impl Fn(&Element) -> bool) -> Vec<&'a Element> {
        let mut out = Vec::new();
        self.find_into(&pred, &mut out);
        out
    }

    fn find_into<'a>(&'a self, pred: &dyn Fn(&Element) -> bool, out: &mut Vec<&'a Element>) {
        for e in self.elements() {
            if pred(e) {
                out.push(e);
            }
            e.find_into(pred, out);
        }
    }

    /// First descendant element matching `pred`.
    pub fn find(&self, pred: impl Fn(&Element) -> bool) -> Option<&Element> {
        fn go<'a>(el: &'a Element, pred: &dyn Fn(&Element) -> bool) -> Option<&'a Element> {
            for e in el.elements() {
                if pred(e) {
                    return Some(e);
                }
                if let Some(found) = go(e, pred) {
                    return Some(found);
                }
            }
            None
        }
        go(self, &pred)
    }
}

/// Parse a document into a synthetic root element (tag "").
pub fn parse(src: &str) -> Element {
    let mut stack = vec![Element::new(String::new(), Vec::new())];
    let b = src.as_bytes();
    let mut i = 0;

    while i < b.len() {
        if b[i] != b'<' {
            let end = src[i..].find('<').map_or(b.len(), |j| i + j);
            push_text(&mut stack, &decode(&src[i..end]));
            i = end;
            continue;
        }
        let rest = &src[i..];
        if rest.starts_with("<!--") {
            i = rest[4..].find("-->").map_or(b.len(), |j| i + 4 + j + 3);
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            i = rest.find('>').map_or(b.len(), |j| i + j + 1);
        } else if let Some(after) = rest.strip_prefix("</") {
            let name_len = after
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(after.len());
            let name = after[..name_len].to_ascii_lowercase();
            i = rest.find('>').map_or(b.len(), |j| i + j + 1);
            close(&mut stack, &name);
        } else if b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
            let (el, self_closing, next) = start_tag(src, i + 1);
            i = next;
            if el.tag == "script" || el.tag == "style" {
                let end_tag = format!("</{}", el.tag);
                let lower = src[i..].to_ascii_lowercase();
                i = match lower.find(&end_tag) {
                    Some(j) => src[i + j..].find('>').map_or(b.len(), |k| i + j + k + 1),
                    None => b.len(),
                };
            } else if self_closing || VOID.contains(&el.tag.as_str()) {
                stack.last_mut().expect("root").children.push(Node::Element(el));
            } else {
                stack.push(el);
            }
        } else {
            push_text(&mut stack, "<");
            i += 1;
        }
    }
    while stack.len() > 1 {
        let el = stack.pop().expect("non-empty");
        stack.last_mut().expect("root").children.push(Node::Element(el));
    }
    stack.pop().expect("root")
}

fn push_text(stack: &mut [Element], text: &str) {
    if text.is_empty() {
        return;
    }
    let top = stack.last_mut().expect("root");
    if let Some(Node::Text(t)) = top.children.last_mut() {
        t.push_str(text);
    } else {
        top.children.push(Node::Text(text.to_string()));
    }
}

/// Close the nearest open element named `name`, closing anything left open inside it.
fn close(stack: &mut Vec<Element>, name: &str) {
    let Some(pos) = stack.iter().rposition(|e| e.tag == name) else {
        return;
    };
    if pos == 0 {
        return;
    }
    while stack.len() > pos {
        let el = stack.pop().expect("non-empty");
        stack.last_mut().expect("root").children.push(Node::Element(el));
    }
}

/// Parse a start tag beginning at the tag name. Returns the element, whether
/// it ended in `/>`, and the index just past the `>`.
fn start_tag(src: &str, mut i: usize) -> (Element, bool, usize) {
    let b = src.as_bytes();
    let at_end = |i: usize| i >= b.len();
    let name_start = i;
    while !at_end(i) && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let tag = src[name_start..i].to_ascii_lowercase();
    let mut attrs = Vec::new();
    let mut self_closing = false;

    loop {
        while !at_end(i) && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if at_end(i) {
            break;
        }
        match b[i] {
            b'>' => {
                i += 1;
                break;
            }
            b'/' => {
                self_closing = b.get(i + 1) == Some(&b'>');
                i += 1;
                continue;
            }
            _ => {}
        }
        let key_start = i;
        while !at_end(i) && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') {
            i += 1;
        }
        if i == key_start {
            i += 1;
            continue;
        }
        let key = src[key_start..i].to_ascii_lowercase();
        let mut j = i;
        while !at_end(j) && b[j].is_ascii_whitespace() {
            j += 1;
        }
        let mut value = String::new();
        if !at_end(j) && b[j] == b'=' {
            j += 1;
            while !at_end(j) && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if !at_end(j) && (b[j] == b'"' || b[j] == b'\'') {
                let quote = b[j] as char;
                let start = j + 1;
                let end = src[start..].find(quote).map_or(b.len(), |k| start + k);
                value = decode(&src[start..end]);
                i = (end + 1).min(b.len());
            } else {
                let start = j;
                while !at_end(j) && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                    j += 1;
                }
                value = decode(&src[start..j]);
                i = j;
            }
        }
        attrs.push((key, value));
    }
    (Element::new(tag, attrs), self_closing, i)
}

/// Decode character references. Unknown ones are left as written.
pub fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest[1..]
            .find(';')
            .filter(|&semi| semi > 0 && semi <= 10)
            .and_then(|semi| entity(&rest[1..1 + semi]).map(|c| (c, semi + 2)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "mdash" => '—',
        "ndash" => '–',
        "hellip" => '…',
        "rarr" => '→',
        "larr" => '←',
        "times" => '×',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_and_text() {
        let doc = parse(
            r#"<!DOCTYPE html><!-- hi --><html><head><script>if (a < b) {}</script><style>p>a{}</style></head>
            <body><p class="x y" data-n=5 hidden>A &amp; B &lt;3 &#65;&#x42; &bogus; &nbsp;<br>C</p><a href=/2024/day/1>x</a></body></html>"#,
        );
        let p = doc.find(|e| e.is("p")).unwrap();
        assert!(p.has_class("y"));
        assert_eq!(p.attr("data-n"), Some("5"));
        assert_eq!(p.attr("hidden"), Some(""));
        assert_eq!(p.text(), "A & B <3 AB &bogus; \u{a0}C");
        assert_eq!(doc.find(|e| e.is("a")).unwrap().attr("href"), Some("/2024/day/1"));
        assert!(doc.find(|e| e.is("script")).is_none());
        assert!(!doc.text().contains("if (a"));
    }

    #[test]
    fn unclosed_and_stray() {
        let doc = parse("<div><span>one<em>two</div><p>three</p></b>");
        let div = doc.find(|e| e.is("div")).unwrap();
        assert_eq!(div.text(), "onetwo");
        assert_eq!(doc.find(|e| e.is("p")).unwrap().text(), "three");
        assert_eq!(doc.find_all(|e| e.is("em")).len(), 1);
    }

    #[test]
    fn self_closing_and_lone_lt() {
        let doc = parse("<p>a < b <img src=\"x\"/> c</p>");
        let p = doc.find(|e| e.is("p")).unwrap();
        assert_eq!(p.text(), "a < b  c");
        assert!(p.find(|e| e.is("img")).is_some());
    }
}
