// SPDX-License-Identifier: GPL-2.0-or-later
//! Fetch framework — port of src/fetch/ (fetcher.h, fetchrequest,
//! fetchresult, fetchmanager). HTTP through `ureq` (Rust-native,
//! rustls TLS — no Qt-network), synchronous: the GUI runs a search
//! from a dialog and collects results.

pub mod boardgamegeek;
pub mod discogs;
pub mod musicbrainz;
pub mod openlibrary;
pub mod sru;
pub mod themoviedb;

use std::collections::HashMap;

use crate::data::collection::CollectionType;
use crate::data::entry::Entry;

/// Search keys, matching the C++ FetchKey enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FetchKey {
    Title,
    Person,
    ISBN,
    UPC,
    Keyword,
    DOI,
    ArxivID,
    PubmedID,
    LCCN,
    Raw,
}

impl FetchKey {
    pub fn label(self) -> &'static str {
        match self {
            FetchKey::Title => "Title",
            FetchKey::Person => "Person",
            FetchKey::ISBN => "ISBN",
            FetchKey::UPC => "UPC/EAN",
            FetchKey::Keyword => "Keyword",
            FetchKey::DOI => "DOI",
            FetchKey::ArxivID => "arXiv ID",
            FetchKey::PubmedID => "Pubmed ID",
            FetchKey::LCCN => "LCCN",
            FetchKey::Raw => "Raw query",
        }
    }
}

/// A search request (key + value).
#[derive(Debug, Clone)]
pub struct FetchRequest {
    pub key: FetchKey,
    pub value: String,
}

impl FetchRequest {
    pub fn new(key: FetchKey, value: &str) -> FetchRequest {
        FetchRequest {
            key,
            value: value.to_string(),
        }
    }
}

/// One result found by a fetcher: an entry ready to add.
#[derive(Debug, Clone)]
pub struct FetchResult {
    pub source: String,
    pub entry: Entry,
    /// description shown in the result list (usually the title)
    pub title: String,
}

/// Which sources are available (like FetchManager's registerFetcher).
pub fn available_fetchers(coll_type: CollectionType) -> Vec<&'static str> {
    let mut v = Vec::new();
    match coll_type {
        CollectionType::Book | CollectionType::Bibtex | CollectionType::ComicBook => {
            v.push("OpenLibrary");
            v.push("LoC SRU");
        }
        CollectionType::Video => {
            v.push("TheMovieDB");
        }
        CollectionType::Album => {
            v.push("MusicBrainz");
            v.push("Discogs");
        }
        CollectionType::BoardGame => {
            v.push("BoardGameGeek");
        }
        _ => {}
    }
    v
}

/// Search one source. Returns the results or an error message.
/// Like Fetch::Fetcher::startSearch + signalResultFound, but
/// synchronous and collected.
pub fn search(
    source: &str,
    request: &FetchRequest,
    coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    match source {
        "OpenLibrary" => openlibrary::search(request, coll_type),
        "TheMovieDB" => themoviedb::search(request, coll_type),
        "MusicBrainz" => musicbrainz::search(request, coll_type),
        "Discogs" => discogs::search(request, coll_type),
        "BoardGameGeek" => boardgamegeek::search(request, coll_type),
        "LoC SRU" => sru::search(request, coll_type),
        _ => Err(format!("unknown source {}", source)),
    }
}

/// Shared HTTP GET returning the response text (with the Tellico+
/// user agent, like Tellico::addUserAgent).
pub fn http_get(url: &str) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .user_agent("Tellico+/1.0 (https://github.com/evpix/tellico-plus)")
        .build();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("request failed: {}", e))?;
    resp.into_string()
        .map_err(|e| format!("could not read response: {}", e))
}

/// Shared HTTP GET returning raw bytes (images).
pub fn http_get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .user_agent("Tellico+/1.0 (https://github.com/evpix/tellico-plus)")
        .build();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("request failed: {}", e))?;
    let mut reader = resp.into_reader();
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut buf)
        .map_err(|e| format!("could not read response: {}", e))?;
    Ok(buf)
}

/// A little cache of already-run searches (like the fetcher entry dict).
#[derive(Default)]
pub struct FetchCache {
    pub results: HashMap<String, Vec<FetchResult>>,
}

impl FetchCache {
    pub fn insert(&mut self, key: (String, String), results: Vec<FetchResult>) {
        let k = format!("{}\u{1}{}", key.0, key.1);
        self.results.insert(k, results);
    }
    pub fn get(&self, source: &str, value: &str) -> Option<&Vec<FetchResult>> {
        self.results
            .get(&format!("{}\u{1}{}", source, value))
    }
}
