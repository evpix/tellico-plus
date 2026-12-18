// SPDX-License-Identifier: GPL-2.0-or-later
//! Default collection templates — port of src/collections/*.cpp
//! (bookcollection, videocollection, musiccollection, …).
//! Each function adds the standard fields of that collection type.

use crate::data::collection::{Collection, CollectionType};
use crate::data::field::{
    Field, FieldType, ALLOW_COMPLETION, ALLOW_GROUPED, ALLOW_MULTIPLE, NO_EDIT,
};

fn f(name: &str, title: &str) -> Field {
    Field::new(name, title)
}

fn ft(name: &str, title: &str, t: FieldType) -> Field {
    Field::new_typed(name, title, t)
}

/// Title field, present in every collection.
fn title_field() -> Field {
    let mut t = f("title", "Title");
    t.category = "General".into();
    t.flags = ALLOW_COMPLETION | ALLOW_GROUPED;
    t
}

/// Generate an internal field NAME from the one «Название» title the
/// user typed in the «Добавить поле» window: Cyrillic is
/// transliterated to latin, everything is lowercased, spaces and
/// punctuation become `_`, neighbouring `_` collapse. The collection
/// makes the result unique (a trailing counter is appended while the
/// name is already taken) and an empty title falls back to "field".
pub fn slug_from_title(title: &str, c: &crate::data::collection::Collection) -> String {
    const MAP: &[(char, &str)] = &[
        ('а', "a"), ('б', "b"), ('в', "v"), ('г', "g"), ('д', "d"), ('е', "e"),
        ('ё', "yo"), ('ж', "zh"), ('з', "z"), ('и', "i"), ('й', "y"), ('к', "k"),
        ('л', "l"), ('м', "m"), ('н', "n"), ('о', "o"), ('п', "p"), ('р', "r"),
        ('с', "s"), ('т', "t"), ('у', "u"), ('ф', "f"), ('х', "kh"), ('ц', "ts"),
        ('ч', "ch"), ('ш', "sh"), ('щ', "sch"), ('ъ', ""), ('ы', "y"), ('ь', ""),
        ('э', "e"), ('ю', "yu"), ('я', "ya"),
    ];
    let mut slug = String::new();
    let mut prev_underscore = false;
    for ch in title.chars() {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        let mapped = if let Some((_, repl)) = MAP.iter().find(|(c, _)| *c == lower) {
            (*repl).to_string()
        } else if lower.is_ascii_alphanumeric() {
            lower.to_string()
        } else {
            "_".to_string()
        };
        for mch in mapped.chars() {
            if mch == '_' {
                if !prev_underscore && !slug.is_empty() {
                    slug.push('_');
                    prev_underscore = true;
                }
            } else {
                slug.push(mch);
                prev_underscore = false;
            }
        }
    }
    // trim a trailing underscore
    while slug.ends_with('_') {
        slug.pop();
    }
    if slug.is_empty() {
        slug = "field".into();
    }
    // unique within the collection
    if c.field_by_name(&slug).is_none() {
        return slug;
    }
    let mut n = 2;
    loop {
        let candidate = format!("{}{}", slug, n);
        if c.field_by_name(&candidate).is_none() {
            return candidate;
        }
        n += 1;
    }
}

/// The personal-group fields (cdate/mdate/owner) every collection has
/// (like Collection::addDefaultFields).
fn default_fields(c: &mut Collection) {
    // title is added by each template
    let mut cdate = ft("cdate", "Date Created", FieldType::Date);
    cdate.category = "Personal".into();
    cdate.flags = NO_EDIT;
    cdate.format = crate::data::field::FieldFormatType::Date;
    let mut mdate = ft("mdate", "Date Modified", FieldType::Date);
    mdate.category = "Personal".into();
    mdate.flags = NO_EDIT;
    mdate.format = crate::data::field::FieldFormatType::Date;
    let mut loaned = ft("loaned", "Loaned", FieldType::Bool);
    loaned.category = "Personal".into();
    c.add_field(cdate);
    c.add_field(mdate);
    c.add_field(loaned);
}

