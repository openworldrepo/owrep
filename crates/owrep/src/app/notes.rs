//! The reader's highlights and notes: kept in a file of their own on this device, tied to the words
//! they stand on, and written out with a citation for each.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io};

use owrep_core::{Block, Cited, Day, Edition, Library, Line, Spot, Style, Work};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Yellow, green, blue and pink.
const COLORS: u8 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub work: String,
    /// Archive and upstream ID, as the numbers of editions change with the catalog.
    pub edition: String,
    /// First passage, and the place in it, counted in UTF-16 units as pages do.
    pub at: usize,
    pub from: usize,
    pub to_at: usize,
    pub to: usize,
    #[serde(default)]
    pub color: u8,
    pub quote: String,
    #[serde(default)]
    pub note: String,
    #[serde(flatten)]
    pub spot: Spot,
    /// Milliseconds since 1970 of the last change.
    #[serde(default)]
    pub time: u64,
}

pub fn edition_key(edition: &Edition) -> String {
    format!("{}/{}", edition.source_id, edition.upstream_id.as_ref().unwrap_or(&edition.language))
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The words from one place to another. `None` if there are no such places.
pub fn quote(blocks: &[Block], (at, from): (usize, usize), (to_at, to): (usize, usize)) -> Option<String> {
    let mut lines = Vec::new();
    for (index, block) in blocks.iter().enumerate().take(to_at + 1).skip(at) {
        let units: Vec<u16> = block.text.encode_utf16().collect();
        let start = if index == at { from } else { 0 };
        let end = if index == to_at { to } else { units.len() };
        lines.push(String::from_utf16_lossy(units.get(start..end)?));
    }
    let text = lines.join("\n");
    (to_at < blocks.len() && !text.trim().is_empty()).then_some(text)
}

impl Note {
    fn stands(&self, blocks: &[Block]) -> bool {
        quote(blocks, (self.at, self.from), (self.to_at, self.to)).as_ref() == Some(&self.quote)
    }

    /// Finds the words again if a newer version of the text has moved them. `false` if they are gone.
    pub fn settle(&mut self, blocks: &[Block]) -> bool {
        if self.stands(blocks) {
            return true;
        }
        let lines: Vec<&str> = self.quote.split('\n').collect();
        let units = |text: &str| text.encode_utf16().count();
        let mut places: Vec<usize> = (0..blocks.len().saturating_sub(lines.len() - 1)).collect();
        places.sort_by_key(|at| at.abs_diff(self.at));
        for at in places {
            let text = &blocks[at].text;
            let Some(byte) = text.find(lines[0]) else { continue };
            let from = units(&text[..byte]);
            let last = lines[lines.len() - 1];
            let to = if lines.len() == 1 { from + units(last) } else { units(last) };
            let moved = Note { at, from, to_at: at + lines.len() - 1, to, ..self.clone() };
            if moved.stands(blocks) {
                *self = Note { spot: Spot::from(&blocks[at]), ..moved };
                return true;
            }
        }
        false
    }

    fn is_sound(&self) -> bool {
        !self.id.is_empty() && !self.quote.is_empty() && (self.at, self.from) < (self.to_at, self.to)
    }
}

/// The file with the notes. It is read each time, as another window may have written it.
pub struct Notes(pub PathBuf);

impl Notes {
    /// A file that cannot be understood is an error, so that nothing is ever written over it.
    pub fn read(&self) -> io::Result<Vec<Note>> {
        match fs::read(&self.0) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    pub fn write(&self, notes: &[Note]) -> io::Result<()> {
        replace(&self.0, &serde_json::to_vec(notes)?)
    }

    /// Adds notes from a file. Of two versions of one note the later one stays.
    pub fn merge(&self, new: Vec<Note>) -> io::Result<usize> {
        let mut notes = self.read()?;
        let mut count = 0;
        for mut note in new.into_iter().filter(Note::is_sound) {
            note.color %= COLORS;
            match notes.iter_mut().find(|n| n.id == note.id) {
                Some(old) if old.time >= note.time => continue,
                Some(old) => *old = note,
                None => notes.push(note),
            }
            count += 1;
        }
        if count > 0 {
            self.write(&notes)?;
        }
        Ok(count)
    }
}

/// Writes a file so that it is either the old or the new one, never a half of it.
pub fn replace(file: &Path, data: &[u8]) -> io::Result<()> {
    let part = file.with_extension("part");
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&part, data)?;
    fs::rename(&part, file)
}

/// How notes are written out.
pub struct Paper<'a> {
    pub library: &'a Library,
    pub style: Style,
    pub names: &'a str,
    pub day: Day,
    /// Over the list of works at the end.
    pub list: &'a str,
}

