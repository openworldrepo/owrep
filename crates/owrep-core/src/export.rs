use std::io::Write;
use std::str::FromStr;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::text::HEMISTICH_GAP;
use crate::{Block, Edition, Error, Kind, Part, Result, Source, Work};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Txt,
    Md,
    Json,
    Csv,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Txt, Format::Md, Format::Json, Format::Csv];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Txt => "txt",
            Format::Md => "md",
            Format::Json => "json",
            Format::Csv => "csv",
        }
    }
}

impl FromStr for Format {
    type Err = Error;

    fn from_str(name: &str) -> Result<Format> {
        let name = name.trim_start_matches('.').to_lowercase();
        Format::ALL
            .into_iter()
            .find(|f| f.extension() == name)
            .ok_or_else(|| Error::Invalid(format!("unknown format \"{name}\"; use txt, md, json or csv")))
    }
}

/// What to include besides the text. The source and licence line is always kept,
/// because the licences of the texts require it.
#[derive(Debug, Clone, Copy)]
pub struct ExportOptions {
    pub links: bool,
    pub ids: bool,
    /// Mark page changes in txt and md. json and csv always carry pages.
    pub pages: bool,
    /// Keep the notes of editors and translators.
    pub notes: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions { links: true, ids: true, pages: false, notes: true }
    }
}

/// Writes a parsed text in the given format.
pub fn export(
    out: &mut dyn Write,
    format: Format,
    work: &Work,
    edition: &Edition,
    source: Option<&Source>,
    blocks: &[Block],
    options: ExportOptions,
) -> Result<()> {
    let text: Vec<Block>;
    let blocks = if options.notes {
        blocks
    } else {
        text = blocks.iter().filter(|b| b.part == Part::Main).cloned().collect();
        &text
    };
    let credit = Credit { edition, source, options };
    match format {
        Format::Txt => txt(out, work, &credit, blocks),
        Format::Md => md(out, work, &credit, blocks),
        Format::Json => json(out, work, &credit, blocks),
        Format::Csv => csv(out, work, &credit, blocks),
    }
}

struct Credit<'a> {
    edition: &'a Edition,
    source: Option<&'a Source>,
    options: ExportOptions,
}

impl Credit<'_> {
    fn archive(&self) -> String {
        let name = self.source.map_or(self.edition.source_id.as_str(), |s| s.name.as_str());
        match &self.edition.upstream_version {
            Some(version) => format!("{name}, version {version}"),
            None => name.to_owned(),
        }
    }

    /// The print behind the text, with its editor or translator.
    fn note(&self) -> Option<String> {
        let note = self.edition.extra.get("edition_note").and_then(Value::as_str).map(str::to_owned);
        let Edition { editor, publisher, publication_year, .. } = self.edition;
        let print =
            || [editor, publisher, publication_year].into_iter().flatten().cloned().collect::<Vec<_>>();
        note.or_else(|| Some(print().join(", ")).filter(|p| !p.is_empty()))
    }

    fn license_url(&self) -> Option<String> {
        let id = self.edition.license.strip_prefix("CC-")?.split(',').next()?.to_lowercase();
        let (terms, version) = id.rsplit_once('-')?;
        Some(format!("https://creativecommons.org/licenses/{terms}/{version}/"))
    }

    fn lines(&self, work: &Work) -> Vec<String> {
        let mut source = format!("Source: {}", self.archive());
        if self.options.ids {
            source += &format!(" ({}", work.id);
            if let Some(id) = &self.edition.upstream_id {
                source += &format!(", {id}");
            }
            source.push(')');
        }
        let mut lines = vec![source];
        lines.extend(self.note().map(|note| format!("Edition: {note}")));
        if let Some(url) = self.edition.upstream_url.as_ref().filter(|_| self.options.links) {
            lines.push(url.clone());
        }
        let mut license = format!("Licence: {}", self.edition.license);
        if let Some(url) = self.license_url().filter(|_| self.options.links) {
            license += &format!(" {url}");
        }
        lines.push(license);
        lines.push(CHANGES.to_owned());
        lines
    }
}

