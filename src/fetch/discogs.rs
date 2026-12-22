// SPDX-License-Identifier: GPL-2.0-or-later
//! Discogs fetcher — port of src/fetch/discogsfetcher.cpp: the
//! /database/search endpoint with a personal access token, populating
//! music collection fields (artist, album, year, label, genre,
//! tracklist via /releases/{id}).

use serde_json::Value;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::utils::json_utils::{obj_path, obj_value};

use super::{FetchKey, FetchRequest, FetchResult};

const SEARCH_URL: &str = "https://api.discogs.com/database/search";
pub const DISCOGS_SETTING: &str = "discogs_token";

/// Search Discogs for releases.
pub fn search(
    request: &FetchRequest,
    _coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    let token = crate::config::get(DISCOGS_SETTING);
    if token.is_empty() {
        return Err("Discogs API token not set — set it in Settings".into());
    }
    let mut params = String::new();
    match request.key {
        FetchKey::Title => params = format!("release_title={}", urlencode(&request.value)),
        FetchKey::Person => params = format!("artist={}", urlencode(&request.value)),
        FetchKey::Keyword => params = format!("q={}", urlencode(&request.value)),
        FetchKey::UPC | FetchKey::ISBN => {
            params = format!("barcode={}", urlencode(&request.value))
        }
        _ => return Ok(Vec::new()),
    }
    let url = format!("{}?{}&type=release&per_page=25", SEARCH_URL, params);
    let body = dg_get(&url, &token)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    let results = json
        .get("results")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(results
        .iter()
        .filter_map(|r| {
            let mut entry = Entry::new(0);
            populate_search(&mut entry, r);
            let title = entry.field("title");
            if title.is_empty() {
                return None;
            }
            Some(FetchResult {
                source: "Discogs".into(),
                entry,
                title,
            })
        })
        .collect())
}

fn dg_get(url: &str, token: &str) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .user_agent("Tellico+/1.0 (https://github.com/evpix/tellico-plus)")
        .build();
    let resp = agent
        .get(url)
        .set("Authorization", &format!("Discogs token={}", token))
        .call()
        .map_err(|e| format!("request failed: {}", e))?;
    resp.into_string()
        .map_err(|e| format!("could not read response: {}", e))
}

/// Map a search result onto album fields.
fn populate_search(entry: &mut Entry, r: &Value) {
    // title comes as "Artist - Album, the" or "Album"
    let title = obj_value(&r["title"]);
    if title.is_empty() {
        return;
    }
    let year = obj_value(&r["year"]);
    let (artist, album) = match title.rsplit_once(" - ") {
        Some((a, al)) => (a.trim().to_string(), al.trim().to_string()),
        None => (String::new(), title.clone()),
    };
    entry.set_field("title", &album, false);
    if !artist.is_empty() {
        entry.set_field("artist", &artist, false);
    }
    if !year.is_empty() {
        entry.set_field("year", &year, false);
    }
    // genres+styles -> genre
    let mut genres: Vec<String> = Vec::new();
    for key in ["genre", "style"] {
        if let Some(arr) = r.get(key).and_then(|g| g.as_array()) {
            for g in arr {
                let v = obj_value(g);
                if !v.is_empty() {
                    genres.push(v);
                }
            }
        }
    }
    if !genres.is_empty() {
        entry.set_field("genre", &genres.join("; "), false);
    }
    // labels: "Label – catno"
    if let Some(labels) = r.get("label").and_then(|l| l.as_array()) {
        let ls: Vec<String> = labels
            .iter()
            .map(|l| obj_value(l).split(" – ").next().unwrap_or("").to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !ls.is_empty() {
            entry.set_field("label", &ls.join("; "), false);
        }
    }
    // format list
    if let Some(formats) = r.get("format").and_then(|f| f.as_array()) {
        let fs: Vec<String> = formats.iter().map(|f| obj_value(f)).collect();
        if !fs.is_empty() {
            entry.set_field("medium", &fs.join("; "), false);
        }
    }
    // the discogs release id for a later detail fetch
    let rid = obj_value(&r["id"]);
    if !rid.is_empty() {
        entry.set_field("discogs", &format!("https://www.discogs.com/release/{}", rid), false);
    }
    // cover: the thumb in the search response
    let thumb = obj_path(r, &["cover_image"]);
    if !thumb.is_empty() {
        entry.set_field("cover", &format!("discogs:{}", thumb), false);
    }
}

/// Fetch the full release detail (tracklist), like fetchEntryHook.
pub fn fetch_details(entry: &mut Entry) -> Result<(), String> {
    let token = crate::config::get(DISCOGS_SETTING);
    let rid = entry
        .field("discogs")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    if rid.is_empty() || token.is_empty() {
        return Ok(()); // nothing to do
    }
    let url = format!("https://api.discogs.com/releases/{}", rid);
    let body = dg_get(&url, &token)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    // tracklist
    if let Some(tracks) = json.get("tracklist").and_then(|t| t.as_array()) {
        let mut list = Vec::new();
        for t in tracks {
            let pos = obj_value(&t["position"]);
            let title = obj_value(&t["title"]);
            if title.is_empty() {
                continue;
            }
            if pos.is_empty() {
                list.push(title);
            } else {
                list.push(format!("{} - {}", pos, title));
            }
        }
        if !list.is_empty() {
            entry.set_field("track", &list.join("; "), false);
        }
    }
    Ok(())
}

/// Download the cover image for an entry with a "discogs:" cover field.
pub fn cover_image(entry: &Entry) -> Option<crate::data::image::Image> {
    let url = entry.field("cover").strip_prefix("discogs:")?.to_string();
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
        id: format!("dg-{}", url.rsplit('/').next().unwrap_or("x")),
        format: format.to_string(),
        width: w,
        height: h,
        data,
    })
}

/// A music collection for fetched releases.
pub fn create_collection() -> Collection {
    let mut c = Collection::new(CollectionType::Album);
    crate::collections::add_default_fields(&mut c);
    if c.field_by_name("discogs").is_none() {
        let mut f = crate::data::field::Field::new("discogs", "Discogs Link");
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
    fn search_result_mapping() {
        let r: Value = serde_json::from_str(
            r#"{"title":"Artist - Album Title","year":"1999",
                "genre":["Jazz"],"style":["Fusion"],
                "label":["Label One – L1"],"format":["CD","Vinyl"],
                "id":12345,"cover_image":"https://img.example/x.jpg"}"#,
        )
        .unwrap();
        let mut e = Entry::new(0);
        populate_search(&mut e, &r);
        assert_eq!(e.field("title"), "Album Title");
        assert_eq!(e.field("artist"), "Artist");
        assert_eq!(e.field("year"), "1999");
        assert_eq!(e.field("genre"), "Jazz; Fusion");
        assert_eq!(e.field("label"), "Label One");
        assert_eq!(e.field("medium"), "CD; Vinyl");
        assert_eq!(e.field("discogs"), "https://www.discogs.com/release/12345");
        assert_eq!(e.field("cover"), "discogs:https://img.example/x.jpg");
    }

    #[test]
    fn no_token_error() {
        std::env::set_var("HOME", "/tmp/tellico-dg-test");
        let req = FetchRequest::new(FetchKey::Title, "x");
        let err = search(&req, CollectionType::Album).unwrap_err();
        assert!(err.contains("token not set"));
    }
}
