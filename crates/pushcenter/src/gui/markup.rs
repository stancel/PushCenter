// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Brad Stancel

//! Message text to Pango markup for `GtkLabel`.
//!
//! Pushover messages are plain text, or (with `html=1`) a small HTML subset:
//! `<b>`, `<i>`, `<u>`, `<font color>`, `<a href>`. Everything is escaped;
//! only that subset is turned back into the matching Pango tags, links are
//! limited to http, https and mailto, and bare URLs in text become links.
//! Unknown tags are dropped and open tags are closed at the end, so the
//! output is always well-formed.

const URL_SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];

/// Markup for a message body.
pub fn to_pango(text: &str, html: bool) -> String {
    if html {
        html_to_pango(text)
    } else {
        linkify(text)
    }
}

/// Escape text for Pango markup.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Plain text with bare URLs turned into links; everything escaped.
pub fn linkify(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((start, scheme_len)) = find_url(rest) {
        out.push_str(&escape(&rest[..start]));
        let tail = &rest[start..];
        let mut end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .unwrap_or(tail.len());
        // Leave trailing punctuation out of the link: "see https://x.org."
        while end > scheme_len
            && tail[..end].ends_with(['.', ',', ';', ':', '!', '?', ')', ']', '\''])
        {
            end -= tail[..end].chars().next_back().map_or(1, char::len_utf8);
        }
        let url = &tail[..end];
        if end > scheme_len {
            out.push_str(&format!("<a href=\"{}\">{}</a>", escape(url), escape(url)));
        } else {
            out.push_str(&escape(url));
        }
        rest = &tail[end..];
    }
    out.push_str(&escape(rest));
    out
}

fn find_url(s: &str) -> Option<(usize, usize)> {
    URL_SCHEMES
        .iter()
        .filter_map(|scheme| {
            let lower = s.to_ascii_lowercase();
            lower.find(scheme).map(|i| (i, scheme.len()))
        })
        .min_by_key(|(i, _)| *i)
}

fn safe_href(href: &str) -> Option<&str> {
    let h = href.trim();
    let lower = h.to_ascii_lowercase();
    URL_SCHEMES
        .iter()
        .any(|s| lower.starts_with(s) && h.len() > s.len())
        .then_some(h)
}

fn safe_color(c: &str) -> Option<&str> {
    let c = c.trim();
    let hex = c
        .strip_prefix('#')
        .is_some_and(|h| matches!(h.len(), 3 | 6) && h.chars().all(|ch| ch.is_ascii_hexdigit()));
    let named = !c.is_empty() && c.len() <= 20 && c.chars().all(|ch| ch.is_ascii_alphabetic());
    (hex || named).then_some(c)
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(semi) = tail[..tail.len().min(10)].find(';') else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..semi];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16)
                .ok()
                .and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Value of `name="..."` (or single-quoted / bare) inside a tag body.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(pos) = lower[from..].find(name) {
        let at = from + pos;
        from = at + name.len();
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let after = lower[from..].trim_start();
        if !before_ok || !after.starts_with('=') {
            continue;
        }
        let value_start = tag.len() - after.len() + 1;
        let v = tag[value_start..].trim_start();
        return Some(match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
            _ => v.split(|c: char| c.is_whitespace()).next().unwrap_or(""),
        });
    }
    None
}

fn html_to_pango(html: &str) -> String {
    // Open Pango tags, innermost last: (html name, pango close tag).
    let mut stack: Vec<(&'static str, &'static str)> = Vec::new();
    let mut out = String::with_capacity(html.len() + 16);
    let mut rest = html;
    let in_link = |stack: &[(&str, &str)]| stack.iter().any(|(n, _)| *n == "a");

    while let Some(lt) = rest.find('<') {
        let text = decode_entities(&rest[..lt]);
        out.push_str(&if in_link(&stack) {
            escape(&text)
        } else {
            linkify(&text)
        });
        let tail = &rest[lt..];
        let Some(gt) = tail.find('>') else {
            // A lone '<' is just text.
            out.push_str(&escape(&decode_entities(tail)));
            rest = "";
            break;
        };
        let body = tail[1..gt].trim();
        rest = &tail[gt + 1..];

        let closing = body.starts_with('/');
        let name_part = body.trim_start_matches('/');
        let name: String = name_part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();

        if closing {
            let html_name = match name.as_str() {
                "b" | "strong" => "b",
                "i" | "em" => "i",
                "u" => "u",
                "font" => "font",
                "a" => "a",
                _ => continue,
            };
            if let Some(pos) = stack.iter().rposition(|(n, _)| *n == html_name) {
                // Close everything opened inside it too, to stay well-formed.
                while stack.len() > pos {
                    let (_, close) = stack.pop().expect("non-empty");
                    out.push_str(close);
                }
            }
            continue;
        }

        match name.as_str() {
            "b" | "strong" => {
                out.push_str("<b>");
                stack.push(("b", "</b>"));
            }
            "i" | "em" => {
                out.push_str("<i>");
                stack.push(("i", "</i>"));
            }
            "u" => {
                out.push_str("<u>");
                stack.push(("u", "</u>"));
            }
            "br" => out.push('\n'),
            "p" | "div" if !out.is_empty() && !out.ends_with('\n') => out.push('\n'),
            "font" => match attr(name_part, "color").and_then(safe_color) {
                Some(color) => {
                    out.push_str(&format!("<span foreground=\"{}\">", escape(color)));
                    stack.push(("font", "</span>"));
                }
                None => stack.push(("font", "")),
            },
            "a" if !in_link(&stack) => {
                match attr(name_part, "href")
                    .map(decode_entities)
                    .as_deref()
                    .and_then(safe_href)
                {
                    Some(href) => {
                        out.push_str(&format!("<a href=\"{}\">", escape(href)));
                        stack.push(("a", "</a>"));
                    }
                    None => stack.push(("a", "")),
                }
            }
            _ => {}
        }
    }
    let text = decode_entities(rest);
    out.push_str(&if in_link(&stack) {
        escape(&text)
    } else {
        linkify(&text)
    });
    while let Some((_, close)) = stack.pop() {
        out.push_str(close);
    }
    out
}

