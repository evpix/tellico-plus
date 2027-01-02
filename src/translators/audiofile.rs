// SPDX-License-Identifier: GPL-2.0-or-later
//! Audio file importer — port of src/translators/audiofileimporter.cpp
//! without TagLib: reads ID3v1 and ID3v2.3/2.4 tags from MP3 files
//! directly, grouping tracks into albums (title + album artist).
//! Fields like the C++ version: title, artist, album artist (TPE2),
//! year, genre, track, comments.

use std::path::{Path, PathBuf};

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::collections::add_default_fields;

/// The tags extracted from one audio file.
#[derive(Debug, Default, Clone)]
pub struct AudioTags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String, // ID3v2 TPE2
    pub year: String,
    pub genre: String,
    pub track: String,
    pub comment: String,
    pub composer: String, // TCOM
    pub disc: String,     // TPOS
    pub duration: String, // from the MPEG header estimate
}

/// Read ID3v1 (last 128 bytes "TAG") and ID3v2 tags from an MP3 file.
pub fn read_tags(path: &Path) -> AudioTags {
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(_) => return AudioTags::default(),
    };
    let mut tags = AudioTags::default();
    if data.starts_with(b"ID3") {
        read_id3v2(&data, &mut tags);
    }
    // ID3v1 fallback (only fills empty fields)
    if data.len() > 128 {
        let tail = &data[data.len() - 128..];
        if &tail[0..3] == b"TAG" {
            let s = |r: &[u8]| String::from_utf8_lossy(r).trim_end_matches('\0').trim().to_string();
            if tags.title.is_empty() {
                tags.title = s(&tail[3..33]);
            }
            if tags.artist.is_empty() {
                tags.artist = s(&tail[33..63]);
            }
            if tags.album.is_empty() {
                tags.album = s(&tail[63..93]);
            }
            if tags.year.is_empty() {
                tags.year = s(&tail[93..97]);
            }
            if tags.comment.is_empty() {
                // v1.1: track in the last two bytes
                if tail[125] == 0 && tail[126] != 0 {
                    tags.track = tail[126].to_string();
                }
                tags.comment = s(&tail[97..125]);
            }
            if tags.genre.is_empty() {
                let g = tail[127];
                tags.genre = id3v1_genre(g).to_string();
            }
        }
    }
    if tags.duration.is_empty() {
        tags.duration = estimate_duration(&data);
    }
    tags
}

/// Map ID3v1 genre byte to the standard name (the 80 Winamp genres).
fn id3v1_genre(g: u8) -> &'static str {
    const NAMES: [&str; 78] = [
        "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip-Hop",
        "Jazz", "Metal", "New Age", "Oldies", "Other", "Pop", "R&B", "Rap", "Reggae", "Rock",
        "Techno", "Industrial", "Alternative", "Ska", "Death Metal", "Pranks", "Soundtrack",
        "Euro-Techno", "Ambient", "Trip-Hop", "Vocal", "Jazz+Funk", "Fusion", "Trance",
        "Classical", "Instrumental", "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise",
        "Alternative Rock", "Bass", "Soul", "Punk", "Space", "Meditative", "Instrumental Pop",
        "Instrumental Rock", "Ethnic", "Gothic", "Darkwave", "Techno-Industrial", "Electronic",
        "Pop-Folk", "Eurodance", "Dream", "Southern Rock", "Comedy", "Cult", "Gangsta", "Top 40",
        "Christian Rap", "Pop/Funk", "Jungle", "Native US", "Cabaret", "New Wave", "Psychedelic",
        "Rave", "Showtunes", "Trailer", "Lo-Fi", "Tribal", "Acid Punk", "Acid Jazz", "Pop",
        "Eurodisco", "Dance Hall",
    ];
    NAMES.get(g as usize).copied().unwrap_or("")
}

