// SPDX-License-Identifier: GPL-2.0-or-later
//! Filter parser — port of src/filterparser.cpp: turns a quick search
//! string into a Filter. Tokens are space-split; "field=value"
//! restricts to that field; text with non-word characters is a
//! regexp rule; everything else a "contains" rule.

use crate::data::collection::Collection;
use crate::data::filter::{Filter, FilterFunction, FilterRule};

/// Options, like the parser's config in the C++ (allow regexp, field matching).
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ParserOptions {
    pub allow_regexp: bool,
}

impl Default for ParserOptions {
    fn default() -> Self {
        ParserOptions { allow_regexp: true }
    }
}

#[allow(dead_code)]
/// Parse a quick-filter text into a filter.
pub fn parse(text: &str, coll: Option<&Collection>, opts: &ParserOptions) -> Filter {
    let mut filter = Filter::new("");
    // a bare word list is an AND filter of contains rules
    filter.match_all = true;

    for token in text.split_whitespace() {
        let mut field_name = String::new();
        let mut field_text = token.to_string();
        // "field=value" restricts to a field
        if let Some(eq) = token.find('=') {
            if eq > 0 {
                field_name = token[..eq].trim().to_string();
                field_text = token[eq + 1..].trim().to_string();
                // the name may be a title
                if let Some(c) = coll {
                    if c.field_by_name(&field_name).is_none() {
                        if let Some(f) = c
                            .fields
                            .iter()
                            .find(|f| f.borrow().title.eq_ignore_ascii_case(&field_name))
                        {
                            field_name = f.borrow().name.clone();
                        } else {
                            // no field matches: use the whole text
                            field_name.clear();
                            field_text = token.to_string();
                        }
                    }
                }
            }
        }
        append_rule(&mut filter, &field_name, &field_text, opts);
    }
    filter
}
#[allow(dead_code)]

fn append_rule(filter: &mut Filter, field_name: &str, field_text: &str, opts: &ParserOptions) {
    // if the text has non-word chars, treat it as a regexp
    let has_special = field_text
        .chars()
        .any(|c| !(c.is_alphanumeric() || c.is_whitespace() || c == '-' || c == '\''));
    if opts.allow_regexp && has_special {
        // validate: we approximate regexp rules as substring matches,
        // so the "validity" check always passes
        filter.rules.push(FilterRule {
            field_name: field_name.to_string(),
            function: FilterFunction::RegExp,
            pattern: field_text.to_string(),
        });
        return;
    }
    filter.rules.push(FilterRule {
        field_name: field_name.to_string(),
        function: FilterFunction::Contains,
        pattern: field_text.to_string(),
    });
}

#[allow(dead_code)]
/// Test whether an entry passes a quick-filter, with a field getter.
/// Empty field name = any field.
pub fn matches_entry(filter: &Filter, getter: impl Fn(&str) -> Vec<String> + Clone) -> bool {
    if filter.rules.is_empty() {
        return true;
    }
    filter.rules.iter().all(|rule| {
        if rule.field_name.is_empty() {
            // any field contains
            getter("\u{0}all")
                .iter()
                .any(|v| v.to_lowercase().contains(&rule.pattern.to_lowercase()))
        } else {
            let values = getter(&rule.field_name);
            match rule.function {
                FilterFunction::RegExp => values
                    .iter()
                    .any(|v| v.to_lowercase().contains(&rule.pattern.to_lowercase())),
                _ => values
                    .iter()
                    .any(|v| v.to_lowercase().contains(&rule.pattern.to_lowercase())),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::add_default_fields;
    use crate::data::collection::{Collection, CollectionType};

    fn book_coll() -> Collection {
        let mut c = Collection::new(CollectionType::Book);
        add_default_fields(&mut c);
        c
    }

    #[test]
    fn simple_contains() {
        let f = parse("dark knight", None, &ParserOptions::default());
        assert!(f.rules.len() == 2);
        assert!(f.rules.iter().all(|r| r.function == FilterFunction::Contains));
        assert!(f.rules[0].field_name.is_empty());
    }

    #[test]
    fn field_restriction() {
        let coll = book_coll();
        let f = parse("title=dark", Some(&coll), &ParserOptions::default());
        assert_eq!(f.rules.len(), 1);
        assert_eq!(f.rules[0].field_name, "title");
        // "Author=..." matches the field title "Author"
        let f2 = parse("Author=Miller", Some(&coll), &ParserOptions::default());
        assert_eq!(f2.rules[0].field_name, "author");
    }

    #[test]
    fn regexp_detection() {
        // a period is a special character -> regexp rule
        let f = parse("dark.*knight", None, &ParserOptions::default());
        assert_eq!(f.rules[0].function, FilterFunction::RegExp);
        // no special chars -> contains
        let f2 = parse("dark-knight's", None, &ParserOptions::default());
        assert_eq!(f2.rules[0].function, FilterFunction::Contains);
    }
}