fn choice(name: &str, title: &str, allowed: &[&str]) -> Field {
    let mut field = ft(name, title, FieldType::Choice);
    field.category = "General".into();
    field.allowed = allowed.iter().map(|s| s.to_string()).collect();
    field.flags = ALLOW_GROUPED;
    field.format = crate::data::field::FieldFormatType::None;
    field
}

fn simple(name: &str, title: &str, category: &str) -> Field {
    let mut field = f(name, title);
    field.category = category.to_string();
    field
}

fn line(
    name: &str,
    title: &str,
    category: &str,
    flags: u64,
    fmt: crate::data::field::FieldFormatType,
) -> Field {
    let mut field = f(name, title);
    field.category = category.to_string();
    field.flags = flags;
    field.format = fmt;
    field
}

/// Populate a collection with the standard fields of its type —
/// port of CollectionInitializer::addDefaultFields.
pub fn add_default_fields(c: &mut Collection) {
    match c.coll_type {
        CollectionType::Base | CollectionType::Custom(_) => base_fields(c),
        CollectionType::Book => book_fields(c),
        CollectionType::Video => video_fields(c),
        CollectionType::Album => album_fields(c),
        CollectionType::Bibtex => bibtex_fields(c),
        CollectionType::ComicBook => comic_fields(c),
        CollectionType::Wine => wine_fields(c),
        CollectionType::Coin => coin_fields(c),
        CollectionType::Stamp => stamp_fields(c),
        CollectionType::Card => card_fields(c),
        CollectionType::Game => game_fields(c),
        CollectionType::File => file_fields(c),
        CollectionType::BoardGame => boardgame_fields(c),
    }
}

fn base_fields(c: &mut Collection) {
    c.add_field(title_field());
    let mut cover = ft("cover", "Cover", FieldType::Image);
    cover.category = "General".into();
    c.add_field(cover);
    let mut notes = ft("notes", "Notes", FieldType::Para);
    notes.category = "Personal".into();
    c.add_field(notes);
    default_fields(c);
}

