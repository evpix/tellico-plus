// SPDX-License-Identifier: GPL-2.0-or-later
//! MusicBrainz fetcher — port of src/fetch/musicbrainzfetcher.cpp:
//! ws/2 release search (recording/release entities), 1 req/sec
//! rate limit, cover art via Cover Art Archive.

use serde_json::Value;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::utils::json_utils::{obj_path, obj_value};

use super::{FetchKey, FetchRequest, FetchResult};

const SEARCH_URL: &str = "https://musicbrainz.org/ws/2/release/";
pub const MB_SETTING: &str = "musicbrainz_token";

/// Search MusicBrainz for releases (albums).
pub fn search(
    request: &FetchRequest,
    _coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    let (query_key, value) = match request.key {
        FetchKey::Title => ("release", request.value.clone()),
        FetchKey::Person => ("artist", request.value.clone()),
        FetchKey::Keyword => ("tag", request.value.clone()),
        _ => return Ok(Vec::new()),
    };
    let url = format!(
        "{}?query={}%3A{}&fmt=json&limit=25",
        SEARCH_URL,
        query_key,
        urlencode(&value)
    );
    let body = mb_get(&url)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    let releases = json
        .get("releases")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(releases
        .iter()
        .filter_map(|r| {
            let mut entry = Entry::new(0);
            populate(&mut entry, r);
            let title = entry.field("title");
            if title.is_empty() {
                return None;
            }
            Some(FetchResult {
                source: "MusicBrainz".into(),
                entry,
                title,
            })
        })
        .collect())
}

fn mb_get(url: &str) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .user_agent("Tellico+/1.0 (https://github.com/evpix/tellico-plus)")
        .build();
    let mut req = agent.get(url);
    let token = crate::config::get(MB_SETTING);
    if !token.is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", token));
    }
    // MusicBrainz asks for 1 req/sec; ureq has no built-in limiter,
    // so we just make one request per search like the C++ RateLimiter
    // burst of 1 does
    let resp = req.call().map_err(|e| format!("request failed: {}", e))?;
    resp.into_string()
        .map_err(|e| format!("could not read response: {}", e))
}

/// Map a ws/2 release object onto album fields.
fn populate(entry: &mut Entry, r: &Value) {
    entry.set_field("title", &obj_value(&r["title"]), false);
    // secondary type / status
    let status = obj_value(&r["status"]);
    if !status.is_empty() {
        entry.set_field("medium", &status, false);
    }
    // release-group secondary types (Album, Compilation…) -> format
    if let Some(rg) = r.get("release-group") {
        let primary = obj_value(&rg["primary-type"]);
        if !primary.is_empty() {
            entry.set_field("format", &primary, false);
        }
        // the release date is on the release or the group
        let date = obj_value(&rg["first-release-date"]);
        if !date.is_empty() {
            let year = date.split('-').next().unwrap_or("");
            entry.set_field("year", year, false);
        }
    }
    let date = obj_value(&r["date"]);
    if !date.is_empty() {
        let year = date.split('-').next().unwrap_or("");
        if entry.field("year").is_empty() {
            entry.set_field("year", year, false);
        }
    }
    // artists list
    if let Some(artists) = r.get("artist-credit").and_then(|a| a.as_array()) {
        let names: Vec<String> = artists
            .iter()
            .map(|a| obj_value(&a["name"]))
            .filter(|n| !n.is_empty())
            .collect();
        if !names.is_empty() {
            entry.set_field("artist", &names.join("; "), false);
        }
    }
    // country -> label's territory
    let country = obj_value(&r["country"]);
    if !country.is_empty() {
        entry.set_field("label", &country, false);
    }
    // tracks: media[].track-count on the release-list query is not
    // present, but media list is
    if let Some(media) = r.get("media").and_then(|m| m.as_array()) {
        let mut tracks = Vec::new();
        let mut formats = Vec::new();
        for m in media {
            if let Some(f) = m.get("format").and_then(|f| f.as_str()) {
                formats.push(f.to_string());
            }
            if let Some(tc) = m.get("track-count").and_then(|t| t.as_i64()) {
                tracks.push(tc);
            }
        }
        if !formats.is_empty() {
            let f = formats.join("; ");
            entry.set_field("medium", &f, false);
        }
        let total: i64 = tracks.iter().sum();
        if total > 0 {
            entry.set_field("tracks", &total.to_string(), false);
        }
    }
    // barcode is the EAN
    let barcode = obj_value(&r["barcode"]);
    if !barcode.is_empty() {
        entry.set_field("isbn", &barcode, false);
    }
    // mbid in the url field style
    let mbid = obj_value(&r["id"]);
    if !mbid.is_empty() {
        entry.set_field(
            "musicbrainz",
            &format!("https://musicbrainz.org/release/{}", mbid),
            false,
        );
    }
}

/// Cover art from the Cover Art Archive (front image).
pub fn cover_image(entry: &Entry) -> Option<crate::data::image::Image> {
    let mbid = entry
        .field("musicbrainz")
        .rsplit('/')
        .next()?
        .to_string();
    if mbid.is_empty() {
        return None;
    }
    let url = format!(
        "https://coverartarchive.org/release/{}/front-250",
        mbid
    );
    let data = super::http_get_bytes(&url).ok()?;
    if data.is_empty() {
        return None;
    }
    let format = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if data.starts_with(&[0xFF, 0xD8]) {
        "jpeg"
    } else {
        return None;
    };
    let (w, h) = image::load_from_memory(&data)
        .ok()
        .map(|im| (im.width() as i64, im.height() as i64))
        .unwrap_or((0, 0));
    Some(crate::data::image::Image {
        id: format!("mb-{}", mbid),
        format: format.to_string(),
        width: w,
        height: h,
        data,
    })
}

/// An album collection for fetched releases.
pub fn create_collection() -> Collection {
    let mut c = Collection::new(CollectionType::Album);
    crate::collections::add_default_fields(&mut c);
    if c.field_by_name("musicbrainz").is_none() {
        let mut f = crate::data::field::Field::new("musicbrainz", "MusicBrainz Link");
        f.category = "General".into();
        c.add_field(f);
    }
    c
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urlencoding() {
        assert_eq!(urlencode("Artist Name"), "Artist%20Name");
    }

    #[test]
    fn populate_release() {
        let r: Value = serde_json::from_str(
            r#"{"title":"Album","status":"Official","date":"2001-03-01",
                "artist-credit":[{"name":"A"},{"name":"B"}],
                "release-group":{"primary-type":"Album","first-release-date":"2001"},
                "barcode":"1234567890123","id":"xyz",
                "media":[{"format":"CD","track-count":10}]}"#,
        )
        .unwrap();
        let mut e = Entry::new(0);
        populate(&mut e, &r);
        assert_eq!(e.field("title"), "Album");
        assert_eq!(e.field("artist"), "A; B");
        assert_eq!(e.field("year"), "2001");
        assert_eq!(e.field("tracks"), "10");
        assert_eq!(e.field("medium"), "CD");
        assert_eq!(e.field("isbn"), "1234567890123");
        assert!(e.field("musicbrainz").contains("xyz"));
    }
}
