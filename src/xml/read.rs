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
        let k = a.key.to_string();
        // W57-3: `value` is the RAW attribute text (`&amp;` stays
        // escaped); a real XML parser resolves the entities — so do we
        let v = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map(|v| v.into_owned())
            .unwrap_or_else(|_| a.value.to_string());
        m.insert(k, v);
    }
    m
}

/// W57-3: resolve a general entity reference from the text flow —
/// `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#NN;`, `&#xHH;`.
/// quick-xml reports them as separate `Event::GeneralRef`s, which the
/// reader used to drop: every `&`, `<`, `>` and `"` in a field value
/// vanished on load. Unknown entities stay as written.
pub(crate) fn resolve_general_ref(r: &str) -> String {
    match r {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        _ => {
            if let Some(num) = r.strip_prefix('#') {
                let cp = if let Some(h) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                    u32::from_str_radix(h, 16).ok()
                } else {
                    num.parse::<u32>().ok()
                };
                if let Some(ch) = cp.and_then(char::from_u32) {
                    return ch.to_string();
                }
            }
            format!("&{};", r)
        }
    }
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
    /// the invisible link groups (
    /// (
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
    /// the invisible link group being read (
    cur_group: Option<(i64, String, String)>,
    date_year: String,
    date_month: String,
    date_day: String,
    /// W57-3: table cells being read (`<tracks><track><column>…`)
    table_row: Vec<String>,
    table_buf: String,
    table_cell: bool,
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
            table_row: Vec::new(),
            table_buf: String::new(),
            table_cell: false,
        }
    }

    /// The element is the container of a table field: the original
    /// Tellico writes `<tracks><track><column>…` — the plural of the
    /// field name holds the rows, each row is named after the field;
    /// this program writes the plain value into the field element
    /// itself. Returns the field name.
    fn table_field_for(&self, el: &str) -> Option<String> {
        let c = self.coll.as_ref()?;
        if let Some(f) = c.field_by_name(el) {
            if matches!(f.borrow().field_type, FieldType::Table | FieldType::Table2) {
                return Some(el.to_string());
            }
        }
        c.field_names().into_iter().find(|n| {
            c.field_by_name(n)
                .map(|f| {
                    matches!(f.borrow().field_type, FieldType::Table | FieldType::Table2)
                        && crate::xml::write::plural_of(n) == el
                })
                .unwrap_or(false)
        })
    }

    /// The element name is a field of the collection with a date type
    /// (W57-3: custom Date fields are written as
    /// `<name><year>…</year>…</name>` like cdate/mdate and were never
    /// read back — the value turned into bogus `year`/`month`/`day`
    /// fields).
    fn is_date_field(&self, name: &str) -> bool {
        self.coll
            .as_ref()
            .and_then(|c| c.field_by_name(name))
            .map(|f| matches!(f.borrow().field_type, FieldType::Date))
            .unwrap_or(false)
    }

    /// Map an entry element name onto the field name: the exact name
    /// when it is a field (`<pages>` — a field whose name ends in `s`
    /// used to lose its value), else the singular form for the
    /// plural containers of the C++ writer (`<authors><author>`).
    fn resolve_field_name(&self, name: &str) -> String {
        let is_field = |n: &str| {
            self.coll
                .as_ref()
                .map(|c| c.field_by_name(n).is_some())
                .unwrap_or(false)
        };
        if is_field(name) {
            return name.to_string();
        }
        match name.strip_suffix('s') {
            Some(singular) if is_field(singular) => singular.to_string(),
            _ => name.to_string(),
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
                // W57-3: the default value is edited in the Fields
                // dialog but was never read back
                if let Some(d) = attrs.get("default") {
                    f.default_value = d.clone();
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
            // an invisible link group (
            // link list, stored separately from the entries
            "group" => {
                if self.cur_entry.is_none() {
                    let gid = attrs
                        .get("id")
                        .and_then(|v| v.parse::<i64>().ok())
                        .unwrap_or(0);
                    let field = attrs.get("field").cloned().unwrap_or_default();
                    if gid > 0 && !field.is_empty() {
                        // an optional custom display name (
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
                    // W57-3: table fields — `<tracks><track><column>…`
                    // `<column>…</track></tracks>`: a cell belongs to
                    // the row, a row starts inside the table field
                    self.table_cell = name == "column";
                    if !self.table_cell {
                        let parent = self.stack.last().cloned().unwrap_or_default();
                        if self.table_field_for(&parent).is_some() {
                            self.table_row.clear();
                        }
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
            // entry ids (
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
                    c.bibtex_preamble = self.text.trim().to_string();
                }
                self.text.clear();
            }
            "macro" => {
                if let Some(c) = self.coll.as_mut() {
                    let m = self.macro_name.clone();
                    c.macros.push((m, self.text.trim().to_string()));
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
                let parent_is_date = self.stack.last().map(|p| {
                    p == "cdate" || p == "mdate" || self.is_date_field(p)
                }).unwrap_or(false);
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
                let d = self.take_date();
                if let Some(en) = self.cur_entry.as_mut() {
                    if name == "cdate" {
                        en.cdate = Some(d);
                    } else {
                        en.mdate = Some(d);
                    }
                }
            }
            "image" => {
                self.img_attrs = None;
            }
            // W57-3: `<entryTitle>` is written as a child element of the
            // collection but was read only as an attribute
            "entryTitle" => {
                if self.cur_entry.is_none() {
                    let t = self.text.trim().to_string();
                    if !t.is_empty() {
                        if let Some(c) = self.coll.as_mut() {
                            c.entry_title = t;
                        }
                    }
                }
            }
            _ => {
                if self.cur_entry.is_some() && name == "column" {
                    // W57-3: one table cell
                    self.table_cell = false;
                    self.table_row.push(self.text.trim().to_string());
                } else if self.cur_entry.is_some()
                    && self
                        .stack
                        .last()
                        .map(|p| self.table_field_for(p).is_some())
                        .unwrap_or(false)
                {
                    // a table row ends
                    self.table_buf.push_str(&self.table_row.join("::"));
                    self.table_buf.push('\u{2028}');
                    self.table_row.clear();
                } else if self.cur_entry.is_some() && self.table_field_for(name).is_some() {
                    // the table container ends: the assembled rows are
                    // the value (a plain-text table field has no rows)
                    if self.table_buf.is_empty() {
                        self.field_end(name);
                    } else {
                        let name = self.table_field_for(name).unwrap_or_default();
                        let mut v = std::mem::take(&mut self.table_buf);
                        while v.ends_with('\u{2028}') {
                            v.pop();
                        }
                        if !v.is_empty() {
                            if let Some(en) = self.cur_entry.as_mut() {
                                en.fields.insert(name.to_string(), v);
                            }
                        }
                    }
                } else if self.cur_entry.is_some() && self.is_date_field(name) {
                    // a custom Date field
                    let d = self.take_date();
                    if !d.is_empty() {
                        if let Some(en) = self.cur_entry.as_mut() {
                            en.fields.insert(name.to_string(), d);
                        }
                    }
                } else {
                    // end of a field-value element inside an entry
                    self.field_end(name);
                }
            }
        }
        self.text.clear();
    }

    /// Assemble `yyyy-MM-dd` from the `<year>/<month>/<day>` parts
    /// read since the last date element ended.
    fn take_date(&mut self) -> String {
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
        self.date_year.clear();
        self.date_month.clear();
        self.date_day.clear();
        d
    }

    /// Store (or join, for repeated multi-value elements) field text.
    fn field_end(&mut self, name: &str) {
        if self.cur_entry.is_none() || name.is_empty() {
            return;
        }
        // The C++ exporter writes multi-value fields with plural element
        // names (<authors><author>…</author></authors>); the reader maps
        // both forms onto the singular field name.
        let field_name = self.resolve_field_name(name);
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
                        // W57-3: whole values are compared — the old
                        // substring test dropped a later value that was
                        // contained in an earlier one ("Jo" after "Jo Smith")
                        let duplicate = existing.split("; ").any(|v| v == value);
                        if !duplicate {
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
                    t.trim(),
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
    // W57-3: NO trimming of text events — with it quick-xml also
    // strips the spaces next to an entity reference (`Tom &amp; Jerry`
    // came back as `Tom&Jerry`); the consumers trim where needed
    reader.config_mut().trim_text(false);
    let mut st = State::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.local_name().to_string();
                let attrs = collect_attrs(&e);
                st.start(&name, &attrs);
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().to_string();
                st.end(&name);
            }
            Ok(Event::Empty(e)) => {
                // self-closing element: start + end with no text
                let name = e.local_name().to_string();
                let attrs = collect_attrs(&e);
                st.start(&name, &attrs);
                st.end(&name);
            }
            Ok(Event::Text(e)) => {
                let t = e.as_ref().to_string();
                st.text(&t);
            }
            Ok(Event::CData(e)) => {
                let t = e.as_ref().to_string();
                st.text(&t);
            }
            Ok(Event::GeneralRef(e)) => {
                // W57-3: `&amp;`, `&lt;`, … are separate events
                let t = resolve_general_ref(e.as_ref());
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
    // a file from before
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

    /// W57-3: entities must survive a round trip — `&amp;`, `&lt;`,
    /// `&gt;`, `&quot;`, numeric refs — in text AND attributes.
    #[test]
    fn entities_round_trip() {
        let xml = r#"<tellico syntaxVersion="11">
 <collection title="Facts &amp; Figures" type="2" entryTitle="title">
  <fields>
   <field flags="7" name="title" type="1" title="Title" format="1" category="General"/>
  </fields>
  <entry id="1"><title>Tom &amp; Jerry &lt;3 &quot;quoted&quot; &gt; end &#65;&#x42;</title></entry>
  <entryTitle>label</entryTitle>
 </collection>
</tellico>"#;
        let (coll, _i, _g, _n) = read_document(xml).expect("parse");
        assert_eq!(coll.title, "Facts & Figures");
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "Tom & Jerry <3 \"quoted\" > end AB");
        drop(e);
        assert_eq!(coll.entry_title, "label", "the entryTitle child element is read");
    }

    /// W57-3: a field whose name ends in `s` keeps its value, table
    /// cells are reassembled, a custom Date field reads back, and the
    /// default value round-trips.
    #[test]
    fn plural_names_tables_dates_and_defaults() {
        let mut coll = Collection::new(CollectionType::Album);
        coll.add_field(Field::new_typed("title", "Title", FieldType::Line));
        coll.add_field(Field::new_typed("pages", "Pages", FieldType::Number));
        coll.add_field(Field::new_typed("author", "Author", FieldType::Line));
        coll.add_field(Field::new_typed("tracks", "Tracks", FieldType::Table));
        let mut bought = Field::new_typed("bought", "Bought", FieldType::Date);
        bought.default_value = "2020-01-01".into();
        coll.add_field(bought);
        let mut e = Entry::new(1);
        e.set_field("pages", "123", false);
        e.set_field("tracks", "1::Song A::3:20\u{2028}2::Song B::4:05", false);
        e.set_field("bought", "2019-05-06", false);
        coll.add_entry(e);
        let doc = crate::data::document::Document {
            collections: vec![coll],
            active: 0,
            link_groups: vec![],
            next_link_group_id: 1,
            next_entry_id: 2,
            images: ImageStore::new(),
            filename: None,
            dirty: false,
            imported: false,
        };
        let xml = crate::xml::write::write_document(&doc).unwrap();
        assert!(xml.contains(r#"default="2020-01-01""#), "default written");
        let (back, _i, _g, _n) = read_document(&xml).expect("parse");
        let e = back.entries[0].borrow();
        assert_eq!(e.field("pages"), "123");
        assert_eq!(e.field("bought"), "2019-05-06");
        assert_eq!(e.field("year"), "", "no bogus date parts");
        assert!(e.field("pages").is_empty() == false);
        drop(e);
        assert_eq!(
            back.field_by_name("bought").unwrap().borrow().default_value,
            "2020-01-01"
        );
        // the original Tellico table layout
        let xml = r#"<tellico syntaxVersion="11"><collection type="4" title="Album">
  <fields><field name="tracks" title="Tracks" type="8" category="General"/></fields>
  <entry id="1"><title>T</title>
   <tracks>
    <track><column>1</column><column>Song A</column><column>3:20</column></track>
    <track><column>2</column><column>Song B</column><column>4:05</column></track>
   </tracks>
  </entry></collection></tellico>"#;
        let (coll, _i, _g, _n) = read_document(xml).expect("parse");
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("tracks"), "1::Song A::3:20\u{2028}2::Song B::4:05");
        assert_eq!(e.field("column"), "", "no bogus column field");
    }

    /// W57-3: a later value that is a substring of an earlier one is
    /// still added.
    #[test]
    fn multi_value_substring_not_dropped() {
        let xml = r#"<tellico syntaxVersion="11"><collection type="2" title="B">
  <fields><field name="author" title="Author" type="1" category="General"/></fields>
  <entry id="1"><authors><author>Jo Smith</author><author>Jo</author></authors></entry>
 </collection></tellico>"#;
        let (coll, _i, _g, _n) = read_document(xml).expect("parse");
        assert_eq!(coll.entries[0].borrow().field("author"), "Jo Smith; Jo");
    }
}
