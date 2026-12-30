//! The owrep app. [`App`] answers the page in `ui/`; [`serve`] shows that page in a window of the
//! browser that is already on the computer. The installers in `desktop/` use the same [`App`].

mod docs;
mod net;
pub mod notes;
mod server;
pub mod shortcut;
mod text;
mod view;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use owrep_core::{
    export as write_text, Alignment, Block, Centuries, Cited, Document, Edition, ExportOptions, Filter,
    Format, Library, Manner, Sort, Spot, Style, Work,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use docs::{CitesArgs, Doc, Docs, WriteArgs};
use net::Failure;
use notes::{Note, Notes, Paper};
pub use server::{serve, Window};
use text::Text;

/// The files of the page.
pub static PAGE: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/ui");

/// The error is the name of a sentence that the page shows.
pub type Answer<T> = Result<T, &'static str>;

/// Gets the bytes downloaded so far.
pub type Progress<'a> = &'a (dyn Fn(u64) + Sync);

const FAILED: &str = "failed";

/// Stands in for a century on the shelf of works without a date. There is no century of this number.
const UNDATED: i32 = 0;

impl From<Failure> for &'static str {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Offline => "offline",
            Failure::Cancelled => "cancelled",
            Failure::Other => FAILED,
        }
    }
}

/// An open library with what the reader has on the screen.
pub struct App {
    /// Lives as long as the program. A newer catalog takes its place, and the old one stays for what
    /// is still being read.
    library: RwLock<&'static Library>,
    /// Where the reader's shelf, places and settings are kept.
    state: PathBuf,
    mobile: bool,
    /// Texts on the screen, the last used at the end.
    texts: Mutex<Vec<Arc<Text>>>,
    /// The last comparison, so that its next passages do not begin anew.
    compared: Mutex<Option<Compared>>,
    docs: Docs,
    /// The last list of works, so the next page of it does not search again.
    list: Mutex<Option<(Query, Vec<&'static Work>)>>,
    downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    notes: Mutex<Notes>,
}

/// Two texts set side by side.
#[derive(Clone)]
struct Compared {
    names: (String, String),
    a: Arc<Text>,
    b: Arc<Text>,
    alignment: Arc<Alignment>,
}

/// Texts kept in memory at a time.
const OPEN: usize = 6;

#[derive(Deserialize, Clone, PartialEq, Default)]
struct Query {
    #[serde(default)]
    text: String,
    category: Option<Vec<String>>,
    region: Option<String>,
    language: Option<String>,
    source: Option<String>,
    /// The first and the last century of a board.
    ages: Option<(i32, i32)>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    imprint: Option<String>,
    /// First and last century, negative before the Common Era.
    #[serde(default)]
    from: Option<i32>,
    #[serde(default)]
    to: Option<i32>,
    #[serde(default)]
    saved: bool,
    #[serde(default)]
    sort: Option<String>,
}

impl Query {
    fn run(&self, library: &'static Library) -> Vec<&'static Work> {
        let century = Centuries { from: self.from, to: self.to };
        let sort = self.sort.as_deref().and_then(|s| s.parse().ok()).unwrap_or_default();
        let filter = Filter {
            category: None,
            region: self.region.clone(),
            language: self.language.clone(),
            author: self.author.clone(),
            source: self.source.clone(),
            title: self.title.clone(),
            imprint: self.imprint.clone(),
            century: Some(century).filter(|c| *c != Centuries::default()),
            saved: self.saved,
            sort,
        };
        let mut works = library.search(&self.text, &filter);
        works.retain(|w| {
            self.category.as_ref().is_none_or(|c| c.contains(&w.category))
                && self.ages.is_none_or(|(from, to)| {
                    w.author_century.map_or(from == UNDATED, |c| (from..=to).contains(&c))
                })
        });
        if self.text.trim().is_empty() && sort == Sort::Relevance {
            // A shelf stands by subject after the works that everyone knows, a list by century.
            if self.ages.is_some() {
                works.sort_by_key(|w| (!view::is_known(w), view::subject(w)));
            } else {
                works.sort_by_key(|w| w.author_century.unwrap_or(i32::MAX));
            }
        }
        works
    }
}

#[derive(Deserialize)]
struct WorksArgs {
    query: Query,
    from: usize,
    count: usize,
    ui: String,
}

#[derive(Deserialize)]
struct Chosen {
    id: String,
    edition: usize,
}

#[derive(Deserialize)]
struct Options {
    format: String,
    links: bool,
    ids: bool,
    pages: bool,
    #[serde(default = "yes")]
    notes: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct ExportArgs {
    id: String,
    edition: usize,
    options: Options,
}

/// Words that were marked in the open text.
#[derive(Deserialize)]
struct Marked {
    text: String,
    at: usize,
    from: usize,
    to_at: usize,
    to: usize,
    color: u8,
}

#[derive(Deserialize)]
struct CiteArgs {
    id: String,
    edition: usize,
    style: Style,
    ui: String,
    #[serde(default)]
    spot: Spot,
    /// Today, where the reader is.
    day: String,
}

#[derive(Deserialize)]
struct NotesArgs {
    format: String,
    style: Style,
    ui: String,
    day: String,
    /// The word for a bibliography.
    list: String,
    /// Only the notes on this work.
    work: Option<String>,
}

fn read<T: DeserializeOwned>(args: Value) -> Answer<T> {
    serde_json::from_value(args).map_err(|_| FAILED)
}

fn give(value: impl Serialize) -> Answer<Value> {
    serde_json::to_value(value).map_err(|_| FAILED)
}

fn word(args: &Value, name: &str) -> Answer<String> {
    args[name].as_str().map(str::to_owned).ok_or(FAILED)
}

impl App {
    /// `home` holds the catalog and the texts, `state` is the file for the reader's own things.
    pub fn open(home: PathBuf, state: PathBuf, mobile: bool) -> owrep_core::Result<App> {
        let library = Box::leak(Box::new(Library::open(home)?));
        Ok(App {
            library: RwLock::new(library),
            notes: Mutex::new(Notes(state.with_file_name("notes.json"))),
            docs: Docs(state.with_file_name("documents")),
            state,
            mobile,
            texts: Mutex::default(),
            compared: Mutex::default(),
            list: Mutex::default(),
            downloads: Mutex::default(),
        })
    }