fn read_id3v2(data: &[u8], tags: &mut AudioTags) {
    // header: "ID3" ver major minor flags size(4 syncsafe)
    if data.len() < 10 {
        return;
    }
    let ver = data[3];
    let _flags = data[5];
    let size = syncsafe(&data[6..10]);
    let body = &data[10..(10 + size as usize).min(data.len())];
    let mut pos = 0usize;
    let frame_hdr = if ver >= 3 { 10 } else { 6 };
    while pos + frame_hdr <= body.len() {
        let id_bytes = &body[pos..pos + 4];
        if id_bytes[0] == 0 {
            break; // padding
        }
        let id = String::from_utf8_lossy(id_bytes).to_string();
        let (flen, skip) = if ver >= 4 {
            (syncsafe(&body[pos + 4..pos + 8]), 2)
        } else if ver == 3 {
            (u32::from_be_bytes([body[pos + 4], body[pos + 5], body[pos + 6], body[pos + 7]]), 0)
        } else {
            (u32::from_be_bytes([0, body[pos + 3], body[pos + 4], body[pos + 5]]), 0)
        };
        let flen = flen as usize;
        let fstart = pos + frame_hdr + skip;
        if flen == 0 || fstart + flen > body.len() {
            break;
        }
        let frame = &body[fstart..fstart + flen];
        let text = decode_text(frame);
        match id.as_str() {
            "TIT2" | "TT2" => tags.title = text,
            "TPE1" | "TP1" => tags.artist = text,
            "TALB" | "TAL" => tags.album = text,
            "TPE2" | "TP2" => tags.album_artist = text,
            "TYER" | "TDRC" | "TYE" => tags.year = text,
            "TCON" | "TCO" => tags.genre = strip_paren(&text),
            "TRCK" | "TRK" => tags.track = text.split('/').next().unwrap_or("").to_string(),
            "COMM" | "COM" => tags.comment = decode_comm(frame),
            "TCOM" | "TCM" => tags.composer = text,
            "TPOS" | "TPA" => tags.disc = text,
            _ => {}
        }
        pos = fstart + flen;
    }
}

fn syncsafe(b: &[u8]) -> u32 {
    ((b[0] as u32 & 0x7f) << 21)
        | ((b[1] as u32 & 0x7f) << 14)
        | ((b[2] as u32 & 0x7f) << 7)
        | (b[3] as u32 & 0x7f)
}

fn decode_text(frame: &[u8]) -> String {
    if frame.is_empty() {
        return String::new();
    }
    match frame[0] {
        0 => String::from_utf8_lossy(&frame[1..]).trim_end_matches('\0').to_string(),
        1 => {
            // UTF-16 with BOM
            let body = &frame[1..];
            let (off, enc) = if body.len() >= 2 && body[0] == 0xFF && body[1] == 0xFE {
                (2, true)
            } else if body.len() >= 2 && body[0] == 0xFE && body[1] == 0xFF {
                (2, false)
            } else {
                (0, true)
            };
            let b = &body[off..];
            let mut s = String::new();
            let mut i = 0;
            while i + 1 < b.len() {
                let u = if enc {
                    u16::from_le_bytes([b[i], b[i + 1]])
                } else {
                    u16::from_be_bytes([b[i], b[i + 1]])
                };
                if u == 0 {
                    break;
                }
                s.push(char::from_u32(u as u32).unwrap_or('?'));
                i += 2;
            }
            s
        }
        2 => String::from_utf8_lossy(&frame[1..]).trim_end_matches('\0').to_string(),
        3 => String::from_utf8_lossy(&frame[1..]).trim_end_matches('\0').to_string(),
        _ => String::new(),
    }
}

/// COMM frames: encoding, language, short desc, then the text.
fn decode_comm(frame: &[u8]) -> String {
    if frame.len() < 4 {
        return String::new();
    }
    let enc = frame[0];
    // skip language (3 bytes), then the short description (null-terminated)
    let mut i = 4;
    let sep: u8 = if enc == 1 { 2 } else { 0 };
    while i < frame.len() {
        if frame[i] == sep && (sep == 0 || (i + 1 < frame.len() && frame[i + 1] == 0)) {
            i += if sep == 0 { 1 } else { 2 };
            break;
        }
        i += 1;
    }
    // placeholder, not used
    let _ = decode_text(&[enc, 0][..]);
    // decode the actual text part
    let text_bytes = &frame[i.min(frame.len())..];
    let mut f = Vec::with_capacity(text_bytes.len() + 1);
    f.push(enc);
    f.extend_from_slice(text_bytes);
    decode_text(&f)
}

/// Genres like "(17)" or "17" -> the name.
fn strip_paren(g: &str) -> String {
    let t = g.trim();
    let inner = t.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(t);
    if let Ok(n) = inner.parse::<u8>() {
        let name = id3v1_genre(n);
        if !name.is_empty() {
            return name.to_string();
        }
    }
    t.to_string()
}

