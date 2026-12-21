// SPDX-License-Identifier: GPL-2.0-or-later
//! XML reader for the tellico XML v11 format — port of
//! src/translators/tellicoxmlreader.cpp (xmlstatehandler.cpp state machine)
//! using quick-xml events.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::data::field::{Field, FieldFormatType, FieldType};
use crate::data::filter::{Filter, FilterFunction, FilterRule};
use crate::data::image::{Image, ImageStore};
use crate::data::loan::{Borrower, Loan};

pub(crate) fn collect_attrs(e: &BytesStart) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for a in e.attributes().flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let v = String::from_utf8_lossy(&a.value).to_string();
        m.insert(k, v);
    }
    m
}

/// pub(crate) alias used by the `.tp` reader (tp.rs).
pub(crate) fn collect_attrs_pub(e: &BytesStart) -> HashMap<String, String> {
    collect_attrs(e)
}

fn maybe_int(s: &str) -> i64 {
    s.trim().parse().unwrap_or(0)
}

/// Parser state (kept across events).
pub(crate) struct State {
    pub(crate) coll: Option<Collection>,
    pub(crate) images: ImageStore,
    /// the invisible link groups (этап 32) live at the FILE level
    /// (этап 34: a group may span collections)
    pub(crate) link_groups: Vec<crate::data::links::LinkGroup>,
    pub(crate) next_link_group_id: i64,
    stack: Vec<String>,
    text: String,
    cur_field: Option<Field>,
    cur_entry: Option<Entry>,
    cur_borrower: Option<Borrower>,
    cur_filter: Option<Filter>,
    cur_rule: Option<FilterRule>,
    img_attrs: Option<HashMap<String, String>>,
    macro_name: String,
    prop_name: String,
    entry_field_name: String,
    /// id attribute of a link field element (authoritative, C++ 69ccad2)
    link_attr_id: String,
    /// the invisible link group being read (этап 32): (id, field)
    cur_group: Option<(i64, String, String)>,
    date_year: String,
    date_month: String,
    date_day: String,
}

impl State {
    pub(crate) fn new() -> State {
        State {
            coll: None,
            images: ImageStore::new(),
            link_groups: Vec::new(),
            next_link_group_id: 1,
            stack: Vec::new(),
            text: String::new(),
            cur_field: None,
            cur_entry: None,
            cur_borrower: None,
            cur_filter: None,
            cur_rule: None,
            img_attrs: None,
            macro_name: String::new(),
            prop_name: String::new(),
            entry_field_name: String::new(),
            link_attr_id: String::new(),
            cur_group: None,
            date_year: String::new(),
            date_month: String::new(),
            date_day: String::new(),
        }
    }