struct Chapter<'a> {
    work: Option<&'a Work>,
    id: &'a str,
    notes: Vec<&'a Note>,
}

pub fn find<'a>(library: &'a Library, note: &Note) -> Option<(&'a Work, usize, &'a Edition)> {
    let work = library.work(&note.work).ok()?;
    let index = work.sources.iter().position(|e| edition_key(e) == note.edition)?;
    Some((work, index, &work.sources[index]))
}

impl Paper<'_> {
    pub fn write(&self, notes: &[Note], format: &str) -> Option<Vec<u8>> {
        match format {
            "md" => Some(self.markdown(notes).into_bytes()),
            "txt" => Some(self.plain(notes).into_bytes()),
            "rtf" => Some(self.rich(notes).into_bytes()),
            "csv" => self.table(notes),
            "json" => serde_json::to_vec_pretty(&json!({ "owrep": "notes", "notes": notes })).ok(),
            _ => None,
        }
    }

    /// Notes by work, in the order of the text.
    fn chapters<'b>(&'b self, notes: &'b [Note]) -> Vec<Chapter<'b>> {
        let mut chapters: Vec<Chapter<'b>> = Vec::new();
        for note in notes {
            match chapters.iter_mut().find(|c| c.id == note.work) {
                Some(chapter) => chapter.notes.push(note),
                None => chapters.push(Chapter {
                    work: self.library.work(&note.work).ok(),
                    id: &note.work,
                    notes: vec![note],
                }),
            }
        }
        for chapter in &mut chapters {
            chapter.notes.sort_by_key(|n| (&n.edition, n.at, n.from));
        }
        chapters
    }

    fn cited<'b>(&'b self, note: &Note) -> Option<Cited<'b>> {
        let (work, _, edition) = find(self.library, note)?;
        Some(Cited { work, edition, source: self.library.source(&edition.source_id), names: self.names })
    }

    fn footnote(&self, note: &Note) -> Line {
        let missing = || Line { before: note.work.clone(), ..Line::default() };
        self.cited(note).map_or_else(missing, |c| c.cite(self.style, &note.spot, self.day).note)
    }

    /// Every edition that is quoted, once.
    fn entries(&self, notes: &[Note]) -> Vec<Line> {
        let mut seen = Vec::new();
        let mut entries = Vec::new();
        for note in notes {
            let key = (&note.work, &note.edition);
            if !seen.contains(&key) {
                seen.push(key);
                entries
                    .extend(self.cited(note).map(|c| c.cite(self.style, &Spot::default(), self.day).entry));
            }
        }
        entries.sort_by_key(|line| line.to_string().to_lowercase());
        entries
    }

    /// Title and author.
    fn head(&self, chapter: &Chapter<'_>) -> (String, String) {
        chapter.work.map_or_else(
            || (chapter.id.to_owned(), String::new()),
            |work| (super::view::title(work, self.names), super::view::author(work, self.names)),
        )
    }

    fn plain(&self, notes: &[Note]) -> String {
        let mut out = String::new();
        for chapter in self.chapters(notes) {
            let (title, author) = self.head(&chapter);
            let _ = writeln!(out, "{title}\n{author}\n");
            for note in &chapter.notes {
                let _ = writeln!(out, "«{}»", note.quote);
                if !note.note.is_empty() {
                    let _ = writeln!(out, "{}", note.note);
                }
                let _ = writeln!(out, "{}\n", self.footnote(note));
            }
        }
        let _ = writeln!(out, "{}\n", self.list);
        for entry in self.entries(notes) {
            let _ = writeln!(out, "{entry}\n");
        }
        out
    }

    fn markdown(&self, notes: &[Note]) -> String {
        let escape = owrep_core::escape;
        let line = |l: &Line| {
            let title = if l.title.is_empty() { String::new() } else { format!("*{}*", escape(&l.title)) };
            // Addresses stay as they are, so that they can be followed.
            let after = escape(&l.after);
            let after: Vec<_> = after
                .split(' ')
                .map(|w| if w.contains("://") { w.replace('\\', "") } else { w.to_owned() })
                .collect();
            format!("{}{title}{}", escape(&l.before), after.join(" "))
        };
        let mut out = String::new();
        for chapter in self.chapters(notes) {
            let (title, author) = self.head(&chapter);
            let _ = writeln!(out, "## {}\n", escape(&title));
            if !author.is_empty() {
                let _ = writeln!(out, "{}\n", escape(&author));
            }
            for note in &chapter.notes {
                for passage in note.quote.lines() {
                    let _ = writeln!(out, "> {}\n>", escape(passage));
                }
                let _ = writeln!(out, "> {}\n", line(&self.footnote(note)));
                for paragraph in note.note.lines().filter(|l| !l.trim().is_empty()) {
                    let _ = writeln!(out, "{}\n", escape(paragraph));
                }
            }
        }
        let _ = writeln!(out, "## {}\n", escape(self.list));
        for entry in self.entries(notes) {
            let _ = writeln!(out, "- {}", line(&entry));
        }
        out
    }

    /// Rich text, which every word processor opens.
    fn rich(&self, notes: &[Note]) -> String {
        let mut out = String::from(concat!(
            r"{\rtf1\ansi\ansicpg1252\deff0\uc1{\fonttbl{\f0\froman Times New Roman;}}",
            r"{\colortbl;\red90\green90\blue90;}",
            "\n"
        ));
        let text = |line: &Line| {
            let title =
                if line.title.is_empty() { String::new() } else { format!(r"{{\i {}}}", rtf(&line.title)) };
            format!("{}{title}{}", rtf(&line.before), rtf(&line.after))
        };
        let mut add = |shape: &str, rtl: bool, body: String| {
            let side = if rtl { r"\rtlpar\qr" } else { r"\ltrpar\ql" };
            let _ = writeln!(out, r"\pard{side}{shape} {{{body}}}\par");
        };
        for chapter in self.chapters(notes) {
            let (title, author) = self.head(&chapter);
            add(r"\keepn\sb360\sa60\b\fs32\cf0\ab\afs32", is_rtl(&title), rtf(&title));
            if !author.is_empty() {
                add(r"\keepn\sa200\b0\fs24\cf0\ab0\afs24", is_rtl(&author), rtf(&author));
            }
            for note in &chapter.notes {
                let foot = self.footnote(note);
                let rtl = is_rtl(&note.quote);
                let side = if rtl { r"\ri500\li0" } else { r"\li500\ri0" };
                for passage in note.quote.lines() {
                    add(&format!(r"\keepn\sa80{side}\b0\fs26\cf0\ab0\afs28"), rtl, rtf(passage));
                }
                add(r"\sa120\b0\fs20\cf1\ab0\afs20", is_rtl(&foot.to_string()), text(&foot));
                for paragraph in note.note.lines().filter(|l| !l.trim().is_empty()) {
                    add(r"\sa120\b0\fs24\cf0\ab0\afs24", is_rtl(paragraph), rtf(paragraph));
                }
            }
        }
        add(r"\keepn\sb360\sa120\b\fs32\cf0\ab\afs32", is_rtl(self.list), rtf(self.list));
        for entry in self.entries(notes) {
            add(r"\sa120\li500\fi-500\b0\fs24\cf0\ab0\afs24", is_rtl(&entry.to_string()), text(&entry));
        }
        out + "}\n"
    }

    fn table(&self, notes: &[Note]) -> Option<Vec<u8>> {
        // Lets spreadsheet programs recognise UTF-8.
        let mut out = "\u{feff}".to_owned();
        let mut row = |cells: &[&str]| {
            let cells: Vec<String> =
                cells.iter().map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect();
            let _ = write!(out, "{}\r\n", cells.join(","));
        };
        row(&[
            "id", "title", "author", "volume", "page", "number", "color", "quote", "note", "citation", "link",
        ]);
        for chapter in self.chapters(notes) {
            let (title, author) = self.head(&chapter);
            for note in &chapter.notes {
                let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
                row(&[
                    &note.work,
                    &title,
                    &author,
                    &number(note.spot.volume),
                    &number(note.spot.page),
                    note.spot.label.as_deref().unwrap_or_default(),
                    ["yellow", "green", "blue", "pink"][usize::from(note.color % COLORS)],
                    &note.quote,
                    &note.note,
                    &self.footnote(note).to_string(),
                    &self.cited(note).map(|c| c.url()).unwrap_or_default(),
                ]);
            }
        }
        Some(out.into_bytes())
    }
}

