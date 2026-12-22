// SPDX-License-Identifier: GPL-2.0-or-later
//! TheMovieDB fetcher — port of src/fetch/themoviedbfetcher.cpp
//! (v3 /search/movie API with the v3 read access token).

use serde_json::Value;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::data::image::Image;
use crate::utils::json_utils::{obj_path, obj_value};

use super::{FetchKey, FetchRequest, FetchResult};

const SEARCH_URL: &str = "https://api.themoviedb.org/3/search/movie";

/// The v3 read access token (API key) — set from the config in the GUI.
pub const TMDB_TOKEN_SETTING: &str = "tmdb_token";

/// Search TheMovieDB for a movie by title.
pub fn search(
    request: &FetchRequest,
    _coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    let (param, value) = match request.key {
        FetchKey::Title => ("query", request.value.clone()),
        FetchKey::ISBN | FetchKey::UPC => {
            // no ISBN on movies, the C++ uses it for IMDB id lookups
            return Ok(Vec::new());
        }
        FetchKey::Person => {
            // the C++ version searches by cast member
            return search_by_person(&request.value);
        }
        _ => return Ok(Vec::new()),
    };
    let url = format!("{}?{}={}", SEARCH_URL, param, urlencode(&value));
    let body = tmdb_get(&url)?;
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
            populate(&mut entry, r);
            let title = entry.field("title");
            if title.is_empty() {
                return None;
            }
            Some(FetchResult {
                source: "TheMovieDB".into(),
                entry,
                title,
            })
        })
        .collect())
}

fn search_by_person(name: &str) -> Result<Vec<FetchResult>, String> {
    // /3/search/person first, then their most known movies
    let url = format!("https://api.themoviedb.org/3/search/person?query={}", urlencode(name));
    let body = tmdb_get(&url)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    let person_id = obj_path(&json, &["results", "0", "id"]);
    if person_id.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://api.themoviedb.org/3/person/{}/movie_credits",
        person_id
    );
    let body = tmdb_get(&url)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    let movies = json
        .get("cast")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(movies
        .iter()
        .filter_map(|r| {
            let mut entry = Entry::new(0);
            populate(&mut entry, r);
            let title = entry.field("title");
            if title.is_empty() {
                return None;
            }
            Some(FetchResult {
                source: "TheMovieDB".into(),
                entry,
                title,
            })
        })
        .collect())
}

fn tmdb_get(url: &str) -> Result<String, String> {
    let token = crate::config::get(TMDB_TOKEN_SETTING);
    if token.is_empty() {
        return Err("TheMovieDB API token not set — set it in Settings".into());
    }
    let agent = ureq::AgentBuilder::new()
        .user_agent("Tellico+/1.0 (https://github.com/evpix/tellico-plus)")
        .build();
    let resp = agent
        .get(url)
        .set("Authorization", &format!("Bearer {}", token))
        .call()
        .map_err(|e| format!("request failed: {}", e))?;
    resp.into_string()
        .map_err(|e| format!("could not read response: {}", e))
}

/// Map a TMDB movie object onto a video entry, like
/// TheMovieDBFetcher::populate.
fn populate(entry: &mut Entry, obj: &Value) {
    entry.set_field("title", &obj_value(&obj["title"]), false);
    // original title as subtitle
    let ot = obj_value(&obj["original_title"]);
    if !ot.is_empty() && ot != entry.field("title") {
        entry.set_field("subtitle", &ot, false);
    }
    let year = obj_path(obj, &["release_date"]);
    let year = year.split('-').next().unwrap_or("").to_string();
    if !year.is_empty() {
        entry.set_field("year", &year, false);
    }
    // certification: they only give adult; skip
    entry.set_field("plot", &obj_value(&obj["overview"]), false);
    let rating = obj_path(obj, &["vote_average"]);
    if !rating.is_empty() {
        // 0..10 -> 1..5 like the C++ rounding
        if let Ok(r) = rating.parse::<f64>() {
            let stars = ((r / 10.0 * 5.0).round() as i64).clamp(1, 5);
            entry.set_field("rating", &stars.to_string(), false);
        }
    }
    // genre ids -> names
    if let Some(gids) = obj.get("genre_ids").and_then(|g| g.as_array()) {
        let names: Vec<String> = gids
            .iter()
            .filter_map(|g| genre_name(g.as_i64().unwrap_or(0)))
            .collect();
        if !names.is_empty() {
            entry.set_field("genre", &names.join("; "), false);
        }
    }
    // poster path -> image field with a URL id
    let poster = obj_path(obj, &["poster_path"]);
    if !poster.is_empty() {
        entry.set_field("cover", &format!("tmdb:{}", poster), false);
    }
    // people
    entry.set_field("director", &obj_path(obj, &["director"]), false);
}

/// The TMDB genre ids (from their public list).
fn genre_name(id: i64) -> Option<String> {
    let name = match id {
        28 => "Action",
        12 => "Adventure",
        16 => "Animation",
        35 => "Comedy",
        80 => "Crime",
        99 => "Documentary",
        18 => "Drama",
        10751 => "Family",
        14 => "Fantasy",
        36 => "History",
        27 => "Horror",
        10402 => "Musical",
        9648 => "Mystery",
        10749 => "Romance",
        878 => "Sci-Fi",
        10770 => "TV Movie",
        53 => "Thriller",
        10752 => "War",
        37 => "Western",
        _ => return None,
    };
    Some(name.into())
}

/// Download a poster image for an entry with a "tmdb:/path" cover field.
pub fn poster_image(entry: &Entry) -> Option<Image> {
    let poster = entry.field("cover").strip_prefix("tmdb:")?.to_string();
    let url = format!("https://image.tmdb.org/t/p/w342{}", poster);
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
    Some(Image {
        id: format!("tmdb{}", poster.trim_matches('/').replace('/', "-")),
        format: format.to_string(),
        width: w,
        height: h,
        data,
    })
}

/// A video collection for fetched movies.
pub fn create_collection() -> Collection {
    let mut c = Collection::new(CollectionType::Video);
    crate::collections::add_default_fields(&mut c);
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