const CHANGES: &str = "Converted by owrep: markup removed, wording unchanged. [ ] and ⟨ ⟩ hold words the editor removed or added.";

/// Title and author, in the language of the edition if they are known in it.
fn heading(work: &Work, edition: &Edition) -> (String, Option<String>) {
    let own = |names: &std::collections::BTreeMap<String, String>| {
        let languages = [&edition.language, &work.original_language, "canonical"];
        languages.iter().find_map(|l| names.get(*l)).filter(|n| !n.is_empty()).cloned()
    };
    let title = own(&work.title).unwrap_or_else(|| work.title().to_owned());
    let author = own(&work.author);
    (title, author)
}

/// The page mark to print before a block, when the page has changed.
fn page_mark(block: &Block, last: &mut (Option<u32>, Option<u32>)) -> Option<String> {
    let place = (block.volume, block.page);
    if block.page.is_none() || place == *last {
        return None;
    }
    *last = place;
    Some(match place {
        (Some(volume), Some(page)) => format!("[{volume}/{page}]"),
        (_, page) => format!("[{}]", page.unwrap_or_default()),
    })
}

/// The number to print before a passage. Of the lines of a poem every fifth has one, as in print.
fn shown(block: &Block) -> Option<&str> {
    let label = block.label.as_deref()?;
    let line = label.rsplit('.').next().unwrap_or(label).trim_end_matches(char::is_alphabetic);
    let fifth = line.parse::<u32>().is_ok_and(|n| n == 1 || n % 5 == 0);
    (block.kind != Kind::Verse || fifth).then_some(label)
}

fn txt(out: &mut dyn Write, work: &Work, credit: &Credit<'_>, blocks: &[Block]) -> Result<()> {
    let (title, author) = heading(work, credit.edition);
    writeln!(out, "{title}")?;
    if let Some(author) = author {
        writeln!(out, "{author}")?;
    }
    writeln!(out)?;
    let mut last = (None, None);
    for (n, block) in blocks.iter().enumerate() {
        if let Some(mark) = page_mark(block, &mut last).filter(|_| credit.options.pages) {
            writeln!(out, "{mark}\n")?;
        }
        if block.kind == Kind::Heading {
            writeln!(out)?;
        }
        let label = shown(block).map(|l| format!("[{l}] ")).unwrap_or_default();
        let note = if block.part == Part::Editor { "Note: " } else { "" };
        // The lines of a poem stand together.
        let gap = if block.kind == Kind::Verse && blocks.get(n + 1).is_some_and(|b| b.kind == Kind::Verse) {
            ""
        } else {
            "\n"
        };
        writeln!(out, "{label}{note}{}{gap}", block.text)?;
    }
    writeln!(out, "----\n{}", credit.lines(work).join("\n"))?;
    Ok(())
}

fn md(out: &mut dyn Write, work: &Work, credit: &Credit<'_>, blocks: &[Block]) -> Result<()> {
    let (title, author) = heading(work, credit.edition);
    writeln!(out, "# {}\n", escape(&title))?;
    if let Some(author) = author {
        writeln!(out, "{}\n", escape(&author))?;
    }
    let mut last = (None, None);
    for (n, block) in blocks.iter().enumerate() {
        if let Some(mark) = page_mark(block, &mut last).filter(|_| credit.options.pages) {
            writeln!(out, "\\{}\n", mark.replace(']', "\\]"))?;
        }
        let label =
            shown(block).map(|l| format!("\\[{}\\] ", escape(l).replace("\\.", "."))).unwrap_or_default();
        let text = label + &escape(&block.text);
        let more = blocks.get(n + 1).is_some_and(|b| b.kind == Kind::Verse);
        match block.kind {
            Kind::Heading => writeln!(out, "{} {text}\n", "#".repeat(usize::from(block.level).min(5) + 1))?,
            // Two spaces at the end keep the lines of a poem apart.
            Kind::Verse if more => writeln!(out, "> {text}  ")?,
            Kind::Verse => writeln!(out, "> {text}\n")?,
            Kind::Speaker => writeln!(out, "**{text}**\n")?,
            Kind::Stage => writeln!(out, "*{text}*\n")?,
            Kind::Paragraph if block.part == Part::Editor => writeln!(out, "*Note:* {text}\n")?,
            Kind::Paragraph => writeln!(out, "{text}\n")?,
        }
    }
    writeln!(out, "---\n")?;
    for line in credit.lines(work) {
        // Two trailing spaces keep the lines apart.
        writeln!(out, "{}  ", if line.contains("://") { line } else { escape(&line) })?;
    }
    Ok(())
}