    /// Handle an element start (also used for empty/self-closing elements).
    pub(crate) fn start(&mut self, name: &str, attrs: &HashMap<String, String>) {
        self.text.clear();
        match name {
            "collection" => {
                let ct = attrs
                    .get("type")
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(CollectionType::from_int)
                    .unwrap_or(CollectionType::Base);
                let mut c = Collection::new(ct);
                if let Some(t) = attrs.get("title") {
                    c.title = t.clone();
                }
                if let Some(t) = attrs.get("entryTitle") {
                    c.entry_title = t.clone();
                }
                self.coll = Some(c);
            }
            "field" => {
                let mut f = Field::new_typed(
                    attrs.get("name").map(|s| s.as_str()).unwrap_or(""),
                    attrs.get("title").map(|s| s.as_str()).unwrap_or(""),
                    attrs
                        .get("type")
                        .and_then(|v| v.parse::<i64>().ok())
                        .map(FieldType::from_int)
                        .unwrap_or(FieldType::Line),
                );
                if let Some(cat) = attrs.get("category") {
                    f.category = cat.clone();
                }
                if let Some(desc) = attrs.get("description") {
                    f.description = desc.clone();
                }
                if let Some(allowed) = attrs.get("allowed") {
                    f.allowed = allowed
                        .split(';')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                if let Some(flags) = attrs.get("flags") {
                    f.flags = flags.parse().unwrap_or(0);
                }
                if let Some(fmt) = attrs.get("format") {
                    f.format = FieldFormatType::from_int(fmt.parse().unwrap_or(0));
                }
                self.cur_field = Some(f);
            }
            "prop" => {
                self.prop_name = attrs.get("name").cloned().unwrap_or_default();
            }
            "entry" => {
                let id = attrs
                    .get("id")
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(1);
                if let Some(c) = self.coll.as_mut() {
                    c.note_id(id);
                }
                self.cur_entry = Some(Entry::new(id));
            }
            "borrower" => {
                self.cur_borrower = Some(Borrower {
                    name: attrs.get("name").cloned().unwrap_or_default(),
                    uid: attrs.get("uid").cloned().unwrap_or_default(),
                    loans: Vec::new(),
                });
            }
            "loan" => {
                if let Some(b) = self.cur_borrower.as_mut() {
                    b.loans.push(Loan {
                        uid: attrs.get("uid").cloned().unwrap_or_default(),
                        entry_id: attrs
                            .get("entryRef")
                            .and_then(|v| v.parse::<i64>().ok())
                            .unwrap_or(0),
                        loan_date: attrs.get("loanDate").cloned().unwrap_or_default(),
                        due_date: attrs.get("dueDate").cloned().unwrap_or_default(),
                    });
                }
            }
            "filter" => {
                let mut f = Filter::new(attrs.get("name").map(|s| s.as_str()).unwrap_or(""));
                f.match_all = attrs.get("match").map(|m| m == "all").unwrap_or(true);
                self.cur_filter = Some(f);
            }
            "rule" => {
                self.cur_rule = Some(FilterRule {
                    field_name: attrs.get("field").cloned().unwrap_or_default(),
                    function: FilterFunction::from_str(
                        attrs
                            .get("function")
                            .map(|s| s.as_str())
                            .unwrap_or("contains"),
                    ),
                    pattern: attrs.get("pattern").cloned().unwrap_or_default(),
                });
            }
            "macro" => {
                self.macro_name = attrs.get("name").cloned().unwrap_or_default();
            }
            "image" => {
                self.img_attrs = Some(attrs.clone());
            }
            // an invisible link group (этап 32): the member list of a
            // link list, stored separately from the entries
            "group" => {
                if self.cur_entry.is_none() {
                    let gid = attrs
                        .get("id")
                        .and_then(|v| v.parse::<i64>().ok())
                        .unwrap_or(0);
                    let field = attrs.get("field").cloned().unwrap_or_default();
                    if gid > 0 && !field.is_empty() {
                        // an optional custom display name (этап 36)
                        let label = attrs.get("label").cloned().unwrap_or_default();
                        self.cur_group = Some((gid, field, label));
                    }
                }
            }
            _ => {
                // A field-value element inside an entry: <title>…</title>
                // or a multi-value container like <authors><author>…</author></authors>.
                if self.cur_entry.is_some() {
                    self.entry_field_name = name.to_string();
                    // entry link elements carry an explicit id attribute
                    if let Some(idv) = attrs.get("id") {
                        self.link_attr_id = idv.clone();
                    }
                }
            }
        }
        self.stack.push(name.to_string());
    }

    /// Handle an element end.
    pub(crate) fn end(&mut self, name: &str) {
        self.stack.pop();
        match name {
            // the invisible link group's member list: space-separated
            // entry ids (этап 32)
            "group" => {
                if let Some((gid, field, label)) = self.cur_group.take() {
                    let members: Vec<i64> = self
                        .text
                        .split_whitespace()
                        .filter_map(|p| p.parse::<i64>().ok())
                        .filter(|id| *id > 0)
                        .collect();
                    if members.len() >= 2 {
                        self.link_groups.push(crate::data::links::LinkGroup {
                            id: gid,
                            field,
                            members,
                            label,
                        });
                        if gid >= self.next_link_group_id {
                            self.next_link_group_id = gid + 1;
                        }
                    }
                }
                self.text.clear();
            }
            "prop" => {
                if let Some(f) = self.cur_field.as_mut() {
                    if !self.prop_name.is_empty() {
                        let t = self.text.trim().to_string();
                        f.set_property(&self.prop_name, &t);
                    }
                }
                self.prop_name.clear();
                self.text.clear();
            }
            "field" => {
                if let Some(f) = self.cur_field.take() {
                    if let Some(c) = self.coll.as_mut() {
                        c.add_field(f);
                    }
                }
                self.text.clear();
            }
            "bibtex-preamble" => {
                if let Some(c) = self.coll.as_mut() {
                    c.bibtex_preamble = self.text.clone();
                }
                self.text.clear();
            }
            "macro" => {
                if let Some(c) = self.coll.as_mut() {
                    let m = self.macro_name.clone();
                    c.macros.push((m, self.text.clone()));
                }
                self.macro_name.clear();
                self.text.clear();
            }
            "entry" => {
                if let Some(en) = self.cur_entry.take() {
                    if let Some(c) = self.coll.as_mut() {
                        c.add_entry(en);
                    }
                }
                self.text.clear();
            }
            "borrower" => {
                if let Some(b) = self.cur_borrower.take() {
                    if let Some(c) = self.coll.as_mut() {
                        c.borrowers.push(b);
                    }
                }
            }
            "filter" => {
                if let Some(f) = self.cur_filter.take() {
                    if let Some(c) = self.coll.as_mut() {
                        c.filters.push(f);
                    }
                }
            }
            "rule" => {
                if let Some(r) = self.cur_rule.take() {
                    if let Some(f) = self.cur_filter.as_mut() {
                        f.rules.push(r);
                    }
                }
            }
            "year" | "month" | "day" => {
                // date parts of <cdate>/<mdate> only — a plain
                // <year>1990</year> field value inside an entry must
                // not be eaten by the date logic
                let parent_is_date = self
                    .stack
                    .last()
                    .map(|p| p == "cdate" || p == "mdate")
                    .unwrap_or(false);
                if parent_is_date {
                    match name {
                        "year" => self.date_year = self.text.clone(),
                        "month" => self.date_month = self.text.clone(),
                        "day" => self.date_day = self.text.clone(),
                        _ => {}
                    }
                } else {
                    self.field_end(name);
                }
                self.text.clear();
            }
            "cdate" | "mdate" => {
                let mut d = String::new();
                if !self.date_year.is_empty() {
                    d.push_str(&self.date_year);
                    if !self.date_month.is_empty() {
                        d.push_str(&format!("-{:02}", maybe_int(&self.date_month)));
                        if !self.date_day.is_empty() {
                            d.push_str(&format!("-{:02}", maybe_int(&self.date_day)));
                        }
                    }
                }
                if let Some(en) = self.cur_entry.as_mut() {
                    if name == "cdate" {
                        en.cdate = Some(d);
                    } else {
                        en.mdate = Some(d);
                    }
                }
                self.date_year.clear();
                self.date_month.clear();
                self.date_day.clear();
            }
            "image" => {
                self.img_attrs = None;
            }
            _ => {
                // end of a field-value element inside an entry
                self.field_end(name);
            }
        }
        self.text.clear();
    }

    /// Store (or join, for repeated multi-value elements) field text.
    fn field_end(&mut self, name: &str) {
        if self.cur_entry.is_none() || name.is_empty() {
            return;
        }
        // The C++ exporter writes multi-value fields with plural element
        // names (<authors><author>…</author></authors>); the reader maps
        // both forms onto the singular field name.
        let field_name = if let Some(f) = name.strip_suffix('s') {
            f.to_string()
        } else {
            name.to_string()
        };
        let matches = name == self.entry_field_name
            || field_name == self.entry_field_name
            || self.entry_field_name.is_empty();
        if !matches {
            return;
        }
        // for link fields the id attribute is authoritative, the text
        // only holds the linked entry title for readability
        let value = if !self.link_attr_id.is_empty() {
            let v = self.link_attr_id.clone();
            self.link_attr_id.clear();
            v
        } else {
            self.text.trim().to_string()
        };
        if !value.is_empty() || name == "loaned" {
            if let Some(en) = self.cur_entry.as_mut() {
                match en.fields.get_mut(&field_name) {
                    Some(existing) if !existing.is_empty() => {
                        if !existing.contains(&value) {
                            existing.push_str("; ");
                            existing.push_str(&value);
                        }
                    }
                    _ => {
                        en.fields.insert(field_name.clone(), value);
                    }
                }
            }
        }
        self.entry_field_name.clear();
    }

    /// Handle text content.
    pub(crate) fn text(&mut self, t: &str) {
        self.text.push_str(t);
        // <image> data is base64 text directly inside the element
        if let Some(imga) = self.img_attrs.clone() {
            if self.stack.last().map(|s| s.as_str()) == Some("image") {
                let img = Image::from_base64(
                    imga.get("id").map(|s| s.as_str()).unwrap_or(""),
                    imga.get("format").map(|s| s.as_str()).unwrap_or("png"),
                    imga.get("width").and_then(|v| v.parse().ok()).unwrap_or(0),
                    imga.get("height").and_then(|v| v.parse().ok()).unwrap_or(0),
                    t,
                );
                self.images.insert(img);
            }
        }
    }
}

/// Read a full tellico XML document, returning the collection and images.
pub fn read_document(
    xml: &str,
) -> Result<(Collection, ImageStore, Vec<crate::data::links::LinkGroup>, i64), String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut st = State::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                let attrs = collect_attrs(&e);
                st.start(&name, &attrs);
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                st.end(&name);
            }
            Ok(Event::Empty(e)) => {
                // self-closing element: start + end with no text
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                let attrs = collect_attrs(&e);
                st.start(&name, &attrs);
                st.end(&name);
            }
            Ok(Event::Text(e)) => {
                let t = e
                    .xml_content()
                    .map(|s| s.into_owned())
                    .unwrap_or_default();
                st.text(&t);
            }
            Ok(Event::CData(e)) => {
                let t = String::from_utf8_lossy(&e).to_string();
                st.text(&t);
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error: {}", e)),
            _ => {}
        }
        buf.clear();
    }

    if st.coll.is_none() {
        return Err("no <collection> element found".to_string());
    }
    let coll = match st.coll.take() {
        Some(c) => c,
        None => return Err("no <collection> element found".to_string()),
    };
    // a file from before этап 32 holds bare id lists in the entries
    // (записи ссылались друг на друга) — convert them into invisible
    // link groups; a file saved with <linkGroups> is already there
    let mut doc = crate::data::document::Document {
        collections: vec![coll],
        active: 0,
        link_groups: std::mem::take(&mut st.link_groups),
        next_link_group_id: st.next_link_group_id,
        next_entry_id: 1,
        images: std::mem::take(&mut st.images),
        filename: None,
        dirty: false,
        imported: false,
    };
    crate::data::links::normalize(&mut doc);
    let coll = doc.collections.remove(0);
    Ok((
        coll,
        doc.images,
        doc.link_groups,
        doc.next_link_group_id,
    ))
}


