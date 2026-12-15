// SPDX-License-Identifier: GPL-2.0-or-later
//! Chart reports — port of src/charts/ (groupsummaryreport,
//! collectionsizereport, yeardistributionreport) as data for a bar
//! chart drawn with egui primitives (no QtCharts).


use crate::data::document::Document;

/// One bar in a report.
#[derive(Debug, Clone)]
pub struct Bar {
    pub label: String,
    pub value: i64,
}

/// The report types available (like the C++ chartmanager list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportType {
    GroupSummary,
    CollectionSize,
    YearDistribution,
}

impl ReportType {
    pub fn title(self) -> &'static str {
        // localized in the UI layer (i18n::t); keep the English
        // source strings as the dictionary keys like everywhere else
        match self {
            ReportType::GroupSummary => "Группировка",
            ReportType::CollectionSize => "Размер коллекции",
            ReportType::YearDistribution => "Распределение по годам",
        }
    }
}

/// Compute the bars of a report.
pub fn compute(doc: &Document, report: ReportType, field: &str) -> Vec<Bar> {
    let coll = &doc.collection;
    match report {
        ReportType::GroupSummary => {
            if field.is_empty() {
                return vec![Bar {
                    label: "Total".into(),
                    value: coll.entry_count() as i64,
                }];
            }
            // top 5 groups like MAX_GROUP_VALUES, plus "other"
            let groups = coll.group_by_field(field);
            let mut bars: Vec<Bar> = groups
                .iter()
                .map(|(name, entries)| Bar {
                    label: name.clone(),
                    value: entries.len() as i64,
                })
                .collect();
            if bars.len() > 5 {
                let rest: i64 = bars[5..].iter().map(|b| b.value).sum();
                let label = format!("Other ({} groups)", bars.len() - 5);
                bars.truncate(5);
                bars.push(Bar { label, value: rest });
            }
            bars
        }
        ReportType::CollectionSize => {
            // entries per collection field value (top 10)
            let mut bars: Vec<Bar> = coll
                .entries
                .iter()
                .map(|e| e.borrow().field(field))
                .filter(|s| !s.is_empty())
                .fold(Vec::new(), |mut acc, s| {
                    if let Some(b) = acc.iter_mut().find(|b| b.label == s) {
                        b.value += 1;
                    } else {
                        acc.push(Bar {
                            label: s,
                            value: 1,
                        });
                    }
                    acc
                });
            bars.sort_by(|a, b| b.value.cmp(&a.value).then(a.label.cmp(&b.label)));
            bars.truncate(10);
            bars
        }
        ReportType::YearDistribution => {
            // the year field (or pub_year) bucketed by decade
            let year_field = if coll.field_by_name(field).is_some() {
                field.to_string()
            } else {
                "pub_year".to_string()
            };
            let mut decades: Vec<(i64, i64)> = Vec::new();
            for e in &coll.entries {
                let y: i64 = e
                    .borrow()
                    .field(&year_field)
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .parse()
                    .unwrap_or(0);
                if y <= 0 {
                    continue;
                }
                let decade = y / 10 * 10;
                if let Some(d) = decades.iter_mut().find(|(dd, _)| *dd == decade) {
                    d.1 += 1;
                } else {
                    decades.push((decade, 1));
                }
            }
            decades.sort();
            decades
                .into_iter()
                .map(|(d, c)| Bar {
                    label: format!("{}s", d),
                    value: c,
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;

    fn doc_with_books() -> Document {
        let mut doc = Document::new(CollectionType::Book);
        for (title, genre, year) in [
            ("B1", "Fiction", "1990"),
            ("B2", "Fiction", "1995"),
            ("B3", "Non-fiction", "2001"),
            ("B4", "Fiction", "1999"),
            ("B5", "Poetry", "1992"),
        ] {
            let id = doc.collection.next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, false);
            e.set_field("genre", genre, false);
            e.set_field("pub_year", year, false);
            doc.collection.add_entry(e);
        }
        doc
    }

    #[test]
    fn group_summary() {
        let doc = doc_with_books();
        let bars = compute(&doc, ReportType::GroupSummary, "genre");
        assert_eq!(bars.len(), 3);
        let fiction = bars.iter().find(|b| b.label == "Fiction").unwrap();
        assert_eq!(fiction.value, 3);
    }

    #[test]
    fn year_distribution() {
        let doc = doc_with_books();
        let bars = compute(&doc, ReportType::YearDistribution, "year");
        assert_eq!(bars[0].label, "1990s");
        assert_eq!(bars[0].value, 4);
        assert_eq!(bars[1].label, "2000s");
        assert_eq!(bars[1].value, 1);
    }
}
