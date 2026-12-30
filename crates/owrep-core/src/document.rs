//! A document that a reader writes, with footnotes that cite the library, and the files it becomes.
//!
//! The page of the app keeps it as a tree of nodes. Here it is read into lines and runs, its
//! citations are written in the chosen style, and it is written as Markdown, HTML, Word or PDF.

use std::fmt::Write as _;
use std::io::Write as _;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::export::escape;
use crate::{Cited, Edition, Library, Line, Result, Spot, Style, Work};

/// What a footnote points to.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Pointer {
    pub id: String,
    /// The permanent ID of the edition; `index` counts for editions without one.
    #[serde(default)]
    pub edition: Option<String>,
    #[serde(default)]
    pub index: usize,
    #[serde(default)]
    pub spot: Spot,
    /// The day on which it was read.
    #[serde(default)]
    pub day: String,
}

impl Pointer {
    pub fn find<'a>(&self, library: &'a Library) -> Option<(&'a Work, &'a Edition)> {
        let work = library.work(&self.id).ok()?;
        let named = self.edition.as_ref().and_then(|id| library.named_edition(work, id));
        Some((work, named.or_else(|| work.sources.get(self.index))?))
    }
}

/// How the citations of a document are written.
#[derive(Clone, Copy)]
pub struct Manner<'a> {
    pub library: &'a Library,
    pub style: Style,
    /// Language of the names, as in [`Cited`].
    pub names: &'a str,
    /// Heading of the bibliography, or none to leave it out.
    pub bibliography: Option<&'a str>,
}