#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tellico xmlns="http://periapsis.org/tellico/" syntaxVersion="11">
 <collection type="2" title="Books">
  <fields>
   <field flags="7" name="title" type="1" title="Title" format="1" category="General"/>
   <field flags="7" name="author" type="1" title="Author" format="2" category="General"/>
   <field name="genre" type="3" title="Genre" category="General" allowed="Fiction;Nonfiction">
    <prop name="bibtex">genre</prop>
   </field>
  </fields>
  <entry id="1">
   <title>The Dark Knight Returns</title>
   <author>Miller, Frank</author>
   <genre>Fiction</genre>
   <cdate calendar="gregorian"><year>2021</year><month>02</month><day>28</day></cdate>
  </entry>
 </collection>
</tellico>"#;

    #[test]
    fn parse_sample() {
        let (coll, _images, _g, _n) = read_document(SAMPLE).expect("parse");
        assert_eq!(coll.coll_type, CollectionType::Book);
        assert_eq!(coll.entry_count(), 1);
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "The Dark Knight Returns");
        assert_eq!(e.field("author"), "Miller, Frank");
        assert_eq!(e.cdate.as_deref(), Some("2021-02-28"));
        // prop parsed
        let g = coll.field_by_name("genre").unwrap();
        assert_eq!(
            g.borrow().property("bibtex").map(|s| s.as_str()),
            Some("genre")
        );
        // self-closing fields parsed
        assert!(coll.field_by_name("title").is_some());
        assert!(coll.field_by_name("author").is_some());
    }

    /// Self-closing <field/> elements (older syntax-9 style) must parse.
    #[test]
    fn parse_self_closing_fields() {
        let xml = r#"<tellico syntaxVersion="9">
 <collection title="My Coins" type="8">
  <fields>
   <field flags="8" title="Title" category="General" format="4" type="1" name="title"/>
   <field flags="6" title="Type" category="General" format="1" type="1" name="type"/>
   <field flags="3" title="Year" category="General" format="4" type="6" name="year"/>
  </fields>
  <entry id="0">
   <title>1974D Jefferson Nickel 0.05</title>
   <years>
    <year>1974</year>
   </years>
   <type>Jefferson Nickel</type>
  </entry>
 </collection>
</tellico>"#;
        let (coll, _images, _g, _n) = read_document(xml).expect("parse");
        assert_eq!(coll.fields.len(), 3);
        assert_eq!(coll.entry_count(), 1);
        let e = coll.entries[0].borrow();
        // <years><year>1974</year></years> — the singular value must
        // be stored under "year" (joined from the plural container)
        assert_eq!(e.field("year"), "1974");
        assert_eq!(e.field("type"), "Jefferson Nickel");
    }
}
