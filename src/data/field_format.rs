// SPDX-License-Identifier: GPL-2.0-or-later
//! Value formatting — port of src/fieldformat.h/cpp
//! Titles shift leading articles ("The …") to the end; names are
//! reformatted "Last, First" ↔ "First Last"; multiple values are
//! semicolon-separated.

use super::field::FieldFormatType;

pub const SPLIT_STR: &str = "; ";
#[allow(dead_code)]
pub const ROW_DELIMITER: &str = "::";

/// The articles that get shifted to the end of a formatted title.
const ARTICLES: [&str; 5] = ["The", "An", "A", "El", "La"];
#[allow(dead_code)]

fn cap_word(word: &str) -> String {
    let mut chars = word.chars();
    if let Some(first) = chars.next() {
        let rest: String = chars.collect();
        return first.to_uppercase().collect::<String>() + &rest.to_lowercase();
    }
    String::new()
}

/// Capitalize a plain string, like FieldFormat::capitalize.
pub fn capitalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut up_next = true;
    for c in text.chars() {
        if c.is_whitespace() {
            up_next = true;
            out.push(c);
        } else if up_next {
            out.extend(c.to_uppercase());
            up_next = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Split a multi-value string on `;`.
pub fn split_multiple(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// Convert "Last, First" into "First Last".
pub fn pretty_name(name: &str) -> String {
    // Detect the single comma that separates <family>, <given>
    if let Some(idx) = name.find(',') {
        let family = &name[..idx];
        let given = name[idx + 1..].trim_start();
        if !given.is_empty() {
            return format!("{} {}", given, family);
        }
    }
    name.to_string()
}

#[allow(dead_code)]
/// Convert "First Last" into "Last, First" (first comma only).
pub fn canonical_name(name: &str) -> String {
    let name = name.trim();
    let parts: Vec<&str> = name.rsplitn(2, ' ').collect();
    if parts.len() == 2 {
        // rsplitn gives [last, rest]
        let (family, given) = (parts[0], parts[1]);
        if !family.is_empty() && !given.is_empty() && !family.contains(',') {
            return format!("{}, {}", family, given);
        }
    }
    name.to_string()
}

/// Detect if a title starts with an article.
fn strip_article(title: &str) -> Option<(String, &str)> {
    let first: String = title.chars().take_while(|c| !c.is_whitespace()).collect();
    let rest = &title[first.len()..];
    for a in ARTICLES.iter() {
        if first.eq_ignore_ascii_case(a) && !rest.trim().is_empty() {
            return Some((first.clone(), rest.trim_start()));
        }
    }
    None
}

/// Format a title value: articles go to the end, e.g. "Dark Knight, The".
pub fn format_title(value: &str) -> String {
    if let Some((article, rest)) = strip_article(value.trim()) {
        format!("{}, {}", capitalize(rest), capitalize(&article))
    } else {
        capitalize(value.trim())
    }
}

/// Format a date value: ISO yyyy-MM-dd stays as-is.
pub fn format_date(value: &str) -> String {
    value.trim().to_string()
}

/// Format a value according to a field format type.
pub fn format_value(value: &str, fmt: FieldFormatType) -> String {
    let v = value.trim();
    if v.is_empty() {
        return String::new();
    }
    match fmt {
        FieldFormatType::Title => format_title(v),
        FieldFormatType::Name => v
            .split(';')
            .map(pretty_name)
            .collect::<Vec<_>>()
            .join(SPLIT_STR),
        FieldFormatType::Date => format_date(v),
        FieldFormatType::Plain => capitalize(v),
        FieldFormatType::None => v.to_string(),
    }
}

/// Sort key for a title: article removed, so "The X" sorts under "X".
#[allow(dead_code)]
pub fn sort_key_title(value: &str) -> String {
    match strip_article(value.trim()) {
        Some((_, rest)) => rest.to_string(),
        None => value.trim().to_string(),
    }
}

#[allow(dead_code)]
/// Sort key for a name: "Last, First" so sorting is by family name.
pub fn sort_key_name(value: &str) -> String {
    value
        .split(';')
        .map(|s| canonical_name(s.trim()))
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(format_title("the dark knight"), "Dark Knight, The");
        assert_eq!(format_title("A Clockwork Orange"), "Clockwork Orange, A");
    }
    #[test]
    fn names() {
        assert_eq!(pretty_name("Stephenson, Robby"), "Robby Stephenson");
        assert_eq!(canonical_name("Robby Stephenson"), "Stephenson, Robby");
    }
    #[test]
    fn sort_keys() {
        assert_eq!(sort_key_title("The X Window System"), "X Window System");
        assert_eq!(sort_key_name("Jim Gettys"), "Gettys, Jim");
    }
}