fn book_fields(c: &mut Collection) {
    use crate::data::field::FieldFormatType as F;
    c.add_field(title_field());
    c.add_field(ft("subtitle", "Subtitle", FieldType::Line));
    c.add_field(line(
        "author",
        "Author",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(line(
        "editor",
        "Editor",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(choice(
        "binding",
        "Binding",
        &[
            "Hardback",
            "Paperback",
            "Trade Paperback",
            "E-Book",
            "Magazine",
            "Journal",
        ],
    ));
    c.add_field(line("pur_date", "Purchase Date", "General", 0, F::Date));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(line(
        "publisher",
        "Publisher",
        "Publishing",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Plain,
    ));
    c.add_field(line(
        "edition",
        "Edition",
        "Publishing",
        ALLOW_COMPLETION,
        F::Plain,
    ));
    c.add_field(grouped_num("cr_year", "Copyright Year", "Publishing", true));
    c.add_field(grouped_num("pub_year", "Publication Year", "Publishing", false));
    c.add_field(line("lccn", "LCCN#", "Publishing", 0, F::Plain));
    let mut pages = ft("pages", "Pages", FieldType::Number);
    pages.category = "Publishing".into();
    c.add_field(pages);
    c.add_field(line(
        "translator",
        "Translator",
        "Publishing",
        ALLOW_COMPLETION | ALLOW_MULTIPLE,
        F::Name,
    ));
    c.add_field(line("language", "Language", "Publishing", ALLOW_GROUPED, F::Title));
    c.add_field(choice(
        "genre",
        "Genre",
        &[
            "Literary Fiction",
            "Science Fiction",
            "Fantasy",
            "Horror",
            "Mystery",
            "Thriller",
            "Romance",
            "Historical Fiction",
            "Biography",
            "Autobiography",
            "Non-fiction",
            "Poetry",
            "Drama",
            "Anthology",
            "Short Stories",
            "Essays",
            "Adventure",
            "Travel",
            "Children's",
            "Young Adult",
            "Reference",
            "Textbook",
            "Comics",
            "Graphic Novel",
            "Cookbook",
            "Self-help",
            "True Crime",
            "Humor",
        ],
    ));
    c.add_field(line(
        "keyword",
        "Keywords",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Title,
    ));
    c.add_field(line(
        "series",
        "Series",
        "General",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Title,
    ));
    let mut series_num = ft("series_num", "Series Number", FieldType::Number);
    series_num.category = "General".into();
    c.add_field(series_num);
    c.add_field(choice(
        "condition",
        "Condition",
        &[
            "New",
            "Fine",
            "Near Fine",
            "Very Good",
            "Good",
            "Fair",
            "Poor",
            "Damaged",
        ],
    ));
    c.add_field(line("signed", "Signed", "General", 0, F::Title));
    let mut isbn = ft("isbn", "ISBN#", FieldType::Line);
    isbn.category = "Publishing".into();
    c.add_field(isbn);
    let mut read = ft("read", "Read", FieldType::Bool);
    read.category = "Personal".into();
    c.add_field(read);
    let mut gifted = ft("gifted", "Gifted", FieldType::Bool);
    gifted.category = "Personal".into();
    c.add_field(gifted);
    let mut cover = ft("cover", "Cover", FieldType::Image);
    cover.category = "Front Cover".into();
    c.add_field(cover);
    let mut rating = ft("rating", "Rating", FieldType::Rating);
    rating.category = "Personal".into();
    rating.allowed = (1..=5).map(|i| i.to_string()).collect();
    c.add_field(rating);
    let mut comments = ft("comments", "Comments", FieldType::Para);
    comments.category = "Personal".into();
    c.add_field(comments);
    default_fields(c);
}

fn grouped_num(name: &str, title: &str, category: &str, multiple: bool) -> Field {
    let mut nf = ft(name, title, FieldType::Number);
    nf.category = category.into();
    nf.flags = ALLOW_GROUPED | if multiple { ALLOW_MULTIPLE } else { 0 };
    nf.format = crate::data::field::FieldFormatType::None;
    nf
}

fn video_fields(c: &mut Collection) {
    use crate::data::field::FieldFormatType as F;
    c.add_field(title_field());
    c.add_field(choice(
        "medium",
        "Medium",
        &[
            "DVD",
            "Blu-ray",
            "VHS",
            "HD-DVD",
            "Digital",
            "Cassette",
            "Vinyl",
        ],
    ));
    c.add_field(line(
        "director",
        "Director",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(line(
        "producer",
        "Producer",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE,
        F::Name,
    ));
    c.add_field(line(
        "writer",
        "Writer",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE,
        F::Name,
    ));
    c.add_field(line(
        "actor",
        "Cast",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(choice(
        "genre",
        "Genre",
        &[
            "Action",
            "Adventure",
            "Animation",
            "Anime",
            "Comedy",
            "Crime",
            "Documentary",
            "Drama",
            "Family",
            "Fantasy",
            "Film Noir",
            "Horror",
            "Musical",
            "Mystery",
            "Romance",
            "Sci-Fi",
            "Thriller",
            "War",
            "Western",
        ],
    ));
    c.add_field(line(
        "keyword",
        "Keywords",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Title,
    ));
    let mut year = ft("year", "Year", FieldType::Number);
    year.category = "General".into();
    year.flags = ALLOW_GROUPED;
    c.add_field(year);
    c.add_field(line(
        "studio",
        "Studio",
        "General",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Plain,
    ));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(ft("rating", "Rating", FieldType::Rating));
    let mut rt = ft("running-time", "Running Time", FieldType::Number);
    rt.category = "Technical".into();
    c.add_field(rt);
    let mut ws = ft("widescreen", "Widescreen", FieldType::Bool);
    ws.category = "Technical".into();
    c.add_field(ws);
    let mut color = ft("color", "Color", FieldType::Bool);
    color.category = "Technical".into();
    c.add_field(color);
    let mut region = ft("region", "Region", FieldType::Number);
    region.category = "Technical".into();
    c.add_field(region);
    c.add_field(choice(
        "certification",
        "Certification",
        &[
            "G",
            "PG",
            "PG-13",
            "R",
            "NC-17",
            "TV-Y",
            "TV-Y7",
            "TV-G",
            "TV-PG",
            "TV-14",
            "TV-MA",
            "U",
            "U/A",
            "A",
            "15",
            "18",
        ],
    ));
    c.add_field(simple("language", "Language", "General"));
    c.add_field(choice("format", "Format", &["PAL", "NTSC", "SECAM"]));
    let mut seen = ft("seen", "Seen", FieldType::Bool);
    seen.category = "Personal".into();
    c.add_field(seen);
    let mut loaned = ft("loaned", "Loaned", FieldType::Bool);
    loaned.category = "Personal".into();
    c.add_field(loaned);
    let mut cover = ft("cover", "Cover", FieldType::Image);
    cover.category = "Front Cover".into();
    c.add_field(cover);
    default_fields(c);
}

fn album_fields(c: &mut Collection) {
    use crate::data::field::FieldFormatType as F;
    c.add_field(title_field());
    c.add_field(line(
        "artist",
        "Artist",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(choice(
        "format",
        "Format",
        &[
            "CD",
            "Vinyl",
            "Cassette",
            "Digital",
            "DVD-Audio",
            "SACD",
            "Blu-ray Audio",
        ],
    ));
    c.add_field(choice(
        "genre",
        "Genre",
        &[
            "Rock",
            "Pop",
            "Jazz",
            "Blues",
            "Electronic",
            "Classical",
            "Hip-Hop",
            "Rap",
            "R&B",
            "Soul",
            "Funk",
            "Folk",
            "Country",
            "Metal",
            "Punk",
            "Alternative",
            "Indie",
            "Ambient",
            "Soundtrack",
            "World",
            "Reggae",
            "Latin",
            "Opera",
            "Gospel",
            "Comedy",
            "New Age",
            "Techno",
            "House",
            "Trance",
            "Downtempo",
            "Dubstep",
        ],
    ));
    let mut year = ft("year", "Year", FieldType::Number);
    year.category = "General".into();
    year.flags = ALLOW_GROUPED;
    c.add_field(year);
    c.add_field(line(
        "label",
        "Label",
        "General",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Plain,
    ));
    let mut tracks = ft("tracks", "Tracks", FieldType::Table2);
    tracks.category = "Tracks".into();
    tracks.set_property("columns", "Title;Artist;Length");
    c.add_field(tracks);
    c.add_field(line(
        "producer",
        "Producer",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE,
        F::Name,
    ));
    c.add_field(line(
        "composer",
        "Composer",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(ft("rating", "Rating", FieldType::Rating));
    let mut listened = ft("listened", "Listened", FieldType::Bool);
    listened.category = "Personal".into();
    c.add_field(listened);
    let mut loaned = ft("loaned", "Loaned", FieldType::Bool);
    loaned.category = "Personal".into();
    c.add_field(loaned);
    let mut cover = ft("cover", "Cover", FieldType::Image);
    cover.category = "Front Cover".into();
    c.add_field(cover);
    default_fields(c);
}

fn bibtex_fields(c: &mut Collection) {
    use crate::data::field::FieldFormatType as F;
    // port of bibtexcollection.cpp default fields, including the
    // bibtex-name property on each field (used by import/export).
    // helper: a line field with a bibtex name
    fn bf(name: &str, title: &str, category: &str, flags: u64, fmt: F, bibtex: &str) -> Field {
        let mut f = line(name, title, category, flags, fmt);
        f.set_property("bibtex", bibtex);
        f
    }
    fn bnum(name: &str, title: &str, category: &str, bibtex: &str) -> Field {
        let mut f = ft(name, title, FieldType::Number);
        f.category = category.into();
        f.flags = ALLOW_GROUPED;
        f.format = F::None;
        f.set_property("bibtex", bibtex);
        f
    }
    c.add_field(bf(
        "title",
        "Title",
        "General",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Title,
        "title",
    ));
    let mut entry_type = ft("entry-type", "Entry Type", FieldType::Choice);
    entry_type.category = "General".into();
    entry_type.allowed = [
        "article",
        "book",
        "booklet",
        "inbook",
        "incollection",
        "inproceedings",
        "manual",
        "mastersthesis",
        "misc",
        "phdthesis",
        "proceedings",
        "techreport",
        "unpublished",
        "periodical",
        "conference",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    entry_type.flags = ALLOW_GROUPED;
    entry_type.format = F::None;
    entry_type.set_property("bibtex", "entry-type");
    c.add_field(entry_type);
    c.add_field(bf(
        "author",
        "Author",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
        "author",
    ));
    c.add_field(bf(
        "bibtex-key",
        "Bibtex Key",
        "General",
        ALLOW_GROUPED,
        F::None,
        "key",
    ));
    c.add_field(bf(
        "booktitle",
        "Book Title",
        "General",
        ALLOW_GROUPED,
        F::Title,
        "booktitle",
    ));
    c.add_field(bf(
        "editor",
        "Editor",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
        "editor",
    ));
    c.add_field(bf(
        "organization",
        "Organization",
        "General",
        ALLOW_GROUPED,
        F::Plain,
        "organization",
    ));
    c.add_field(bf(
        "publisher",
        "Publisher",
        "Publishing",
        ALLOW_GROUPED,
        F::Plain,
        "publisher",
    ));
    c.add_field(bf("address", "Address", "Publishing", 0, F::None, "address"));
    c.add_field(bf(
        "edition",
        "Edition",
        "Publishing",
        ALLOW_COMPLETION,
        F::None,
        "edition",
    ));
    let mut pages = bf("pages", "Pages", "Publishing", 0, F::None, "pages");
    pages.set_property("bibtex-separator", "pages");
    c.add_field(pages);
    c.add_field(bnum("year", "Year", "Publishing", "year"));
    let mut isbn = ft("isbn", "ISBN#", FieldType::Line);
    isbn.category = "Publishing".into();
    isbn.set_property("bibtex", "isbn");
    c.add_field(isbn);
    c.add_field(bf(
        "journal",
        "Journal",
        "Publishing",
        ALLOW_GROUPED,
        F::Plain,
        "journal",
    ));
    c.add_field(bnum("number", "Number", "Publishing", "number"));
    c.add_field(bf("month", "Month", "Publishing", 0, F::None, "month"));
    c.add_field(bf(
        "howpublished",
        "How Published",
        "Publishing",
        0,
        F::None,
        "howpublished",
    ));
    let mut chapter = ft("chapter", "Chapter", FieldType::Number);
    chapter.category = "Miscellaneous".into();
    chapter.set_property("bibtex", "chapter");
    c.add_field(chapter);
    c.add_field(bf(
        "series",
        "Series",
        "Miscellaneous",
        ALLOW_GROUPED,
        F::Title,
        "series",
    ));
    c.add_field(bnum("volume", "Volume", "Miscellaneous", "volume"));
    c.add_field(bf(
        "crossref",
        "Cross-Reference",
        "Miscellaneous",
        0,
        F::None,
        "crossref",
    ));
    c.add_field(bf(
        "keyword",
        "Keywords",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::None,
        "keywords",
    ));
    let mut url = ft("url", "URL", FieldType::Url);
    url.category = "Miscellaneous".into();
    url.set_property("bibtex", "url");
    c.add_field(url);
    let mut abstract_f = ft("abstract", "Abstract", FieldType::Para);
    abstract_f.category = "Abstract".into();
    abstract_f.set_property("bibtex", "abstract");
    c.add_field(abstract_f);
    let mut note = ft("note", "Notes", FieldType::Para);
    note.category = "Notes".into();
    note.set_property("bibtex", "note");
    c.add_field(note);
    default_fields(c);
}

fn comic_fields(c: &mut Collection) {
    use crate::data::field::FieldFormatType as F;
    c.add_field(title_field());
    c.add_field(line(
        "writer",
        "Writer",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(line(
        "artist",
        "Artist",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Name,
    ));
    c.add_field(line(
        "publisher",
        "Publisher",
        "Publishing",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Plain,
    ));
    c.add_field(grouped_num("pub_year", "Publication Year", "Publishing", false));
    let mut issue = ft("issue", "Issue", FieldType::Number);
    issue.category = "General".into();
    c.add_field(issue);
    c.add_field(choice(
        "genre",
        "Genre",
        &[
            "Superhero",
            "Manga",
            "Fantasy",
            "Sci-Fi",
            "Horror",
            "Crime",
            "Humor",
            "Action",
            "Adventure",
            "Slice of Life",
            "Biography",
            "Drama",
        ],
    ));
    let mut age = ft("age", "Age", FieldType::Number);
    age.category = "General".into();
    c.add_field(age);
    c.add_field(choice(
        "format",
        "Format",
        &[
            "Comic",
            "Graphic Novel",
            "Trade Paperback",
            "Webcomic",
            "Manga Volume",
        ],
    ));
    c.add_field(line(
        "series",
        "Series",
        "General",
        ALLOW_COMPLETION | ALLOW_GROUPED,
        F::Title,
    ));
    c.add_field(line(
        "keyword",
        "Keywords",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        F::Title,
    ));
    c.add_field(simple("language", "Language", "General"));
    c.add_field(simple("country", "Country", "Publishing"));
    c.add_field(choice(
        "condition",
        "Condition",
        &[
            "Mint",
            "Near Mint",
            "Very Fine",
            "Fine",
            "Very Good",
            "Good",
            "Fair",
            "Poor",
        ],
    ));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(ft("rating", "Rating", FieldType::Rating));
    let mut graded = ft("graded", "Graded", FieldType::Bool);
    graded.category = "Personal".into();
    c.add_field(graded);
    let mut cover = ft("cover", "Cover", FieldType::Image);
    cover.category = "Front Cover".into();
    c.add_field(cover);
    default_fields(c);
}

fn wine_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(choice(
        "type",
        "Type",
        &[
            "Red",
            "White",
            "Rosé",
            "Sparkling",
            "Dessert",
            "Fortified",
            "Ice Wine",
        ],
    ));
    c.add_field(simple("varietal", "Varietal", "General"));
    c.add_field(simple("vintage", "Vintage", "General"));
    c.add_field(simple("origin", "Origin", "General"));
    c.add_field(choice("producer", "Producer", &[]));
    c.add_field(simple("appellation", "Appellation", "General"));
    c.add_field(choice("rating", "Rating", &["1", "2", "3", "4", "5"]));
    c.add_field(ft("quantity", "Quantity", FieldType::Number));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(simple("location", "Location", "Personal"));
    c.add_field(ft("bottle", "Bottle", FieldType::Image));
    c.add_field(ft("label", "Label", FieldType::Image));
    default_fields(c);
}

fn coin_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(choice(
        "type",
        "Type",
        &[
            "Cent",
            "Nickel",
            "Dime",
            "Quarter",
            "Half Dollar",
            "Dollar",
            "Commemorative",
            "Bullion",
            "Other",
        ],
    ));
    c.add_field(simple("denomination", "Denomination", "General"));
    c.add_field(simple("country", "Country", "General"));
    c.add_field(simple("year", "Year", "General"));
    c.add_field(simple("mint", "Mint", "General"));
    c.add_field(choice(
        "grade",
        "Grade",
        &[
            "MS-70",
            "MS-69",
            "MS-68",
            "MS-67",
            "MS-66",
            "MS-65",
            "MS-64",
            "MS-63",
            "MS-62",
            "MS-61",
            "MS-60",
            "AU-58",
            "AU-55",
            "AU-50",
            "XF-45",
            "XF-40",
            "VF-30",
            "VF-25",
            "VF-20",
            "F-15",
            "F-12",
            "AG-3",
            "G-4",
            "G-6",
            "VG-8",
            "FR-2",
            "PR-1",
            "Proof",
            "Circulated",
            "Uncirculated",
        ],
    ));
    c.add_field(ft("quantity", "Quantity", FieldType::Number));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(simple("location", "Location", "Personal"));
    c.add_field(ft("obverse", "Obverse", FieldType::Image));
    c.add_field(ft("reverse", "Reverse", FieldType::Image));
    default_fields(c);
}

fn stamp_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(simple("country", "Country", "General"));
    c.add_field(simple("year", "Year", "General"));
    c.add_field(simple("denomination", "Denomination", "General"));
    c.add_field(simple("color", "Color", "General"));
    c.add_field(simple("perforation", "Perforation", "General"));
    c.add_field(choice(
        "condition",
        "Condition",
        &[
            "Mint",
            "Unused",
            "Used",
            "Cancelled",
            "Hinged",
            "Never Hinged",
            "Damaged",
        ],
    ));
    c.add_field(ft("quantity", "Quantity", FieldType::Number));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(simple("location", "Location", "Personal"));
    c.add_field(ft("front", "Front", FieldType::Image));
    c.add_field(ft("back", "Back", FieldType::Image));
    default_fields(c);
}

fn card_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(choice(
        "type",
        "Type",
        &[
            "Base",
            "Rookie",
            "Autograph",
            "Relic",
            "Insert",
            "Parallel",
            "Variation",
            "Printing Plate",
            "Sketch",
            "Redemption",
        ],
    ));
    c.add_field(simple("player", "Player", "General"));
    c.add_field(simple("team", "Team", "General"));
    c.add_field(simple("year", "Year", "General"));
    c.add_field(simple("brand", "Brand", "General"));
    c.add_field(simple("number", "Card Number", "General"));
    c.add_field(choice(
        "condition",
        "Condition",
        &[
            "Mint",
            "Near Mint",
            "Excellent",
            "Very Good",
            "Good",
            "Fair",
            "Poor",
        ],
    ));
    c.add_field(ft("quantity", "Quantity", FieldType::Number));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(simple("location", "Location", "Personal"));
    c.add_field(ft("front", "Front", FieldType::Image));
    c.add_field(ft("back", "Back", FieldType::Image));
    default_fields(c);
}

fn game_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(choice(
        "platform",
        "Platform",
        &[
            "PC",
            "PlayStation 5",
            "PlayStation 4",
            "Xbox Series X",
            "Xbox One",
            "Nintendo Switch",
            "Nintendo Wii",
            "Nintendo DS",
            "iOS",
            "Android",
            "Steam Deck",
            "Other",
        ],
    ));
    c.add_field(choice(
        "genre",
        "Genre",
        &[
            "Action",
            "Adventure",
            "Role-Playing",
            "Simulation",
            "Strategy",
            "Sports",
            "Racing",
            "Puzzle",
            "Shooter",
            "Platformer",
            "Fighting",
            "Horror",
            "Sandbox",
            "Survival",
            "Battle Royale",
            "MMORPG",
        ],
    ));
    c.add_field(simple("developer", "Developer", "General"));
    c.add_field(simple("publisher", "Publisher", "General"));
    c.add_field(simple("year", "Year", "General"));
    c.add_field(ft("players", "Players", FieldType::Number));
    c.add_field(simple("description", "Description", "General"));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(choice("rating", "Rating", &["1", "2", "3", "4", "5"]));
    c.add_field(choice("completed", "Completed", &["true", "false"]));
    c.add_field(ft("cover", "Cover", FieldType::Image));
    default_fields(c);
}

fn file_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(simple("url", "URL", "General"));
    c.add_field(simple("size", "Size", "General"));
    c.add_field(simple("mimetype", "Mimetype", "General"));
    c.add_field(simple("created", "Created", "General"));
    c.add_field(simple("modified", "Modified", "General"));
    c.add_field(simple("description", "Description", "General"));
    c.add_field(ft("icon", "Icon", FieldType::Image));
    default_fields(c);
}

fn boardgame_fields(c: &mut Collection) {
    c.add_field(title_field());
    c.add_field(choice(
        "type",
        "Type",
        &[
            "Abstract",
            "Children's",
            "Customizable",
            "Family",
            "Party",
            "Strategy",
            "Thematic",
            "Wargame",
        ],
    ));
    c.add_field(line(
        "designer",
        "Designer",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        crate::data::field::FieldFormatType::Name,
    ));
    c.add_field(line(
        "artist",
        "Artist",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE,
        crate::data::field::FieldFormatType::Name,
    ));
    c.add_field(simple("publisher", "Publisher", "General"));
    c.add_field(simple("year", "Year", "General"));
    c.add_field(ft("players", "Players", FieldType::Number));
    c.add_field(ft("playtime", "Playing Time", FieldType::Number));
    c.add_field(ft("age", "Age", FieldType::Number));
    c.add_field(choice(
        "mechanism",
        "Mechanism",
        &[
            "Area Control",
            "Auction",
            "Cooperative",
            "Deck Building",
            "Dice Rolling",
            "Hand Management",
            "Modular Board",
            "Point to Point",
            "Set Collection",
            "Tile Placement",
            "Worker Placement",
        ],
    ));
    c.add_field(line(
        "keyword",
        "Keywords",
        "General",
        ALLOW_COMPLETION | ALLOW_MULTIPLE | ALLOW_GROUPED,
        crate::data::field::FieldFormatType::Title,
    ));
    c.add_field(simple("description", "Description", "General"));
    c.add_field(simple("pur_date", "Purchase Date", "General"));
    c.add_field(simple("pur_price", "Purchase Price", "General"));
    c.add_field(choice("rating", "Rating", &["1", "2", "3", "4", "5"]));
    c.add_field(ft("cover", "Cover", FieldType::Image));
    default_fields(c);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The internal field name is generated from the one «Название»
    /// input: transliterated, lowercased, `_` for spaces, unique in
    /// the collection.
    #[test]
    fn slug_from_title_generates_unique_names() {
        let mut c = crate::data::collection::Collection::new(
            crate::data::collection::CollectionType::Book,
        );
        add_default_fields(&mut c);

        // Cyrillic transliterates, spaces collapse to one _
        assert_eq!(slug_from_title("Моё поле", &c), "moyo_pole");
        // latin titles lower-case, punctuation → _
        assert_eq!(slug_from_title("My Field #2", &c), "my_field_2");
        // empty input falls back, and repeated creates stay unique
        assert_eq!(slug_from_title("", &c), "field");
        assert_eq!(slug_from_title("Год издания", &c), "god_izdaniya");
        // a slug that collides with an EXISTING field gets a counter:
        // "title" already exists in the book template
        assert_eq!(slug_from_title("Title", &c), "title2");
        // ... and stays unique when created again
        let mut c2 = crate::data::collection::Collection::new(
            crate::data::collection::CollectionType::Book,
        );
        add_default_fields(&mut c2);
        let mut f = crate::data::field::Field::new("title2", "Title 2");
        f.field_type = crate::data::field::FieldType::Line;
        c2.add_field(f);
        assert_eq!(slug_from_title("Title", &c2), "title3");
    }
}