/// Escapes what Markdown would read as formatting.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for (i, c) in text.char_indices() {
        let special = matches!(c, '\\' | '`' | '*' | '_' | '<' | '>' | '[' | ']' | '|' | '~' | '&')
            || (i == 0 && matches!(c, '#' | '+' | '-' | '='))
            || (matches!(c, '.' | ')') && i > 0 && text[..i].bytes().all(|b| b.is_ascii_digit()));
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[derive(Serialize)]
struct Document<'a> {
    generator: &'a str,
    work: Value,
    edition: Value,
    changes: &'a str,
    blocks: &'a [Block],
}

fn json(out: &mut dyn Write, work: &Work, credit: &Credit<'_>, blocks: &[Block]) -> Result<()> {
    let options = credit.options;
    let mut about = Map::new();
    if options.ids {
        about.insert("id".into(), json!(work.id));
        about.insert("slug".into(), json!(work.slug));
    }
    about.insert("title".into(), json!(work.title));
    about.insert("author".into(), json!(work.author));
    about.insert("author_century".into(), json!(work.author_century));
    about.insert("category".into(), json!(work.category));
    about.insert("region".into(), json!(work.region));
    about.insert("language".into(), json!(credit.edition.language));
    let mut edition = Map::new();
    edition.insert("source".into(), json!(credit.archive()));
    if let Some(note) = credit.note() {
        edition.insert("note".into(), json!(note));
    }
    edition.insert("license".into(), json!(credit.edition.license));
    if options.ids {
        edition.insert("upstream_id".into(), json!(credit.edition.upstream_id));
    }
    if options.links {
        edition.insert("upstream_url".into(), json!(credit.edition.upstream_url));
        edition.insert("license_url".into(), json!(credit.license_url()));
    }
    let document = Document {
        generator: concat!("owrep ", env!("CARGO_PKG_VERSION")),
        work: about.into(),
        edition: edition.into(),
        changes: CHANGES,
        blocks,
    };
    serde_json::to_writer_pretty(&mut *out, &document)?;
    writeln!(out)?;
    Ok(())
}

fn csv(out: &mut dyn Write, work: &Work, credit: &Credit<'_>, blocks: &[Block]) -> Result<()> {
    let mut table = csv::Writer::from_writer(out);
    table.write_record(["n", "type", "level", "part", "volume", "page", "label", "text"])?;
    let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
    for (n, block) in blocks.iter().enumerate() {
        let kind = match block.kind {
            Kind::Heading => "heading",
            Kind::Paragraph => "paragraph",
            Kind::Verse => "verse",
            Kind::Speaker => "speaker",
            Kind::Stage => "stage",
        };
        let part = match block.part {
            Part::Main => "main",
            Part::Editor => "editor",
        };
        table.write_record([
            &(n + 1).to_string(),
            kind,
            &block.level.to_string(),
            part,
            &number(block.volume),
            &number(block.page),
            block.label.as_deref().unwrap_or_default(),
            &block.text.replace(HEMISTICH_GAP, " / "),
        ])?;
    }
    let credit = credit.lines(work).join(" ");
    table.write_record(["", "credit", "", "", "", "", "", &credit])?;
    table.flush()?;
    Ok(())
}