    /// The app of this computer. It shares its texts with the command line.
    pub fn of_this_computer() -> owrep_core::Result<App> {
        let home = owrep_core::default_home();
        let own = std::env::var_os("OWREP_HOME").is_some();
        let folder = dirs::config_dir().filter(|_| !own).map_or_else(|| home.clone(), |d| d.join("owrep"));
        App::open(home, folder.join("app.json"), false)
    }

    /// The folder where the texts are kept.
    fn home(&self) -> PathBuf {
        self.library().home().to_owned()
    }

    fn library(&self) -> &'static Library {
        *self.library.read().unwrap_or_else(|broken| broken.into_inner())
    }

    /// Answers a command of the page.
    pub fn call(&self, command: &str, args: Value, progress: Progress) -> Answer<Value> {
        match command {
            "boot" => self.boot(),
            "save_state" => self.save_state(&args["state"]),
            "works" => self.works(read(args)?),
            "centuries" => self.centuries(read(args["query"].clone())?),
            "work" => {
                let work = self.library().work(&word(&args, "id")?).map_err(|_| FAILED)?;
                give(view::details(self.library(), work, &word(&args, "ui")?))
            }
            "rows" => {
                let (ids, ui): (Vec<String>, _) = (read(args["ids"].clone())?, word(&args, "ui")?);
                let works = ids.iter().filter_map(|id| self.library().work(id).ok().filter(|w| w.id == *id));
                give(works.map(|w| view::row(w, &ui)).collect::<Vec<_>>())
            }
            "keep" => {
                let Chosen { id, edition } = read(args)?;
                let (_, chosen) = self.edition(&id, edition)?;
                self.bring(&format!("{id}/{edition}"), chosen, progress).map(|()| Value::Null)
            }
            "stop" => {
                let Chosen { id, edition } = read(args)?;
                let downloads = self.downloads.lock().map_err(|_| FAILED)?;
                if let Some(stop) = downloads.get(&format!("{id}/{edition}")) {
                    stop.store(true, Ordering::Relaxed);
                }
                Ok(Value::Null)
            }
            "open" => {
                let Chosen { id, edition } = read(args)?;
                let text = self.open_text(&id, edition, progress)?;
                Ok(json!({ "passages": text.blocks.len(), "contents": text.contents() }))
            }
            "passages" => {
                let (from, count) = (read(args["from"].clone())?, read(args["count"].clone())?);
                give(self.current(&args)?.passages(from, count))
            }
            "find" => give(self.current(&args)?.find(&word(&args, "query")?)),
            "spot" => {
                let spot: Spot = read(args["spot"].clone())?;
                give(self.current(&args)?.spot(&spot))
            }
            "shelf" => self.shelf(),
            "remove" => {
                let Chosen { id, edition } = read(args)?;
                let (_, chosen) = self.edition(&id, edition)?;
                let file = net::file(self.library().home(), chosen).ok_or(FAILED)?;
                if file.exists() {
                    fs::remove_file(file).map_err(|_| FAILED)?;
                }
                Ok(Value::Null)
            }
            "clear" => self.clear(),
            "cite" => {
                let args: CiteArgs = read(args)?;
                give(self.cite(&args)?)
            }
            "notes" => {
                let ui = word(&args, "ui")?;
                let notes = self.notes()?.read().map_err(|_| FAILED)?;
                let ids: HashSet<&str> = notes.iter().map(|n| n.work.as_str()).collect();
                let works = ids.into_iter().filter_map(|id| self.library().work(id).ok());
                let works: Vec<_> = works.map(|w| view::row(w, &ui)).collect();
                let notes: Vec<_> = notes.iter().map(|n| notes::shown(self.library(), n)).collect();
                Ok(json!({ "works": works, "notes": notes }))
            }
            "notes_here" => self.notes_here(&args),
            "note_add" => self.add_note(read(args)?),
            "note_change" => self.change_note(&word(&args, "note")?, &args),
            "note_remove" => {
                let id = word(&args, "note")?;
                let file = self.notes()?;
                let mut notes = file.read().map_err(|_| FAILED)?;
                notes.retain(|n| n.id != id);
                file.write(&notes).map(|()| Value::Null).map_err(|_| FAILED)
            }
            "notes_load" => {
                let new: Vec<Value> = read(args["notes"].clone())?;
                let new = new.into_iter().filter_map(|n| serde_json::from_value::<Note>(n).ok()).collect();
                give(self.notes()?.merge(new).map_err(|_| FAILED)?)
            }
            "docs" => give(self.docs.all().iter().map(Doc::row).collect::<Vec<_>>()),
            "doc" => give(self.docs.read(&word(&args, "id")?).map_err(|_| FAILED)?),
            "doc_save" => {
                let doc = self.docs.save(read(args["doc"].clone())?).map_err(|_| "unwritable")?;
                Ok(json!({ "id": doc.id, "created": doc.created, "changed": doc.changed }))
            }
            "doc_remove" => self.docs.remove(&word(&args, "id")?).map(|()| Value::Null).map_err(|_| FAILED),
            "docs_load" => {
                let docs: Vec<Value> = read(args["docs"].clone())?;
                let docs = docs.into_iter().filter_map(|d| serde_json::from_value::<Doc>(d).ok()).collect();
                give(self.docs.load(docs).map_err(|_| "unwritable")?)
            }
            "doc_cites" => {
                let CitesArgs { cites, style, ui } = read(args)?;
                let manner = Manner { library: self.library(), style, names: &ui, bibliography: None };
                let notes: Vec<_> = cites.iter().map(|c| manner.cite(c).map(|(note, _)| note)).collect();
                Ok(json!({ "inline": manner.is_inline(), "notes": notes, "entries": manner.entries(&cites) }))
            }
            "doc_lacking" => give(self.document(&read(args["document"].clone())?)?.1.lacking()),
            "compare" => {
                let compared = self.compared(&args)?;
                let (from, count) = (read(args["from"].clone())?, read(args["count"].clone())?);
                let Compared { a, b, alignment, .. } = &compared;
                let rows = alignment.rows(&a.blocks, &b.blocks, from, count);
                Ok(json!({ "total": a.blocks.len(), "shared": alignment.shared(), "rows": rows }))
            }
            "differ" => self.differ(&args),
            "align" => give(self.compared(&args)?.alignment.counterpart(read(args["at"].clone())?)),
            "folder" => {
                let folder = self.library().home();
                fs::create_dir_all(folder).map_err(|_| FAILED)?;
                open::that_detached(folder).map(|()| Value::Null).map_err(|_| FAILED)
            }
            "update" => self.update(),
            "shortcuts" => Ok(self.shortcuts()),
            "shortcut" => {
                let place = shortcut::Place::from_name(&word(&args, "place")?).ok_or(FAILED)?;
                if args["on"] == true {
                    shortcut::add(place, self.library().home()).map_err(|_| "unwritable")?;
                } else {
                    shortcut::remove(place).map_err(|_| "unwritable")?;
                }
                Ok(self.shortcuts())
            }
            _ => Err(FAILED),
        }
    }

