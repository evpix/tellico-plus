// SPDX-License-Identifier: GPL-2.0-or-later
//! Bibtex utilities — port of src/utils/bibtexhandler.cpp:
//! cite-key generation, LaTeX ↔ UTF-8 translation, value export
//! quoting. The translation table is data/bibtex-translation.xml.

use std::collections::HashMap;
use std::sync::OnceLock;

/// quote style, like BibtexHandler::QuoteStyle
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStyle {
    Braces,
    Quotes,
}

fn load_translation() -> HashMap<char, Vec<String>> {
    let mut map: HashMap<char, Vec<String>> = HashMap::new();
    let xml = include_str!("../../data/bibtex-translation.xml");
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut cur_char: Option<char> = None;
    let mut text = String::new();
    let mut in_string = false;
    loop {
        use quick_xml::events::Event;
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if name == "key" {
                    for a in e.attributes().flatten() {
                        if a.key.as_ref() == b"char" {
                            let v = String::from_utf8_lossy(&a.value);
                            cur_char = v.chars().next();
                        }
                    }
                } else if name == "string" {
                    in_string = true;
                    text.clear();
                }
            }
            Ok(Event::Text(t)) => {
                if in_string {
                    text.push_str(&t.xml_content().unwrap_or_default().into_owned());
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if name == "string" {
                    in_string = false;
                    if let Some(c) = cur_char {
                        map.entry(c).or_default().push(text.clone());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

/// The UTF-8 → LaTeX list of (char, replacements), loaded once.
pub fn translation_map() -> &'static HashMap<char, Vec<String>> {
    static MAP: OnceLock<HashMap<char, Vec<String>>> = OnceLock::new();
    MAP.get_or_init(load_translation)
}

/// Characters not allowed in a bibtex cite-key.
fn is_bad_key_char(c: char) -> bool {
    !(c.is_ascii_alphanumeric() || c == '-')
}

/// Generate a cite-key from author/title/year, like
/// BibtexHandler::bibtexKey(author, title, year).
pub fn bibtex_key_from(author: &str, title: &str, year: &str) -> String {
    let mut key = String::new();
    // if no comma, take the last word; else the string up to the first comma
    if !author.is_empty() {
        if let Some(idx) = author.find(',') {
            key.push_str(&author[..idx].to_lowercase());
        } else {
            let last = author.rsplit(' ').next().unwrap_or(author);
            key.push_str(&last.to_lowercase());
        }
        key.push('-');
    }
    for word in title.split(' ') {
        if let Some(c) = word.chars().next() {
            key.push(c.to_ascii_lowercase());
        }
    }
    key.push_str(year);
    key.retain(|c| !is_bad_key_char(c));
    key
}

/// Clean incoming bibtex text: replace LaTeX escapes with UTF-8 and
/// strip brace protection around capitals, like BibtexHandler::importText.
pub fn import_text(text: &str) -> String {
    let map = translation_map();
    let mut s = text.to_string();
    // replace LaTeX escapes with their characters (longest first)
    let mut rules: Vec<(char, &String)> = Vec::new();
    for (c, reps) in map.iter() {
        if let Some(first) = reps.first() {
            rules.push((*c, first));
        }
    }
    // longest replacement strings first
    rules.sort_by_key(|(_, rep)| std::cmp::Reverse(rep.len()));
    for (c, rep) in &rules {
        s = s.replace(rep.as_str(), &c.to_string());
    }
    // {\CODE} and {X} -> the protected text inside; braces around
    // anything else are left alone (they nest legitimately)
    loop {
        let start = match s.find('{') {
            Some(p) => p,
            None => break,
        };
        let close = match s[start..].find('}') {
            Some(p) => start + p,
            None => break, // unbalanced: leave it for clean_text
        };
        let inner = s[start + 1..close].to_string();
        // the C++ regex only strips braces around capitalized runs
        if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_uppercase()) {
            // {X} -> X
            s = format!("{}{}{}", &s[..start], inner, &s[close + 1..]);
        } else {
            // keep this brace pair as-is; continue after it
            let after = s[close + 1..].to_string();
            let (head, tail) = s.split_at(close + 1);
            let _ = tail;
            // re-examine only the remainder
            let prefix = head.to_string();
            let remaining = after;
            // process the rest, then reassemble
            let processed = import_text(&remaining);
            s = format!("{}{}", prefix, processed);
            break;
        }
    }
    s
}

/// Export text to bibtex value form: translate to LaTeX, quote.
/// Like BibtexHandler::exportText.
pub fn export_text(text: &str, macros: &[String], quote: QuoteStyle) -> String {
    let map = translation_map();
    let (lquote, rquote) = match quote {
        QuoteStyle::Braces => ('{', '}'),
        QuoteStyle::Quotes => ('"', '"'),
    };
    let mut t = text.to_string();
    for (c, reps) in map.iter() {
        if let Some(first) = reps.first() {
            t = t.replace(&c.to_string(), first);
        }
    }
    if macros.is_empty() {
        return format!("{}{}{}", lquote, t, rquote);
    }
    // split on '#' and quote only non-macro tokens
    let tokens: Vec<&str> = t.split('#').collect();
    let quoted: Vec<String> = tokens
        .iter()
        .map(|tok| {
            if macros.iter().any(|m| m == tok.trim()) {
                tok.to_string()
            } else {
                format!("{}{}{}", lquote, tok, rquote)
            }
        })
        .collect();
    let mut joined = quoted.join("#");
    // '}#{' -> '#'
    if quote == QuoteStyle::Braces {
        joined = joined.replace("}#{", "#");
    } else {
        joined = joined.replace("\"#{\"", "#");
    }
    joined
}

/// Remove LaTeX commands and braces (like cleanText).
#[allow(dead_code)]
pub fn clean_text(text: &str) -> String {
    // remove \cmd{ sequences and stray braces
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                // skip the command name and an optional following brace
                while let Some(&n) = chars.peek() {
                    if n.is_ascii_alphabetic() {
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&'{') {
                    chars.next();
                }
            }
            '{' | '}' => {}
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_generation() {
        // author with comma -> up to first comma, lowercase
        let k = bibtex_key_from("Stephenson, Robby", "The X Window System", "1990");
        assert_eq!(k, "stephenson-txws1990");
        // author without comma -> last word
        let k2 = bibtex_key_from("Robby Stephenson", "A Book", "2001");
        assert_eq!(k2, "stephenson-ab2001");
    }

    #[test]
    fn translation_loads() {
        let map = translation_map();
        assert!(map.contains_key(&'Å'));
        assert_eq!(map.get(&'Å').unwrap()[0], "{\\AA}");
        assert!(map.len() > 70);
    }

    #[test]
    fn export_and_import_roundtrip() {
        let out = export_text("Ångström", &[], QuoteStyle::Braces);
        assert!(out.starts_with('{') && out.contains("{\\AA}"));
        let inner = out
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .unwrap_or(&out);
        let back = import_text(inner);
        assert!(back.contains('Å'), "back: {}", back);
    }

    #[test]
    fn clean() {
        assert_eq!(clean_text("\\emph{Hello} world"), "Hello world");
    }
}
