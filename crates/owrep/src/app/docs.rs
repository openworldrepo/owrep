//! The documents that the reader writes, each in a file of its own.

use std::fs;
use std::io;
use std::path::PathBuf;

use owrep_core::{count_words, Block, Document, Paper, Pointer, Style};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::notes::{now, replace};

/// Part of a text of the library that a document was copied from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    /// Work and edition, as the page names an open text: `owr-000001/0`.
    pub text: String,
    /// The permanent ID of the edition, as editions change their place in the catalog.
    #[serde(default)]
    pub edition: Option<String>,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Doc {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub changed: u64,
    #[serde(default)]
    pub style: Option<Style>,
    #[serde(default = "yes")]
    pub bibliography: bool,
    #[serde(default)]
    pub origin: Option<Origin>,
    pub tree: Value,
}

fn yes() -> bool {
    true
}

#[derive(Serialize)]
pub struct Row {
    id: String,
    title: String,
    changed: u64,
    words: usize,
    /// How it begins.
    start: String,
    copy: bool,
}

#[derive(Deserialize)]
pub struct WriteArgs {
    pub id: String,
    pub paper: Paper,
    pub style: Style,
    pub ui: String,
    /// The word for a bibliography.
    pub list: String,
}

#[derive(Deserialize)]
pub struct CitesArgs {
    pub cites: Vec<Pointer>,
    pub style: Style,
    pub ui: String,
}

pub struct Docs(pub PathBuf);

impl Docs {
    /// Only names that this program gave lead to a file.
    fn file(&self, id: &str) -> io::Result<PathBuf> {
        let sound = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
        sound.then(|| self.0.join(format!("{id}.json"))).ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }

    pub fn read(&self, id: &str) -> io::Result<Doc> {
        Ok(serde_json::from_slice(&fs::read(self.file(id)?)?)?)
    }

    /// All documents, the last changed first. A file that cannot be read is left alone.
    pub fn all(&self) -> Vec<Doc> {
        let files = fs::read_dir(&self.0).into_iter().flatten().flatten();
        let mut docs: Vec<Doc> = files
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|f| serde_json::from_slice(&fs::read(f.path()).ok()?).ok())
            .collect();
        docs.sort_by_key(|d| std::cmp::Reverse(d.changed));
        docs
    }

    pub fn save(&self, mut doc: Doc) -> io::Result<Doc> {
        if doc.id.is_empty() {
            let mut id = [0; 8];
            getrandom::fill(&mut id).map_err(|e| io::Error::other(e.to_string()))?;
            doc.id = id.iter().map(|b| format!("{b:02x}")).collect();
            doc.created = now();
        }
        doc.changed = now();
        self.keep(&doc)?;
        Ok(doc)
    }

    fn keep(&self, doc: &Doc) -> io::Result<()> {
        let file = self.file(&doc.id)?;
        fs::create_dir_all(&self.0)?;
        replace(&file, &serde_json::to_vec(doc)?)
    }

    /// Takes in documents of a backup. Of two with one ID the newer stays.
    pub fn load(&self, docs: Vec<Doc>) -> io::Result<usize> {
        let mut loaded = 0;
        for doc in docs {
            if self.file(&doc.id).is_ok() && !self.read(&doc.id).is_ok_and(|own| own.changed >= doc.changed) {
                self.keep(&doc)?;
                loaded += 1;
            }
        }
        Ok(loaded)
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.file(id)?)
    }
}

impl Doc {
    pub fn row(&self) -> Row {
        let lines = Document::lines(&self.tree);
        Row {
            id: self.id.clone(),
            title: self.title.clone(),
            changed: self.changed,
            words: lines.iter().map(|l| count_words(l)).sum(),
            start: lines
                .iter()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.chars().take(160).collect())
                .unwrap_or_default(),
            copy: self.origin.is_some(),
        }
    }

    /// The paragraphs in the form of a text of the library.
    pub fn blocks(&self) -> Vec<Block> {
        let lines = Document::lines(&self.tree).into_iter().filter(|l| !l.trim().is_empty());
        lines.map(Block::paragraph).collect()
    }
}

/// A name for the file, without what some systems do not allow in one.
pub fn file_name(title: &str) -> String {
    let name: String =
        title.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() { "owrep" } else { name }.to_owned()
}