    /// Whether there is a shortcut in each place; `null` where there cannot be one.
    fn shortcuts(&self) -> Value {
        let known = |place| if self.mobile { None } else { shortcut::exists(place) };
        json!({ "desktop": known(shortcut::Place::Desktop), "menu": known(shortcut::Place::Menu) })
    }

    /// Fetches the latest catalog and uses it from now on.
    fn update(&self) -> Answer<Value> {
        let mut fresh = Library::open(self.library().home()).map_err(|_| FAILED)?;
        let updated = fresh.update().map_err(|error| match error {
            owrep_core::Error::Network(_) => "offline",
            _ => FAILED,
        })?;
        let version = fresh.version().to_owned();
        if updated {
            *self.library.write().map_err(|_| FAILED)? = Box::leak(Box::new(fresh));
            *self.list.lock().map_err(|_| FAILED)? = None;
        }
        Ok(json!({ "updated": updated, "version": version }))
    }

    /// Takes every downloaded text off this device.
    fn clear(&self) -> Answer<Value> {
        let files = fs::read_dir(self.library().home().join("files")).into_iter().flatten().flatten();
        for file in files.filter(|f| f.file_type().is_ok_and(|t| t.is_file())) {
            fs::remove_file(file.path()).map_err(|_| FAILED)?;
        }
        Ok(Value::Null)
    }

