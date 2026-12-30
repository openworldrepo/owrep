//! What the page gets to see of works and editions.

use owrep_core::{Edition, Library, Work};
use serde::Serialize;
use serde_json::Value;

use super::net;

/// Archives named in the catalog without any text yet.
pub fn in_use(library: &Library) -> Vec<Value> {
    let count =
        |id: &str| library.works().iter().flat_map(|w| &w.sources).filter(|e| e.source_id == id).count();
    library
        .sources()
        .iter()
        .map(|s| (s, count(&s.id)))
        .filter(|(_, n)| *n > 0)
        .map(|(s, n)| serde_json::json!({"id": s.id, "name": s.name, "url": s.url, "license": s.license, "editions": n}))
        .collect()
}

/// The order of subjects on a shelf.
const SUBJECTS: [&str; 20] = [
    "scripture",
    "religion",
    "philosophy",
    "law",
    "politics",
    "history",
    "biography",
    "geography",
    "military",
    "poetry",
    "drama",
    "narrative",
    "oratory",
    "letters",
    "language",
    "mathematics",
    "astronomy",
    "medicine",
    "science",
    "music",
];

pub fn subject(work: &Work) -> usize {
    SUBJECTS.iter().position(|s| *s == work.category).unwrap_or(SUBJECTS.len())
}

/// Works with a name in Turkish are the ones that readers everywhere know.
pub fn is_known(work: &Work) -> bool {
    work.title.contains_key("tr")
}

#[derive(Serialize)]
pub struct Row {
    id: String,
    title: String,
    author: String,
    /// Title in the language of the work, if `title` is another one.
    original: Option<String>,
    original_language: String,
    century: Option<i32>,
    dates: Option<String>,
    region: String,
    category: String,
    languages: Vec<String>,
    editions: usize,
    size: u64,
}

pub fn row(work: &Work, language: &str) -> Row {
    let (title, original) = titles(work, language);
    Row {
        id: work.id.clone(),
        title,
        author: author(work, language),
        original,
        original_language: work.original_language.clone(),
        century: work.author_century,
        dates: work.author_dates.clone(),
        region: work.region.clone(),
        category: work.category.clone(),
        languages: work.languages.clone(),
        editions: work.sources.len(),
        size: work.sources.first().and_then(|e| e.size_bytes).unwrap_or_default(),
    }
}

pub fn title(work: &Work, language: &str) -> String {
    titles(work, language).0
}

fn titles(work: &Work, language: &str) -> (String, Option<String>) {
    let original = work.original_title().map(str::to_owned);
    // Readers of Chinese know the classics by their own name.
    let own = original.as_ref().filter(|_| language == "zh" && work.original_language == "lzh");
    let title = work.title.get(language).or(own).cloned().unwrap_or_else(|| work.title().to_owned());
    let original = original.filter(|o| *o != title);
    (title, original)
}

pub fn author(work: &Work, language: &str) -> String {
    if !work.has_author() {
        return String::new();
    }
    let own = Some("lzh").filter(|l| language == "zh" && work.original_language == *l);
    let known = work.author.get(language).or(own.and_then(|l| work.author.get(l)));
    known.cloned().unwrap_or_else(|| work.author().to_owned())
}

#[derive(Serialize)]
pub struct EditionView {
    /// The permanent ID, or none for an edition held elsewhere.
    id: Option<String>,
    index: usize,
    language: String,
    source: String,
    source_name: String,
    upstream: Option<String>,
    url: Option<String>,
    note: Option<String>,
    license: String,
    size: u64,
    primary: bool,
    saved: bool,
    readable: bool,
}

#[derive(Serialize)]
pub struct Related {
    kind: String,
    /// Whether the other work is the commentary, abridgement and so on, not this one.
    incoming: bool,
    work: Row,
}

#[derive(Serialize)]
pub struct Details {
    #[serde(flatten)]
    row: Row,
    editions_list: Vec<EditionView>,
    related: Vec<Related>,
}

pub fn details(library: &Library, work: &Work, language: &str) -> Details {
    let editions = work.sources.iter().enumerate();
    let outgoing = work.relations.iter().filter_map(|r| {
        let other = library.work(&r.target).ok()?;
        Some(Related { kind: r.kind.clone(), incoming: false, work: row(other, language) })
    });
    let incoming = library.related_to(work).into_iter().map(|(kind, other)| Related {
        kind: kind.to_owned(),
        incoming: true,
        work: row(other, language),
    });
    Details {
        row: row(work, language),
        editions_list: editions.map(|(i, e)| edition(library, i, e)).collect(),
        related: outgoing.chain(incoming).collect(),
    }
}

fn edition(library: &Library, index: usize, edition: &Edition) -> EditionView {
    let text = |key: &str| edition.extra.get(key).and_then(Value::as_str).map(str::to_owned);
    EditionView {
        id: edition.id.clone(),
        index,
        language: edition.language.clone(),
        source: edition.source_id.clone(),
        source_name: library.source(&edition.source_id).map_or(edition.source_id.clone(), |s| s.name.clone()),
        upstream: edition.upstream_id.clone(),
        url: edition.upstream_url.clone(),
        note: text("edition_note"),
        license: edition.license.clone(),
        size: edition.size_bytes.unwrap_or_default(),
        primary: edition.role.as_deref() == Some("primary"),
        saved: net::file(library.home(), edition).is_some_and(|f| f.exists()),
        readable: true,
    }
}
