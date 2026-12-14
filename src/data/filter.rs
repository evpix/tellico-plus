// SPDX-License-Identifier: GPL-2.0-or-later
//! Filters — port of src/filter.h/cpp.
//! A filter is a set of rules combined with AND/OR; a rule matches
//! a field value against a pattern with a function.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterFunction {
    Equals,
    NotEquals,
    Contains,
    NotContains,
    BeginsWith,
    EndsWith,
    /// matches a regular expression — approximation: substring
    RegExp,
    /// field is empty
    Empty,
    /// field is not empty
    NotEmpty,
    /// special: any field contains
    Any,
}

impl FilterFunction {
    pub fn from_str(s: &str) -> FilterFunction {
        match s {
            // Russian labels (used by the filter dialog UI)
            "равно" => FilterFunction::Equals,
            "не равно" => FilterFunction::NotEquals,
            "содержит" => FilterFunction::Contains,
            "не содержит" => FilterFunction::NotContains,
            "начинается с" => FilterFunction::BeginsWith,
            "заканчивается на" => FilterFunction::EndsWith,
            "рег. выражение" => FilterFunction::RegExp,
            "пусто" => FilterFunction::Empty,
            "не пусто" => FilterFunction::NotEmpty,
            "любой" => FilterFunction::Any,
            "equals" => FilterFunction::Equals,
            "not-equals" => FilterFunction::NotEquals,
            "contains" => FilterFunction::Contains,
            "not-contains" => FilterFunction::NotContains,
            "begins-with" => FilterFunction::BeginsWith,
            "ends-with" => FilterFunction::EndsWith,
            "regexp" | "matches-regexp" => FilterFunction::RegExp,
            "is-empty" | "empty" => FilterFunction::Empty,
            "is-not-empty" | "not-empty" => FilterFunction::NotEmpty,
            "any" => FilterFunction::Any,
            _ => FilterFunction::Contains,
        }
    }
    /// Russian label for the filter dialog UI.
    pub fn label_ru(self) -> &'static str {
        match self {
            FilterFunction::Equals => "равно",
            FilterFunction::NotEquals => "не равно",
            FilterFunction::Contains => "содержит",
            FilterFunction::NotContains => "не содержит",
            FilterFunction::BeginsWith => "начинается с",
            FilterFunction::EndsWith => "заканчивается на",
            FilterFunction::RegExp => "рег. выражение",
            FilterFunction::Empty => "пусто",
            FilterFunction::NotEmpty => "не пусто",
            FilterFunction::Any => "любой",
        }
    }
    pub fn to_str(self) -> &'static str {
        match self {
            FilterFunction::Equals => "equals",
            FilterFunction::NotEquals => "not-equals",
            FilterFunction::Contains => "contains",
            FilterFunction::NotContains => "not-contains",
            FilterFunction::BeginsWith => "begins-with",
            FilterFunction::EndsWith => "ends-with",
            FilterFunction::RegExp => "regexp",
            FilterFunction::Empty => "is-empty",
            FilterFunction::NotEmpty => "is-not-empty",
            FilterFunction::Any => "any",
        }
    }
    /// All functions, for building the editor UI.
    pub fn all() -> Vec<FilterFunction> {
        vec![
            FilterFunction::Equals,
            FilterFunction::NotEquals,
            FilterFunction::Contains,
            FilterFunction::NotContains,
            FilterFunction::BeginsWith,
            FilterFunction::EndsWith,
            FilterFunction::RegExp,
            FilterFunction::Empty,
            FilterFunction::NotEmpty,
            FilterFunction::Any,
        ]
    }
}

#[derive(Debug, Clone)]
pub struct FilterRule {
    pub field_name: String,
    pub function: FilterFunction,
    /// Parsed rule condition
    pub pattern: String,
}

impl FilterRule {
    /// Test a raw field value against this rule.
    pub fn matches(&self, value: &str) -> bool {
        let v = value.trim();
        let p = self.pattern.trim();
        match self.function {
            FilterFunction::Equals => v.eq_ignore_ascii_case(p),
            FilterFunction::NotEquals => !v.eq_ignore_ascii_case(p),
            FilterFunction::Contains => v.to_lowercase().contains(&p.to_lowercase()),
            FilterFunction::NotContains => !v.to_lowercase().contains(&p.to_lowercase()),
            FilterFunction::BeginsWith => v.to_lowercase().starts_with(&p.to_lowercase()),
            FilterFunction::EndsWith => v.to_lowercase().ends_with(&p.to_lowercase()),
            // approximation of regexp: substring
            FilterFunction::RegExp => v.to_lowercase().contains(&p.to_lowercase()),
            FilterFunction::Empty => v.is_empty(),
            FilterFunction::NotEmpty => !v.is_empty(),
            FilterFunction::Any => v.to_lowercase().contains(&p.to_lowercase()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Filter {
    pub name: String,
    /// true = AND, false = OR (XML attr `match="all|any"`)
    pub match_all: bool,
    pub rules: Vec<FilterRule>,
}

impl Filter {
    pub fn new(name: &str) -> Filter {
        Filter {
            name: name.to_string(),
            match_all: true,
            rules: Vec::new(),
        }
    }

    /// Test an entry (as a field-name → value lookup) against the filter.
    pub fn matches<F: Fn(&str) -> String>(&self, getter: F) -> bool {
        if self.rules.is_empty() {
            return true;
        }
        if self.match_all {
            self.rules.iter().all(|r| self.rule_matches(r, &getter))
        } else {
            self.rules.iter().any(|r| self.rule_matches(r, &getter))
        }
    }

    fn rule_matches<F: Fn(&str) -> String>(&self, rule: &FilterRule, getter: &F) -> bool {
        if rule.function == FilterFunction::Any {
            // any field contains pattern
            // the caller passes a getter that walks all fields; we use
            // the special key "" for the whole-entry text
            return getter("\u{0}all")
                .to_lowercase()
                .contains(&rule.pattern.to_lowercase());
        }
        rule.matches(&getter(&rule.field_name))
    }
}