    fn boot(&self) -> Answer<Value> {
        let library = self.library();
        let state = fs::read(&self.state).ok().and_then(|data| serde_json::from_slice::<Value>(&data).ok());
        let mut languages: BTreeMap<&str, usize> = BTreeMap::new();
        for language in library.works().iter().flat_map(|w| &w.languages) {
            *languages.entry(language).or_default() += 1;
        }
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "catalog": library.version(),
            "works": library.works().len(),
            "mobile": self.mobile,
            "folder": library.home(),
            "sources": view::in_use(library),
            "languages": languages,
            "state": state,
        }))
    }

    fn save_state(&self, state: &Value) -> Answer<Value> {
        notes::replace(&self.state, state.to_string().as_bytes()).map(|()| Value::Null).map_err(|_| FAILED)
    }

    fn cite(&self, args: &CiteArgs) -> Answer<Value> {
        let (work, edition) = self.edition(&args.id, args.edition)?;
        let source = self.library().source(&edition.source_id);
        let cited = Cited { work, edition, source, names: &args.ui };
        let citation = cited.cite(args.style, &args.spot, args.day.parse().map_err(|_| FAILED)?);
        Ok(json!({ "note": citation.note, "entry": citation.entry, "url": cited.url() }))
    }

    fn notes(&self) -> Answer<std::sync::MutexGuard<'_, Notes>> {
        self.notes.lock().map_err(|_| FAILED)
    }

    /// The notes on the open text, at the places where their words are now.
    fn notes_here(&self, args: &Value) -> Answer<Value> {
        let text = self.current(args)?;
        let (work, edition) = self.open_edition(&text)?;
        let key = notes::edition_key(edition);
        let mut here = self.notes()?.read().map_err(|_| FAILED)?;
        here.retain_mut(|n| n.work == work.id && n.edition == key && n.settle(&text.blocks));
        here.sort_by_key(|n| (n.at, n.from));
        give(here)
    }

    fn open_edition(&self, text: &Text) -> Answer<(&'static Work, &'static Edition)> {
        let (id, index) = text.key.rsplit_once('/').ok_or(FAILED)?;
        self.edition(id, index.parse().map_err(|_| FAILED)?)
    }

    fn add_note(&self, marked: Marked) -> Answer<Value> {
        let text = self.text(&marked.text)?;
        let (work, edition) = self.open_edition(&text)?;
        let Marked { at, from, to_at, to, color, .. } = marked;
        let quote = notes::quote(&text.blocks, (at, from), (to_at, to)).ok_or(FAILED)?;
        let mut id = [0; 8];
        getrandom::fill(&mut id).map_err(|_| FAILED)?;
        let note = Note {
            id: id.iter().map(|b| format!("{b:02x}")).collect(),
            work: work.id.clone(),
            edition: notes::edition_key(edition),
            at,
            from,
            to_at,
            to,
            color,
            quote,
            note: String::new(),
            spot: Spot::from(text.blocks.get(at).ok_or(FAILED)?),
            time: notes::now(),
        };
        self.notes()?.merge(vec![note.clone()]).map_err(|_| FAILED)?;
        give(note)
    }

    /// Changes what the page sends of a note: its color or its words.
    fn change_note(&self, id: &str, args: &Value) -> Answer<Value> {
        let file = self.notes()?;
        let mut notes = file.read().map_err(|_| FAILED)?;
        let note = notes.iter_mut().find(|n| n.id == id).ok_or(FAILED)?;
        if let Some(color) = args["color"].as_u64() {
            note.color = (color % 4) as u8;
        }
        if let Some(words) = args["words"].as_str() {
            note.note = words.trim().to_owned();
        }
        note.time = notes::now();
        let note = note.clone();
        file.write(&notes).map_err(|_| FAILED)?;
        give(note)
    }

    /// Notes with their citations, as a file.
    fn write_notes(&self, args: &NotesArgs) -> Answer<(String, Vec<u8>)> {
        let mut notes = self.notes()?.read().map_err(|_| FAILED)?;
        notes.retain(|n| args.work.as_ref().is_none_or(|id| n.work == *id));
        let paper = Paper {
            library: self.library(),
            // Records for programs cannot stand under a quotation.
            style: if args.style.is_data() { Style::Chicago } else { args.style },
            names: &args.ui,
            day: args.day.parse().map_err(|_| FAILED)?,
            list: &args.list,
        };
        let data = paper.write(&notes, &args.format).ok_or(FAILED)?;
        Ok((format!("owrep-notes.{}", args.format), data))
    }

    fn works(&self, WorksArgs { query, from, count, ui }: WorksArgs) -> Answer<Value> {
        let mut list = self.list.lock().map_err(|_| FAILED)?;
        if list.as_ref().is_none_or(|(last, _)| *last != query || (query.saved && from == 0)) {
            let found = query.run(self.library());
            *list = Some((query, found));
        }
        let found = list.as_ref().map(|(_, works)| works.as_slice()).unwrap_or_default();
        let rows: Vec<_> = found.iter().skip(from).take(count).map(|w| view::row(w, &ui)).collect();
        Ok(json!({ "total": found.len(), "rows": rows }))
    }

    /// The number of works per century, for the shelves.
    fn centuries(&self, query: Query) -> Answer<Value> {
        let mut count: BTreeMap<i32, usize> = BTreeMap::new();
        for work in query.run(self.library()) {
            *count.entry(work.author_century.unwrap_or(UNDATED)).or_default() += 1;
        }
        give(count)
    }

    fn edition(&self, work: &str, index: usize) -> Answer<(&'static Work, &'static Edition)> {
        let work = self.library().work(work).map_err(|_| FAILED)?;
        Ok((work, work.sources.get(index).ok_or(FAILED)?))
    }

    fn bring(&self, key: &str, edition: &Edition, progress: Progress) -> Answer<()> {
        let stop = Arc::new(AtomicBool::new(false));
        self.downloads.lock().map_err(|_| FAILED)?.insert(key.to_owned(), stop.clone());
        let result = net::download(self.library().home(), edition, &stop, progress);
        self.downloads.lock().map_err(|_| FAILED)?.remove(key);
        result.map_err(Into::into)
    }

    /// Downloads a text if needed and opens it for reading.
    fn open_text(&self, id: &str, edition: usize, progress: Progress) -> Answer<Arc<Text>> {
        let key = format!("{id}/{edition}");
        {
            let mut texts = self.texts.lock().map_err(|_| FAILED)?;
            if let Some(place) = texts.iter().position(|t| t.key == key) {
                let text = texts.remove(place);
                texts.push(text.clone());
                return Ok(text);
            }
        }
        let (_, chosen) = self.edition(id, edition)?;
        self.bring(&key, chosen, progress)?;
        let blocks = self.library().read(chosen).map_err(|_| "unreadable")?;
        let text = Arc::new(Text::new(key, blocks));
        let mut texts = self.texts.lock().map_err(|_| FAILED)?;
        texts.push(text.clone());
        let old = texts.len().saturating_sub(OPEN);
        texts.drain(..old);
        Ok(text)
    }

    /// An open text by the name the page has for it, `owr-000001/0`. One that had to make room is
    /// opened again.
    fn text(&self, name: &str) -> Answer<Arc<Text>> {
        let (id, index) = name.rsplit_once('/').ok_or(FAILED)?;
        self.open_text(id, index.parse().map_err(|_| FAILED)?, &|_| ())
    }

    fn current(&self, args: &Value) -> Answer<Arc<Text>> {
        self.text(&word(args, "text")?)
    }

    /// The two sides of a comparison: texts of the library, or a document of the reader and the
    /// passages it was copied from.
    fn compared(&self, args: &Value) -> Answer<Compared> {
        let names = (word(args, "a")?, word(args, "b")?);
        // A document may have changed since.
        let kept = !names.1.starts_with("doc:");
        if let Some(last) =
            self.compared.lock().map_err(|_| FAILED)?.as_ref().filter(|c| kept && c.names == names)
        {
            return Ok(last.clone());
        }
        let side = |name: &str, blocks: Vec<Block>| Arc::new(Text::new(name.to_owned(), blocks));
        let (a, b) = if let Some(id) = names.1.strip_prefix("doc:") {
            let doc = self.docs.read(id).map_err(|_| FAILED)?;
            let origin = doc.origin.as_ref().ok_or(FAILED)?;
            let text = self.text(&self.origin(origin)?)?;
            let to = origin.to.min(text.blocks.len());
            let part = text.blocks.get(origin.from..to).ok_or(FAILED)?.to_vec();
            (side(&names.0, part), side(&names.1, doc.blocks()))
        } else {
            (self.text(&names.0)?, self.text(&names.1)?)
        };
        let alignment = Arc::new(Alignment::new(&a.blocks, &b.blocks));
        let compared = Compared { names, a, b, alignment };
        if kept {
            *self.compared.lock().map_err(|_| FAILED)? = Some(compared.clone());
        }
        Ok(compared)
    }

    /// The name of the text that a document was copied from, where the catalog has it now.
    fn origin(&self, origin: &docs::Origin) -> Answer<String> {
        let (id, _) = origin.text.rsplit_once('/').ok_or(FAILED)?;
        let work = self.library().work(id).map_err(|_| FAILED)?;
        let place =
            origin.edition.as_ref().and_then(|e| work.sources.iter().position(|s| s.id.as_ref() == Some(e)));
        Ok(place.map_or_else(|| origin.text.clone(), |n| format!("{}/{n}", work.id)))
    }

    /// The next passage that differs, forward or back; `null` if there is none.
    fn differ(&self, args: &Value) -> Answer<Value> {
        const STEP: usize = 40;
        let Compared { a, b, alignment, .. } = self.compared(args)?;
        let (mut from, back) = (read::<usize>(args["from"].clone())?, args["by"].as_i64() == Some(-1));
        loop {
            if back {
                let start = from.saturating_sub(STEP);
                let rows = alignment.rows(&a.blocks, &b.blocks, start, from - start);
                if let Some(row) = rows.iter().rev().find(|r| r.differs()) {
                    return give(row.at);
                }
                if start == 0 {
                    return Ok(Value::Null);
                }
                from = start;
            } else {
                if from >= a.blocks.len() {
                    return Ok(Value::Null);
                }
                let rows = alignment.rows(&a.blocks, &b.blocks, from, STEP);
                if let Some(row) = rows.iter().find(|r| r.differs()) {
                    return give(row.at);
                }
                from += STEP;
            }
        }
    }

    /// A document of the reader, ready to be written, with its title.
    fn document(&self, args: &WriteArgs) -> Answer<(Doc, Document)> {
        let doc = self.docs.read(&args.id).map_err(|_| FAILED)?;
        let list = doc.bibliography.then_some(args.list.as_str());
        let style = doc.style.unwrap_or(args.style);
        let manner = Manner { library: self.library(), style, names: &args.ui, bibliography: list };
        let document = Document::read(&doc.title, &doc.tree, manner);
        Ok((doc, document))
    }

    /// Writes a document as a file.
    fn write_doc(&self, args: &WriteArgs) -> Answer<(String, Vec<u8>)> {
        let (doc, document) = self.document(args)?;
        let data = document.write(args.paper).map_err(|_| FAILED)?;
        Ok((format!("{}.{}", docs::file_name(&doc.title), args.paper.extension()), data))
    }

    /// The editions on this device and the room they take.
    fn shelf(&self) -> Answer<Value> {
        let folder = fs::read_dir(self.library().home().join("files")).into_iter().flatten().flatten();
        let files: HashSet<String> = folder.filter_map(|f| f.file_name().into_string().ok()).collect();
        let mut bytes = 0;
        let mut editions = Vec::new();
        for work in self.library().works() {
            for (index, edition) in work.sources.iter().enumerate() {
                if edition.checksum_sha256.as_ref().is_some_and(|sum| files.contains(sum)) {
                    bytes += edition.size_bytes.unwrap_or_default();
                    editions.push(json!({ "id": work.id, "edition": index }));
                }
            }
        }
        Ok(json!({ "bytes": bytes, "editions": editions }))
    }

    /// Converts an edition and returns a name for the file and its content.
    pub fn export(&self, args: Value, progress: Progress) -> Answer<(String, Vec<u8>)> {
        // The reader's own things, to keep or to take to another device.
        if args["backup"] == true {
            let state = fs::read(&self.state).map_err(|_| FAILED)?;
            let mut state: Value = serde_json::from_slice(&state).map_err(|_| FAILED)?;
            state["notes"] = give(self.notes()?.read().map_err(|_| FAILED)?)?;
            state["documents"] = give(self.docs.all())?;
            return Ok(("owrep-backup.json".into(), state.to_string().into_bytes()));
        }
        if args["document"].is_object() {
            return self.write_doc(&read(args["document"].clone())?);
        }
        if args["notes"].is_object() {
            return self.write_notes(&read(args["notes"].clone())?);
        }
        if args["cite"].is_object() {
            let args: CiteArgs = read(args["cite"].clone())?;
            let entry = self.cite(&args)?["entry"]["before"].as_str().ok_or(FAILED)?.to_owned();
            let name = args.id.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
            return Ok((format!("{name}.{}", args.style.extension()), entry.into_bytes()));
        }
        let ExportArgs { id, edition, options } = read(args)?;
        let format: Format = options.format.parse().map_err(|_| FAILED)?;
        let text = self.open_text(&id, edition, progress)?;
        let (work, chosen) = self.edition(&id, edition)?;
        let mut data = Vec::new();
        if format == Format::Csv {
            // Lets spreadsheet programs recognise UTF-8.
            data.extend("\u{feff}".as_bytes());
        }
        let source = self.library().source(&chosen.source_id);
        let options = ExportOptions {
            links: options.links,
            ids: options.ids,
            pages: options.pages,
            notes: options.notes,
        };
        write_text(&mut data, format, work, chosen, source, &text.blocks, options).map_err(|_| FAILED)?;
        let language =
            if chosen.language == work.original_language { "" } else { &format!(".{}", chosen.language) };
        Ok((format!("{}{language}.{}", work.slug, format.extension()), data))
    }
}