impl Manner<'_> {
    /// Styles that name the source in the text, not in a footnote.
    pub fn is_inline(&self) -> bool {
        matches!(self.style, Style::Apa | Style::Mla)
    }

    fn style(&self) -> Style {
        // Records for programs cannot stand in a text.
        if self.style.is_data() {
            Style::Chicago
        } else {
            self.style
        }
    }

    /// The citation for the text and the entry for the bibliography.
    pub fn cite(&self, pointer: &Pointer) -> Option<(Line, Line)> {
        let (work, edition) = pointer.find(self.library)?;
        let cited =
            Cited { work, edition, source: self.library.source(&edition.source_id), names: self.names };
        let day = pointer.day.parse().unwrap_or_else(|_| crate::Day::today());
        let citation = cited.cite(self.style(), &pointer.spot, day);
        Some((citation.note, citation.entry))
    }

    /// Every edition once, in the order of the alphabet.
    pub fn entries<'p>(&self, pointers: impl IntoIterator<Item = &'p Pointer>) -> Vec<Line> {
        let mut seen = std::collections::HashSet::new();
        let mut lines: Vec<Line> = Vec::new();
        for pointer in pointers {
            let Some((work, edition)) = pointer.find(self.library) else { continue };
            if seen.insert((&work.id, edition.id.as_ref().or(edition.upstream_id.as_ref()))) {
                lines.extend(self.cite(pointer).map(|(_, entry)| entry));
            }
        }
        lines.sort_by_key(|l| crate::fold(&l.to_string()));
        lines
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Run {
    pub text: String,
    pub strong: bool,
    pub em: bool,
    pub underline: bool,
    pub strike: bool,
    pub sup: bool,
    pub sub: bool,
    pub color: Option<usize>,
    pub link: Option<String>,
    /// A footnote, counted from 0. The run has no text then.
    pub note: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Align {
    #[default]
    Start,
    Center,
    End,
    Justify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mark {
    /// The number of the list in the document, so that each starts to count anew.
    pub list: usize,
    pub depth: usize,
    /// None for a bullet, and none too for a second paragraph of an item.
    pub number: Option<usize>,
    pub bullet: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Paragraph {
    pub heading: u8,
    pub quote: bool,
    pub align: Align,
    pub rtl: bool,
    pub mark: Option<Mark>,
    pub runs: Vec<Run>,
}

impl Paragraph {
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

pub(crate) struct Cell {
    pub head: bool,
    pub lines: Vec<Paragraph>,
}

pub(crate) enum Item {
    Line(Paragraph),
    Table(Vec<Vec<Cell>>),
    Rule,
}

pub struct Document {
    pub title: String,
    pub(crate) items: Vec<Item>,
    pub(crate) notes: Vec<Paragraph>,
    pub(crate) entries: Option<(String, Vec<Paragraph>)>,
}

/// The kinds of files a document can become.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    Docx,
    Pdf,
    Html,
    Md,
}

impl Paper {
    pub fn extension(self) -> &'static str {
        match self {
            Paper::Docx => "docx",
            Paper::Pdf => "pdf",
            Paper::Html => "html",
            Paper::Md => "md",
        }
    }
}

pub(crate) fn is_arabic(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
}

/// Whether a text starts, by its first letter, in a script written from the right.
fn from_the_right(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(is_arabic)
}

/// A text in pieces of one script, as Arabic letters need another size. Marks and digits go with
/// what is before them.
pub(crate) fn by_script(text: &str) -> Vec<(bool, &str)> {
    let mut pieces: Vec<(bool, usize)> = Vec::new();
    for (at, c) in text.char_indices().filter(|(_, c)| c.is_alphabetic()) {
        let arabic = is_arabic(c);
        match pieces.last() {
            None => pieces.push((arabic, 0)),
            Some((last, _)) if *last != arabic => pieces.push((arabic, at)),
            _ => {}
        }
    }
    if pieces.is_empty() {
        return if text.is_empty() { Vec::new() } else { vec![(false, text)] };
    }
    let ends: Vec<usize> = pieces.iter().skip(1).map(|p| p.1).chain([text.len()]).collect();
    pieces.iter().zip(ends).map(|((arabic, from), to)| (*arabic, &text[*from..to])).collect()
}

fn line_runs(line: &Line) -> Vec<Run> {
    let run = |text: &str, em| Run { text: text.to_owned(), em, ..Run::default() };
    [run(&line.before, false), run(&line.title, true), run(&line.after, false)]
        .into_iter()
        .filter(|r| !r.text.is_empty())
        .collect()
}

struct Reader<'a> {
    manner: Manner<'a>,
    items: Vec<Item>,
    notes: Vec<Paragraph>,
    pointers: Vec<Pointer>,
    lists: usize,
}

/// Where a paragraph stands.
#[derive(Clone, Default)]
struct Place {
    quote: bool,
    mark: Option<Mark>,
    depth: usize,
}

impl Reader<'_> {
    fn children(node: &Value) -> impl Iterator<Item = &Value> {
        node["content"].as_array().into_iter().flatten()
    }

    fn block(&mut self, node: &Value, place: &Place, out: &mut Vec<Item>) {
        match node["type"].as_str().unwrap_or_default() {
            kind @ ("paragraph" | "heading") => {
                let runs = self.runs(node);
                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                let rtl = match node["attrs"]["dir"].as_str() {
                    Some(dir) => dir == "rtl",
                    None => from_the_right(&text),
                };
                let align = match node["attrs"]["align"].as_str() {
                    Some("center") => Align::Center,
                    Some("end") => Align::End,
                    Some("justify") => Align::Justify,
                    _ => Align::Start,
                };
                let heading = if kind == "heading" {
                    node["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6) as u8
                } else {
                    0
                };
                out.push(Item::Line(Paragraph {
                    heading,
                    quote: place.quote,
                    align,
                    rtl,
                    mark: place.mark.clone(),
                    runs,
                }));
            }
            "blockquote" => {
                let place = Place { quote: true, ..place.clone() };
                Self::children(node).for_each(|n| self.block(n, &place, out));
            }
            kind @ ("bullet_list" | "ordered_list") => {
                self.lists += 1;
                let (list, bullet) = (self.lists, kind == "bullet_list");
                let first = node["attrs"]["order"].as_u64().unwrap_or(1) as usize;
                for (n, item) in Self::children(node).enumerate() {
                    let mut mark =
                        Mark { list, depth: place.depth, number: (!bullet).then_some(first + n), bullet };
                    for child in Self::children(item) {
                        let inner =
                            Place { mark: Some(mark.clone()), depth: place.depth + 1, quote: place.quote };
                        self.block(child, &inner, out);
                        mark.number = None;
                        mark.bullet = false;
                    }
                }
            }
            "table" => {
                let mut rows = Vec::new();
                for row in Self::children(node) {
                    let mut cells = Vec::new();
                    for cell in Self::children(row) {
                        let mut inner = Vec::new();
                        Self::children(cell).for_each(|n| self.block(n, &Place::default(), &mut inner));
                        // Files of the simpler kinds know no table in a table.
                        let lines = inner.into_iter().filter_map(|i| match i {
                            Item::Line(line) => Some(line),
                            _ => None,
                        });
                        cells.push(Cell { head: cell["type"] == "table_header", lines: lines.collect() });
                    }
                    rows.push(cells);
                }
                out.push(Item::Table(rows));
            }
            "horizontal_rule" => out.push(Item::Rule),
            _ => Self::children(node).for_each(|n| self.block(n, place, out)),
        }
    }

    fn runs(&mut self, node: &Value) -> Vec<Run> {
        let mut runs = Vec::new();
        for child in Self::children(node) {
            match child["type"].as_str().unwrap_or_default() {
                "text" => {
                    let mut run =
                        Run { text: child["text"].as_str().unwrap_or_default().into(), ..Run::default() };
                    for mark in child["marks"].as_array().into_iter().flatten() {
                        match mark["type"].as_str().unwrap_or_default() {
                            "strong" => run.strong = true,
                            "em" => run.em = true,
                            "underline" => run.underline = true,
                            "strike" => run.strike = true,
                            "sup" => run.sup = true,
                            "sub" => run.sub = true,
                            "mark" => {
                                run.color = Some(mark["attrs"]["color"].as_u64().unwrap_or(0) as usize % 4)
                            }
                            "link" => run.link = mark["attrs"]["href"].as_str().map(str::to_owned),
                            _ => {}
                        }
                    }
                    runs.push(run);
                }
                "hard_break" => runs.push(Run { text: "\n".into(), ..Run::default() }),
                "footnote" => self.footnote(&child["attrs"], &mut runs),
                _ => {}
            }
        }
        runs
    }

    fn footnote(&mut self, attrs: &Value, runs: &mut Vec<Run>) {
        let pointer = serde_json::from_value::<Pointer>(attrs["cite"].clone()).ok();
        let own = attrs["text"].as_str().unwrap_or_default().trim();
        let cited = pointer.as_ref().and_then(|p| self.manner.cite(p));
        self.pointers.extend(pointer.filter(|_| cited.is_some()));
        let mut words = cited.map(|(note, _)| line_runs(&note)).unwrap_or_default();
        if self.manner.is_inline() && !words.is_empty() && own.is_empty() {
            runs.push(Run { text: " ".into(), ..Run::default() });
            runs.append(&mut words);
            return;
        }
        if !own.is_empty() {
            let gap = if words.is_empty() { "" } else { " " };
            words.push(Run { text: format!("{gap}{own}"), ..Run::default() });
        }
        if runs.last().is_some_and(|r| r.note.is_some()) {
            runs.push(Run { text: ",".into(), sup: true, ..Run::default() });
        }
        runs.push(Run { note: Some(self.notes.len()), ..Run::default() });
        let text: String = words.iter().map(|r| r.text.as_str()).collect();
        self.notes.push(Paragraph { rtl: from_the_right(&text), runs: words, ..Paragraph::default() });
    }
}

impl Document {
    /// Reads the tree of the page.
    pub fn read(title: &str, tree: &Value, manner: Manner<'_>) -> Document {
        let mut reader =
            Reader { manner, items: Vec::new(), notes: Vec::new(), pointers: Vec::new(), lists: 0 };
        let mut items = std::mem::take(&mut reader.items);
        reader.block(tree, &Place::default(), &mut items);
        let entries = manner.bibliography.filter(|_| !reader.pointers.is_empty()).map(|heading| {
            let lines = manner.entries(&reader.pointers).into_iter().map(|line| {
                let runs = line_runs(&line);
                Paragraph { rtl: from_the_right(&line.to_string()), runs, ..Paragraph::default() }
            });
            (heading.to_owned(), lines.collect())
        });
        Document { title: title.trim().to_owned(), items, notes: reader.notes, entries }
    }

    /// The paragraphs as plain texts, to compare them with a text of the library.
    pub fn lines(tree: &Value) -> Vec<String> {
        fn text(node: &Value, out: &mut String) {
            match node["type"].as_str() {
                Some("text") => *out += node["text"].as_str().unwrap_or_default(),
                Some("hard_break") => out.push(' '),
                _ => node["content"].as_array().into_iter().flatten().for_each(|n| text(n, out)),
            }
        }
        fn walk(node: &Value, out: &mut Vec<String>) {
            if matches!(node["type"].as_str(), Some("paragraph" | "heading")) {
                let mut line = String::new();
                text(node, &mut line);
                out.push(line);
            } else {
                node["content"].as_array().into_iter().flatten().for_each(|n| walk(n, out));
            }
        }
        let mut lines = Vec::new();
        walk(tree, &mut lines);
        lines
    }

    pub fn write(&self, paper: Paper) -> Result<Vec<u8>> {
        match paper {
            Paper::Docx => self.docx(),
            Paper::Pdf => crate::pdf::write(self),
            Paper::Html => Ok(self.html().into_bytes()),
            Paper::Md => Ok(self.markdown().into_bytes()),
        }
    }

    /// Letters that would be empty boxes in a PDF, as no font on this computer has them.
    pub fn lacking(&self) -> String {
        crate::pdf::lacking(self)
    }

    pub(crate) fn is_rtl(&self) -> bool {
        let first = self.items.iter().find_map(|i| match i {
            Item::Line(line) if !line.text().trim().is_empty() => Some(line.rtl),
            _ => None,
        });
        first.unwrap_or_else(|| from_the_right(&self.title))
    }

    // ---- Markdown ----

    fn markdown(&self) -> String {
        let mut out = String::new();
        if !self.title.is_empty() {
            let _ = writeln!(out, "# {}\n", escape(&self.title));
        }
        let runs = |line: &Paragraph| -> String {
            let mut text = String::new();
            for run in &line.runs {
                if let Some(note) = run.note {
                    let _ = write!(text, "[^{}]", note + 1);
                    continue;
                }
                // Two notes beside each other stand apart by their brackets here.
                if run.sup && run.text == "," && text.ends_with(']') {
                    continue;
                }
                if run.text == "\n" {
                    text += "  \n";
                    continue;
                }
                // Marks may not stand beside a space.
                let words = run.text.trim();
                let (lead, tail) = match run.text.find(words).filter(|_| !words.is_empty()) {
                    Some(at) => (&run.text[..at], &run.text[at + words.len()..]),
                    None => (run.text.as_str(), ""),
                };
                let mut said = escape(words);
                for (on, open, close) in [
                    (run.sup, "<sup>", "</sup>"),
                    (run.sub, "<sub>", "</sub>"),
                    (run.color.is_some(), "<mark>", "</mark>"),
                    (run.underline, "<u>", "</u>"),
                    (run.strike, "~~", "~~"),
                    (run.em, "*", "*"),
                    (run.strong, "**", "**"),
                ] {
                    if on && !words.is_empty() {
                        said = format!("{open}{said}{close}");
                    }
                }
                if let Some(link) = &run.link {
                    said = format!("[{said}](<{link}>)");
                }
                text += lead;
                text += &said;
                text += tail;
            }
            text
        };
        for item in &self.items {
            match item {
                Item::Rule => out += "---\n\n",
                Item::Table(rows) => {
                    for (n, row) in rows.iter().enumerate() {
                        let cells: Vec<String> = row
                            .iter()
                            .map(|c| {
                                c.lines
                                    .iter()
                                    .map(&runs)
                                    .collect::<Vec<_>>()
                                    .join("<br>")
                                    .replace("  \n", "<br>")
                            })
                            .collect();
                        let _ = writeln!(out, "| {} |", cells.join(" | "));
                        if n == 0 {
                            let _ = writeln!(out, "|{}", " --- |".repeat(cells.len()));
                        }
                    }
                    out.push('\n');
                }
                Item::Line(line) => {
                    let mut text = runs(line);
                    if line.heading > 0 {
                        text = format!("{} {text}", "#".repeat(usize::from(line.heading) + 1));
                    }
                    let mut indent = String::new();
                    if let Some(mark) = &line.mark {
                        indent = "    ".repeat(mark.depth);
                        text = match (mark.number, mark.bullet) {
                            (Some(n), _) => format!("{n}. {text}"),
                            (_, true) => format!("- {text}"),
                            _ => format!("    {text}"),
                        };
                    }
                    let lead = if line.quote { "> " } else { "" };
                    for part in text.split('\n') {
                        let _ = writeln!(out, "{lead}{indent}{part}");
                    }
                    out.push('\n');
                }
            }
        }
        if let Some((heading, lines)) = &self.entries {
            let _ = writeln!(out, "## {heading}\n");
            lines.iter().for_each(|l| out += &format!("- {}\n", runs(l)));
            out.push('\n');
        }
        for (n, note) in self.notes.iter().enumerate() {
            let _ = writeln!(out, "[^{}]: {}", n + 1, runs(note).replace('\n', "\n    "));
        }
        out.trim_end().to_owned() + "\n"
    }

    // ---- HTML ----

    fn html(&self) -> String {
        let runs = |line: &Paragraph| -> String {
            let mut out = String::new();
            for run in &line.runs {
                if let Some(note) = run.note {
                    let n = note + 1;
                    let _ = write!(out, "<sup><a href=\"#n{n}\" id=\"r{n}\">{n}</a></sup>");
                    continue;
                }
                let mut said = xml(&run.text).replace('\n', "<br>");
                let color = run.color.map(|c| format!("<mark class=\"c{c}\">")).unwrap_or_default();
                for (on, open, close) in [
                    (run.sup, "<sup>", "</sup>"),
                    (run.sub, "<sub>", "</sub>"),
                    (run.color.is_some(), color.as_str(), "</mark>"),
                    (run.underline, "<u>", "</u>"),
                    (run.strike, "<s>", "</s>"),
                    (run.em, "<em>", "</em>"),
                    (run.strong, "<strong>", "</strong>"),
                ] {
                    if on {
                        said = format!("{open}{said}{close}");
                    }
                }
                if let Some(link) =
                    run.link.as_ref().filter(|l| l.starts_with("http") || l.starts_with("mailto:"))
                {
                    said = format!("<a href=\"{}\">{said}</a>", xml(link));
                }
                out += &said;
            }
            out
        };
        let attributes = |line: &Paragraph| {
            let align = match line.align {
                Align::Start => "",
                Align::Center => " style=\"text-align:center\"",
                Align::End => " style=\"text-align:end\"",
                Align::Justify => " style=\"text-align:justify\"",
            };
            format!(" dir=\"{}\"{align}", if line.rtl { "rtl" } else { "ltr" })
        };
        let line = |l: &Paragraph| {
            let tag = if l.heading > 0 { format!("h{}", (l.heading + 1).min(6)) } else { "p".into() };
            format!("<{tag}{}>{}</{tag}>\n", attributes(l), runs(l))
        };
        let mut body = String::new();
        // Lists that are open, each with its number and closing tag.
        let mut open: Vec<(usize, &str)> = Vec::new();
        let mut quoted = false;
        for item in &self.items {
            let mark = if let Item::Line(l) = item { l.mark.as_ref() } else { None };
            let deep = mark.map_or(0, |m| m.depth + 1);
            while open.len() > deep
                || (open.len() == deep && open.last().zip(mark).is_some_and(|(o, m)| o.0 != m.list))
            {
                body += &format!("</li></{}>\n", open.pop().map_or("ul", |o| o.1));
            }
            let quote = matches!(item, Item::Line(l) if l.quote);
            if quote != quoted && open.is_empty() {
                body += if quote { "<blockquote>\n" } else { "</blockquote>\n" };
                quoted = quote;
            }
            match item {
                Item::Rule => body += "<hr>\n",
                Item::Table(rows) => {
                    body += "<table>\n";
                    for row in rows {
                        body += "<tr>";
                        for cell in row {
                            let tag = if cell.head { "th" } else { "td" };
                            let lines: String = cell.lines.iter().map(line).collect();
                            let _ = write!(body, "<{tag}>{lines}</{tag}>");
                        }
                        body += "</tr>\n";
                    }
                    body += "</table>\n";
                }
                Item::Line(l) => {
                    if let Some(mark) = mark {
                        if open.len() < deep {
                            let first = mark
                                .number
                                .filter(|n| *n > 1)
                                .map(|n| format!(" start=\"{n}\""))
                                .unwrap_or_default();
                            let tag = if mark.number.is_some() { "ol" } else { "ul" };
                            let dir = if l.rtl { " dir=\"rtl\"" } else { "" };
                            let _ = writeln!(body, "<{tag}{first}{dir}><li>");
                            open.push((mark.list, tag));
                        } else if mark.number.is_some() || mark.bullet {
                            body += "</li><li>";
                        }
                    }
                    body += &line(l);
                }
            }
        }
        while let Some((_, tag)) = open.pop() {
            let _ = writeln!(body, "</li></{tag}>");
        }
        if quoted {
            body += "</blockquote>\n";
        }
        if !self.notes.is_empty() {
            body += "<hr>\n<ol class=\"notes\">\n";
            for (n, note) in self.notes.iter().enumerate() {
                let n = n + 1;
                let _ = writeln!(
                    body,
                    "<li id=\"n{n}\"{}>{} <a href=\"#r{n}\">↩</a></li>",
                    attributes(note),
                    runs(note)
                );
            }
            body += "</ol>\n";
        }
        if let Some((heading, lines)) = &self.entries {
            let _ = writeln!(body, "<h2 dir=\"auto\">{}</h2>", xml(heading));
            lines
                .iter()
                .for_each(|l| body += &format!("<p class=\"entry\"{}>{}</p>\n", attributes(l), runs(l)));
        }
        let title = xml(&self.title);
        let dir = if self.is_rtl() { "rtl" } else { "ltr" };
        let heading =
            if title.is_empty() { String::new() } else { format!("<h1 dir=\"auto\">{title}</h1>\n") };
        format!(
            "<!doctype html>\n<html dir=\"{dir}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" \
             content=\"width=device-width,initial-scale=1\">\n<title>{title}</title>\n<style>\n{HTML_LOOK}</style>\n\
             </head>\n<body>\n{heading}{body}</body>\n</html>\n"
        )
    }

    // ---- Word ----

    fn docx(&self) -> Result<Vec<u8>> {
        let mut links: Vec<String> = Vec::new();
        let mut body = String::new();
        if !self.title.is_empty() {
            let line = Paragraph {
                rtl: from_the_right(&self.title),
                runs: vec![Run { text: self.title.clone(), ..Run::default() }],
                ..Paragraph::default()
            };
            body += &word_line(&line, Some("Title"), "", &mut links);
        }
        for item in &self.items {
            match item {
                Item::Line(line) => body += &word_line(line, None, "", &mut links),
                Item::Rule => {
                    body += "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" \
                             w:color=\"808080\"/></w:pBdr></w:pPr></w:p>";
                }
                Item::Table(rows) => {
                    let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                    let width = 9070 / columns;
                    let rtl = rows
                        .iter()
                        .flatten()
                        .flat_map(|c| &c.lines)
                        .find(|l| !l.runs.is_empty())
                        .is_some_and(|l| l.rtl);
                    body += "<w:tbl><w:tblPr>";
                    if rtl {
                        body += "<w:bidiVisual/>";
                    }
                    body += "<w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>";
                    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                        let _ = write!(
                            body,
                            "<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>"
                        );
                    }
                    body += "</w:tblBorders></w:tblPr><w:tblGrid>";
                    body += &format!("<w:gridCol w:w=\"{width}\"/>").repeat(columns);
                    body += "</w:tblGrid>";
                    for row in rows {
                        body += "<w:tr>";
                        for cell in row {
                            let _ = write!(
                                body,
                                "<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/></w:tcPr>"
                            );
                            for line in &cell.lines {
                                let mut line = line.clone();
                                line.runs.iter_mut().for_each(|r| r.strong |= cell.head);
                                body += &word_line(&line, None, "", &mut links);
                            }
                            if cell.lines.is_empty() {
                                body += "<w:p/>";
                            }
                            body += "</w:tc>";
                        }
                        body += "</w:tr>";
                    }
                    // Word joins two tables that nothing stands between.
                    body += "</w:tbl><w:p/>";
                }
            }
        }
        if let Some((heading, lines)) = &self.entries {
            let run = Run { text: heading.clone(), ..Run::default() };
            let line = Paragraph {
                heading: 1,
                rtl: from_the_right(heading),
                runs: vec![run],
                ..Paragraph::default()
            };
            body += &word_line(&line, None, "", &mut links);
            lines.iter().for_each(|l| body += &word_line(l, Some("Bibliography"), "", &mut links));
        }
        let mut notes = String::from(
            "<w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>\
             <w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>",
        );
        // Links in notes would need a list of their own, so they stay plain there.
        for (n, note) in self.notes.iter().enumerate() {
            let lead = "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteRef/></w:r>\
                        <w:r><w:t xml:space=\"preserve\"> </w:t></w:r>";
            let mut plain = note.clone();
            plain.runs.iter_mut().for_each(|r| r.link = None);
            let line = word_line(&plain, Some("FootnoteText"), lead, &mut Vec::new());
            let _ = write!(notes, "<w:footnote w:id=\"{}\">{line}</w:footnote>", n + 1);
        }

        let mut lists: Vec<(usize, bool, usize, usize)> = Vec::new();
        for item in &self.items {
            if let Item::Line(Paragraph { mark: Some(m), .. }) = item {
                if !lists.iter().any(|l| l.0 == m.list) {
                    lists.push((m.list, m.number.is_some(), m.depth, m.number.unwrap_or(1)));
                }
            }
        }
        let mut numbering = String::new();
        for (id, ordered) in [(0, false), (1, true)] {
            let _ = write!(
                numbering,
                "<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>"
            );
            for level in 0..9 {
                let (format, text) = match (ordered, level % 3) {
                    (true, 0) => ("decimal", format!("%{}.", level + 1)),
                    (true, 1) => ("lowerLetter", format!("%{}.", level + 1)),
                    (true, _) => ("lowerRoman", format!("%{}.", level + 1)),
                    (false, 0) => ("bullet", "•".into()),
                    (false, _) => ("bullet", "–".into()),
                };
                let _ = write!(
                    numbering,
                    "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/>\
                     <w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                    720 * (level + 1)
                );
            }
            numbering += "</w:abstractNum>";
        }
        for (list, ordered, depth, first) in lists {
            let _ = write!(
                numbering,
                "<w:num w:numId=\"{list}\"><w:abstractNumId w:val=\"{}\"/>",
                usize::from(ordered)
            );
            if ordered {
                let _ = write!(
                    numbering,
                    "<w:lvlOverride w:ilvl=\"{0}\"><w:startOverride w:val=\"{first}\"/></w:lvlOverride>",
                    depth.min(8)
                );
            }
            numbering += "</w:num>";
        }

        let mut relations = String::new();
        for (n, (kind, target)) in [
            ("styles", "styles.xml"),
            ("numbering", "numbering.xml"),
            ("footnotes", "footnotes.xml"),
            ("footer", "footer1.xml"),
        ]
        .iter()
        .enumerate()
        {
            let _ =
                write!(relations, "<Relationship Id=\"r{n}\" Type=\"{OFFICE}/{kind}\" Target=\"{target}\"/>");
        }
        for (n, link) in links.iter().enumerate() {
            let _ = write!(
                relations,
                "<Relationship Id=\"l{n}\" Type=\"{OFFICE}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                xml(link)
            );
        }
        let bidi = if self.is_rtl() { "<w:bidi/>" } else { "" };
        let part = |root: &str, inner: &str| {
            format!("{HEAD}<w:{root} xmlns:w=\"{WORD}\" xmlns:r=\"{OFFICE}\">{inner}</w:{root}>")
        };
        let types: String = [
            ("document", "document.main"),
            ("styles", "styles"),
            ("numbering", "numbering"),
            ("footnotes", "footnotes"),
            ("footer1", "footer"),
        ]
        .iter()
        .map(|(name, kind)| {
            format!("<Override PartName=\"/word/{name}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>")
        })
        .collect();
        let package = "http://schemas.openxmlformats.org/package/2006";
        let files = [
            (
                "[Content_Types].xml",
                format!(
                    "{HEAD}<Types xmlns=\"{package}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                     <Default Extension=\"xml\" ContentType=\"application/xml\"/>{types}<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"
                ),
            ),
            (
                "_rels/.rels",
                format!(
                    "{HEAD}<Relationships xmlns=\"{package}/relationships\"><Relationship Id=\"r1\" Type=\"{OFFICE}/officeDocument\" Target=\"word/document.xml\"/>\
                     <Relationship Id=\"r2\" Type=\"{package}/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>"
                ),
            ),
            (
                "docProps/core.xml",
                format!(
                    "{HEAD}<cp:coreProperties xmlns:cp=\"{package}/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
                    xml(&self.title)
                ),
            ),
            (
                "word/document.xml",
                part(
                    "document",
                    &format!(
                        "<w:body>{body}<w:sectPr><w:footerReference w:type=\"default\" r:id=\"r3\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
                         <w:pgMar w:top=\"1418\" w:right=\"1418\" w:bottom=\"1418\" w:left=\"1418\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>{bidi}</w:sectPr></w:body>"
                    ),
                ),
            ),
            ("word/_rels/document.xml.rels", format!("{HEAD}<Relationships xmlns=\"{package}/relationships\">{relations}</Relationships>")),
            ("word/styles.xml", part("styles", WORD_STYLES)),
            ("word/numbering.xml", part("numbering", &numbering)),
            ("word/footnotes.xml", part("footnotes", &notes)),
            (
                "word/footer1.xml",
                part(
                    "ftr",
                    "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
                     <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
                ),
            ),
        ];
        Ok(zip(&files)?)
    }
}

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const HTML_LOOK: &str = "body{max-width:42rem;margin:3rem auto;padding:0 1.2rem;font:1.125rem/1.6 Georgia,\"Times New Roman\",serif;color:#111;background:#fff}\n\
[dir=rtl]{font-family:Amiri,\"Traditional Arabic\",\"Times New Roman\",serif;font-size:1.35rem;line-height:1.9}\n\
h1,h2,h3,h4{line-height:1.3}\nblockquote{margin:1rem 0;padding-inline-start:1.2rem;border-inline-start:3px solid #bbb}\n\
table{border-collapse:collapse;width:100%}\ntd,th{border:1px solid #999;padding:.3rem .6rem;text-align:start;vertical-align:top}\ntd p,th p{margin:.2rem 0}\n\
.notes{font-size:.9rem}\n.entry{padding-inline-start:2rem;text-indent:-2rem}\nmark{background:#ffe08a}\n.c1{background:#bfe5c3}\n.c2{background:#bcd8f7}\n.c3{background:#f7c6d6}\n";

const WORD_STYLES: &str = "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:eastAsia=\"Times New Roman\" w:cs=\"Times New Roman\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"30\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"320\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"360\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"40\"/><w:szCs w:val=\"46\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"360\" w:after=\"160\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"32\"/><w:szCs w:val=\"38\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"280\" w:after=\"120\"/><w:outlineLvl w:val=\"1\"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"28\"/><w:szCs w:val=\"34\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading3\"><w:name w:val=\"heading 3\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"2\"/></w:pPr><w:rPr><w:b/><w:bCs/><w:i/><w:iCs/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:ind w:left=\"567\" w:right=\"567\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Bibliography\"><w:name w:val=\"Bibliography\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"567\" w:hanging=\"567\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"FootnoteText\"><w:name w:val=\"footnote text\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"40\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:rPr><w:sz w:val=\"20\"/><w:szCs w:val=\"24\"/></w:rPr></w:style>\
<w:style w:type=\"character\" w:styleId=\"FootnoteReference\"><w:name w:val=\"footnote reference\"/><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr></w:style>\
<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"1B3B8F\"/><w:u w:val=\"single\"/></w:rPr></w:style>";

/// Text for XML and HTML, without the characters that XML cannot hold.
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\t' => out.push(c),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn word_line(line: &Paragraph, style: Option<&str>, lead: &str, links: &mut Vec<String>) -> String {
    let own = match line.heading {
        0 if line.quote => Some("Quote".to_owned()),
        0 => None,
        n => Some(format!("Heading{}", n.min(3))),
    };
    let mut out = String::from("<w:p><w:pPr>");
    if let Some(style) = style.map(str::to_owned).or(own) {
        let _ = write!(out, "<w:pStyle w:val=\"{style}\"/>");
    }
    if let Some(mark) = &line.mark {
        if mark.bullet || mark.number.is_some() {
            let _ = write!(
                out,
                "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                mark.depth.min(8),
                mark.list
            );
        }
    }
    if line.rtl {
        out += "<w:bidi/>";
    }
    if let Some(mark) = line.mark.as_ref().filter(|m| !m.bullet && m.number.is_none()) {
        let _ = write!(out, "<w:ind w:left=\"{}\"/>", 720 * (mark.depth + 1));
    }
    // In a paragraph from the right Word takes "left" for its beginning.
    match line.align {
        Align::Start => {}
        Align::Center => out += "<w:jc w:val=\"center\"/>",
        Align::End => out += "<w:jc w:val=\"right\"/>",
        Align::Justify => out += "<w:jc w:val=\"both\"/>",
    }
    out += "</w:pPr>";
    out += lead;
    for run in &line.runs {
        if let Some(note) = run.note {
            let _ = write!(
                out,
                "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteReference w:id=\"{}\"/></w:r>",
                note + 1
            );
            continue;
        }
        if run.text == "\n" {
            out += "<w:r><w:br/></w:r>";
            continue;
        }
        let link = run.link.as_ref().filter(|l| l.starts_with("http") || l.starts_with("mailto:"));
        if let Some(link) = link {
            let _ = write!(out, "<w:hyperlink r:id=\"l{}\">", links.len());
            links.push(link.clone());
        }
        for (arabic, text) in by_script(&run.text) {
            out += "<w:r><w:rPr>";
            if link.is_some() {
                out += "<w:rStyle w:val=\"Hyperlink\"/>";
            }
            for (on, tags) in
                [(run.strong, "<w:b/><w:bCs/>"), (run.em, "<w:i/><w:iCs/>"), (run.strike, "<w:strike/>")]
            {
                if on {
                    out += tags;
                }
            }
            if let Some(color) = run.color {
                let _ = write!(
                    out,
                    "<w:highlight w:val=\"{}\"/>",
                    ["yellow", "green", "cyan", "magenta"][color % 4]
                );
            }
            if run.underline {
                out += "<w:u w:val=\"single\"/>";
            }
            if run.sup || run.sub {
                let _ = write!(
                    out,
                    "<w:vertAlign w:val=\"{}\"/>",
                    if run.sup { "superscript" } else { "subscript" }
                );
            }
            if arabic {
                out += "<w:rtl/>";
            }
            let _ = write!(out, "</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", xml(text));
        }
        if link.is_some() {
            out += "</w:hyperlink>";
        }
    }
    out + "</w:p>"
}

/// A ZIP file, in the plain form that office programs read.
fn zip(files: &[(&str, String)]) -> std::io::Result<Vec<u8>> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let mut crc = Crc::new();
        crc.update(text.as_bytes());
        let mut packer = DeflateEncoder::new(Vec::new(), Compression::default());
        packer.write_all(text.as_bytes())?;
        let packed = packer.finish()?;
        let mut about = Vec::new();
        // Version, UTF-8 names, deflate, and the first day that the format knows.
        for field in [20u16, 0x800, 8, 0, 0x21] {
            about.extend(field.to_le_bytes());
        }
        for field in [crc.sum(), packed.len() as u32, text.len() as u32] {
            about.extend(field.to_le_bytes());
        }
        about.extend((name.len() as u16).to_le_bytes());
        about.extend([0, 0]);
        let place = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(packed);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(about);
        list.extend([0; 10]);
        list.extend(place.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (start, size, count) = (out.len() as u32, list.len() as u32, files.len() as u16);
    out.extend(list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    Ok(out)
}