/// Whether a line begins with a letter written from right to left.
fn is_rtl(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fefc}'))
}

/// Text for a rich text file, with runs in Arabic script marked as such.
fn rtf(text: &str) -> String {
    let mut out = String::new();
    let mut right = false;
    for word in text.split_inclusive(' ') {
        let rtl = if word.chars().any(char::is_alphabetic) { is_rtl(word) } else { right };
        if rtl != right || out.is_empty() {
            out += if rtl { r"\rtlch\loch " } else { r"\ltrch\loch " };
            right = rtl;
        }
        for c in word.chars() {
            match c {
                '\\' | '{' | '}' => out.extend(['\\', c]),
                '\n' => out += r"\line ",
                ' '..='~' => out.push(c),
                _ => {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        let _ = write!(out, r"\u{}?", *unit as i16);
                    }
                }
            }
        }
    }
    out
}

/// What the page gets of a note.
pub fn shown(library: &Library, note: &Note) -> Value {
    let mut value = json!(note);
    value["index"] = json!(find(library, note).map(|(_, index, _)| index));
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(paragraphs: &[&str]) -> Vec<Block> {
        let body: String = paragraphs.iter().map(|p| format!("<p>{p}</p>")).collect();
        let source = format!("<TEI><text><body>{body}</body></text></TEI>");
        owrep_core::parse_files("TEI", [source.as_bytes()]).unwrap()
    }

    fn note(blocks: &[Block], place: (usize, usize), end: (usize, usize)) -> Note {
        Note {
            id: "a".into(),
            work: "owr-000001".into(),
            edition: "perseus/tlg0012.tlg001.perseus-grc2".into(),
            at: place.0,
            from: place.1,
            to_at: end.0,
            to: end.1,
            color: 1,
            quote: quote(blocks, place, end).unwrap(),
            note: "A {note} *with* signs".into(),
            spot: "1/23".parse().unwrap(),
            time: 1,
        }
    }

    #[test]
    fn a_note_finds_its_words_in_a_newer_text() {
        let old = text(&["قال رسول الله", "إنما الأعمال بالنيات", "آخر"]);
        let new = text(&["مقدمة", "زيادة", "وقال رسول الله", "إنما الأعمال بالنيات", "آخر"]);
        let mut two = note(&old, (0, 4), (1, 5));
        assert_eq!(two.quote, "رسول الله\nإنما ");
        assert!(two.settle(&old) && two.at == 0);
        assert!(two.settle(&new));
        assert_eq!((two.at, two.from, two.to_at, two.to), (2, 5, 3, 5));
        assert!(!two.settle(&text(&["نص آخر"])));
        assert_eq!(quote(&old, (0, 0), (9, 1)), None);
    }

    #[test]
    fn notes_are_kept_merged_and_written_out() {
        let folder = std::env::temp_dir().join(format!("owrep-notes-{}", std::process::id()));
        let file = Notes(folder.join("notes.json"));
        let blocks = text(&["قال رسول الله"]);
        let first = note(&blocks, (0, 0), (0, 3));
        assert_eq!(file.merge(vec![first.clone(), Note { id: String::new(), ..first.clone() }]).unwrap(), 1);
        assert_eq!(file.merge(vec![first.clone()]).unwrap(), 0);
        assert_eq!(file.merge(vec![Note { time: 2, color: 9, ..first }]).unwrap(), 1);
        let notes = file.read().unwrap();
        assert_eq!((notes.len(), notes[0].color), (1, 1));

        let library = Library::open(&folder).unwrap();
        let day = "2026-12-28".parse().unwrap();
        let paper = Paper { library: &library, style: Style::Isnad, names: "tr", day, list: "Kaynakça" };
        let written = |format| String::from_utf8(paper.write(&notes, format).unwrap()).unwrap();
        assert!(written("md").contains("> Homeros, *İlyada*"), "{}", written("md"));
        assert!(written("md").contains("## Kaynakça\n\n- Homeros. *İlyada"), "{}", written("md"));
        assert!(written("csv").contains("\"1\",\"23\",\"\",\"green\",\"قال\""));
        let rich = written("rtf");
        assert!(rich.is_ascii() && rich.contains(r"A \{note\} *with* signs"));
        assert_eq!(serde_json::from_str::<Value>(&written("json")).unwrap()["notes"][0]["page"], 23);

        fs::write(&file.0, "not notes").unwrap();
        assert!(file.read().is_err() && file.merge(notes).is_err());
        assert_eq!(fs::read_to_string(&file.0).unwrap(), "not notes");
        fs::remove_dir_all(folder).unwrap();
    }
}