/// Estimate the duration from the first MPEG frame header (mm:ss).
fn estimate_duration(data: &[u8]) -> String {
    // find the first frame sync (skip the ID3v2 tag)
    let start = if data.starts_with(b"ID3") && data.len() > 10 {
        10 + syncsafe(&data[6..10]) as usize
    } else {
        0
    };
    let mut i = start;
    while i + 4 < data.len() {
        if data[i] == 0xFF && (data[i + 1] & 0xE0) == 0xE0 {
            break;
        }
        i += 1;
    }
    if i + 4 >= data.len() {
        return String::new();
    }
    let bitrate_kbps = match (data[i + 2] >> 4) & 0xF {
        1 => 32, 2 => 40, 3 => 48, 4 => 56, 5 => 64, 6 => 80, 7 => 96, 8 => 112, 9 => 128,
        10 => 160, 11 => 192, 12 => 224, 13 => 256, 14 => 320, _ => 0,
    };
    let sample_rate = match (data[i + 2] >> 2) & 0x3 {
        0 => 44100, // MPEG1
        1 => 48000,
        2 => 32000,
        _ => 0,
    };
    if bitrate_kbps == 0 || sample_rate == 0 {
        return String::new();
    }
    let len = data.len() as u64 - start as u64;
    let seconds = (len * 8) / (bitrate_kbps as u64 * 1000);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Options, like the C++ checkboxes.
#[derive(Debug, Clone, Copy)]
pub struct AudioOptions {
    pub recursive: bool,
    pub add_file_path: bool,
#[allow(dead_code)]
    pub add_bitrate: bool,
    pub add_composer: bool,
}

impl Default for AudioOptions {
    fn default() -> Self {
        AudioOptions {
            recursive: false,
            add_file_path: false,
            add_bitrate: false,
            add_composer: false,
        }
    }
}

/// Import a directory of MP3 files into an album collection, grouping
/// tracks by album (like the C++ albumKey logic).
pub fn import_audio_files(
    dir: &Path,
    opts: &AudioOptions,
) -> Result<Collection, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a directory", dir.display()));
    }
    let mut files = Vec::new();
    collect_mp3(dir, opts.recursive, &mut files);
    if files.is_empty() {
        return Err(format!("no audio files found in {}", dir.display()));
    }
    let mut coll = Collection::new(CollectionType::Album);
    add_default_fields(&mut coll);
    let mut album_order: Vec<String> = Vec::new();
    for f in &files {
        let tags = read_tags(f);
        let album = if tags.album.is_empty() {
            "(no album)".to_string()
        } else {
            tags.album.clone()
        };
        let artist = if !tags.album_artist.is_empty() {
            tags.album_artist.clone()
        } else {
            tags.artist.clone()
        };
        let key = format!("{}::{}", album.to_lowercase(), artist.to_lowercase());
        // the album entry, created on demand (title/artist pair)
        let idx = match album_order.iter().position(|k| *k == key) {
            Some(i) => i,
            None => {
                let id = coll.next_entry_id();
                let mut e = Entry::new(id);
                e.set_field("title", &album, false);
                if !artist.is_empty() {
                    e.set_field("artist", &artist, false);
                }
                if !tags.year.is_empty() {
                    e.set_field("year", &tags.year, false);
                }
                if !tags.genre.is_empty() {
                    e.set_field("genre", &tags.genre, false);
                }
                if opts.add_composer && !tags.composer.is_empty() {
                    e.set_field("composer", &tags.composer, false);
                }
                if opts.add_file_path {
                    e.set_field("filename", &f.display().to_string(), false);
                }
                coll.add_entry(e);
                album_order.push(key);
                album_order.len() - 1
            }
        };
        // append the track to the album's track list
        let album_id = coll.entries[idx].borrow().id;
        let track_title = if tags.title.is_empty() {
            f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        } else {
            tags.title
        };
        // W57-3: the list goes into the album's TABLE field (this
        // program's template names it `tracks`, Tellico's `track`);
        // the old code wrote a non-existent field `track`, so the list
        // never reached the file
        let field = ["tracks", "track"]
            .into_iter()
            .find(|n| coll.field_by_name(n).is_some())
            .unwrap_or("track");
        let is_table = coll
            .field_by_name(field)
            .map(|f| {
                matches!(
                    f.borrow().field_type,
                    crate::data::field::FieldType::Table
                        | crate::data::field::FieldType::Table2
                )
            })
            .unwrap_or(false);
        let existing = coll.entries[idx].borrow().field(field);
        let track_entry = if is_table {
            // columns «Title;Artist;Length» of the template
            let mut row = track_title.clone();
            for part in [&tags.artist, &tags.duration] {
                row.push_str("::");
                row.push_str(part);
            }
            if existing.is_empty() {
                row
            } else {
                format!("{}\u{2028}{}", existing, row)
            }
        } else if tags.track.is_empty() {
            let t = track_title.clone();
            if existing.is_empty() { t } else { format!("{}; {}", existing, t) }
        } else {
            let t = format!("{} - {}", tags.track, track_title);
            if existing.is_empty() { t } else { format!("{}; {}", existing, t) }
        };
        let _ = album_id;
        coll.entries[idx].borrow_mut().set_field(field, &track_entry, false);
    }
    Ok(coll)
}