/// The body as plain text (for notifications, previews, copying).
pub fn to_plain(text: &str, html: bool) -> String {
    if !html {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(lt) = rest.find('<') {
        out.push_str(&decode_entities(&rest[..lt]));
        let tail = &rest[lt..];
        match tail.find('>') {
            Some(gt) => {
                let tag = tail[1..gt].trim().to_ascii_lowercase();
                if tag.starts_with("br") || tag == "p" || tag == "/p" {
                    out.push('\n');
                }
                rest = &tail[gt + 1..];
            }
            None => {
                out.push_str(&decode_entities(tail));
                rest = "";
            }
        }
    }
    out.push_str(&decode_entities(rest));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_escaped_and_linkified() {
        assert_eq!(linkify("a < b & c"), "a &lt; b &amp; c");
        assert_eq!(
            linkify("see https://example.com/x?a=1&b=2."),
            "see <a href=\"https://example.com/x?a=1&amp;b=2\">https://example.com/x?a=1&amp;b=2</a>."
        );
        assert_eq!(linkify("just https://"), "just https://");
        assert_eq!(
            linkify("(http://a.io)"),
            "(<a href=\"http://a.io\">http://a.io</a>)"
        );
    }

    #[test]
    fn supported_html_maps_to_pango() {
        assert_eq!(
            to_pango("<b>Disk</b> at <i>82%</i> &amp; <u>rising</u>", true),
            "<b>Disk</b> at <i>82%</i> &amp; <u>rising</u>"
        );
        assert_eq!(
            to_pango("<font color=\"#ff0000\">red</font>", true),
            "<span foreground=\"#ff0000\">red</span>"
        );
        assert_eq!(
            to_pango("<a href=\"https://x.org/?a=1&amp;b=2\">site</a>", true),
            "<a href=\"https://x.org/?a=1&amp;b=2\">site</a>"
        );
        assert_eq!(to_pango("one<br>two<br/>three", true), "one\ntwo\nthree");
    }

    #[test]
    fn hostile_html_is_neutralised() {
        // Script, event handlers and javascript: links must not survive.
        let out = to_pango(
            "<script>alert(1)</script><a href=\"javascript:alert(1)\">x</a><img src=x onerror=y>",
            true,
        );
        assert_eq!(out, "alert(1)x");
        // Attribute injection through the colour.
        assert_eq!(
            to_pango("<font color='red\" weight=\"bold'>t</font>", true),
            "t"
        );
        // Unbalanced and misnested tags still produce well-formed markup.
        assert_eq!(to_pango("<b><i>x</b>y</i>", true), "<b><i>x</i></b>y");
        assert_eq!(to_pango("<b>open", true), "<b>open</b>");
        assert_eq!(to_pango("1 < 2", true), "1 &lt; 2");
    }

    #[test]
    fn bare_urls_inside_html_text_become_links_but_not_inside_anchors() {
        assert_eq!(
            to_pango("<b>go</b> https://a.io", true),
            "<b>go</b> <a href=\"https://a.io\">https://a.io</a>"
        );
        assert_eq!(
            to_pango("<a href=\"https://a.io\">https://a.io</a>", true),
            "<a href=\"https://a.io\">https://a.io</a>"
        );
    }

    #[test]
    fn plain_rendering() {
        assert_eq!(to_plain("<b>a</b>&amp;b<br>c", true), "a&b\nc");
        assert_eq!(to_plain("<b>kept</b>", false), "<b>kept</b>");
        assert_eq!(to_plain("&#65;&#x42;&nbsp;", true), "AB\u{a0}");
    }
}