fn collect_mp3(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if recursive {
                collect_mp3(&p, recursive, out);
            }
        } else if p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase() == "mp3")
            .unwrap_or(false)
        {
            out.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id3v2_file(title: &str, artist: &str, album: &str, tpe2: &str) -> Vec<u8> {
        let frame = |id: &str, text: &str| -> Vec<u8> {
            let mut f = Vec::new();
            f.extend_from_slice(id.as_bytes());
            f.extend_from_slice(&((text.len() + 1) as u32).to_be_bytes());
            f.extend_from_slice(&[0, 0]); // flags
            f.push(0); // encoding = latin1
            f.extend_from_slice(text.as_bytes());
            f
        };
        let mut body = Vec::new();
        body.extend_from_slice(&frame("TIT2", title));
        body.extend_from_slice(&frame("TPE1", artist));
        body.extend_from_slice(&frame("TALB", album));
        body.extend_from_slice(&frame("TPE2", tpe2));
        let mut data = Vec::new();
        data.extend_from_slice(b"ID3");
        // ID3v2.3: frame sizes are plain big-endian (not syncsafe)
        data.extend_from_slice(&[3, 0, 0]);
        let sz = body.len();
        data.extend_from_slice(&[
            ((sz >> 21) & 0x7f) as u8,
            ((sz >> 14) & 0x7f) as u8,
            ((sz >> 7) & 0x7f) as u8,
            (sz & 0x7f) as u8,
        ]);
        data.extend_from_slice(&body);
        data
    }

    #[test]
    fn read_id3v2_tags() {
        let data = id3v2_file("Track One", "Some Artist", "Some Album", "Album Artist");
        let tmp = std::env::temp_dir().join("tellico-audio-test.mp3");
        std::fs::write(&tmp, &data).unwrap();
        let tags = read_tags(&tmp);
        assert_eq!(tags.title, "Track One");
        assert_eq!(tags.artist, "Some Artist");
        assert_eq!(tags.album, "Some Album");
        assert_eq!(tags.album_artist, "Album Artist");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn id3v1_fallback() {
        let mut data = vec![0u8; 400];
        let tail = &mut data[272..];
        tail[0..3].copy_from_slice(b"TAG");
        let mut put = |off: usize, text: &str| {
            let b = text.as_bytes();
            tail[off..off + b.len()].copy_from_slice(b);
        };
        put(3, "Old Title");
        put(33, "Old Artist");
        let tmp = std::env::temp_dir().join("tellico-audio-v1.mp3");
        std::fs::write(&tmp, &data).unwrap();
        let tags = read_tags(&tmp);
        assert_eq!(tags.title, "Old Title");
        assert_eq!(tags.artist, "Old Artist");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn genre_paren() {
        assert_eq!(strip_paren("(17)"), "Rock");
        assert_eq!(strip_paren("Rock"), "Rock");
        assert_eq!(strip_paren("32"), "Classical");
    }

    #[test]
    fn import_directory() {
        let tmp = std::env::temp_dir().join("tellico-audio-dir");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("t1.mp3"), id3v2_file("T1", "A1", "Album X", "AA")).unwrap();
        std::fs::write(tmp.join("t2.mp3"), id3v2_file("T2", "A2", "Album X", "AA")).unwrap();
        let coll = import_audio_files(&tmp, &AudioOptions::default()).unwrap();
        // both tracks in one album
        assert_eq!(coll.entry_count(), 1);
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "Album X");
        assert_eq!(e.field("artist"), "AA");
        // W57-3: the list lives in the album's table field `tracks`
        // (the former field `track` did not exist in the template)
        assert!(coll.field_by_name("track").is_none());
        let tracks = e.field("tracks");
        assert!(tracks.contains("T1") && tracks.contains("T2"), "{tracks:?}");
        assert!(tracks.contains('\u{2028}'), "one row per track: {tracks:?}");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
