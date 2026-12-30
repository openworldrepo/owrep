//! Reads the running text of TEI editions.

use std::sync::LazyLock;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use regex::Regex;

use crate::text::HEMISTICH_GAP;
use crate::{Block, Error, Kind, Part, Result};

/// Not part of the text.
const SKIPPED: [&[u8]; 6] = [b"facsimile", b"standOff", b"fw", b"figDesc", b"rdg", b"interpGrp"];
/// Of two readings in a `choice`, the corrected one is kept, and an abbreviation as it is printed.
const SECOND: [&[u8]; 3] = [b"sic", b"reg", b"expan"];
/// Elements that are passages, or hold passages.
const PASSAGES: [&[u8]; 43] = [
    b"head",
    b"p",
    b"ab",
    b"item",
    b"l",
    b"speaker",
    b"stage",
    b"text",
    b"front",
    b"body",
    b"back",
    b"group",
    b"div",
    b"div1",
    b"div2",
    b"div3",
    b"div4",
    b"lg",
    b"sp",
    b"list",
    b"table",
    b"row",
    b"figure",
    b"listBibl",
    b"byline",
    b"opener",
    b"closer",
    b"salute",
    b"signed",
    b"trailer",
    b"dateline",
    b"argument",
    b"epigraph",
    b"castList",
    b"castItem",
    b"listPerson",
    b"person",
    b"titlePage",
    b"titlePart",
    b"docAuthor",
    b"docImprint",
    b"docDate",
    b"incipit",
];

static LEVELS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<cRefPattern\b[^>]*replacementPattern\s*=\s*"([^"]*)""#).expect("valid pattern")
});

/// Signs around words, written once the end of the words is known.
struct Mark {
    signs: (&'static str, &'static str),
    from: usize,
    passage: usize,
}

struct Open {
    name: Vec<u8>,
    /// What to go back to at the end of the element.
    kind: Kind,
    /// Whether the element added its number to `path`.
    numbered: bool,
    mark: Option<Mark>,
    /// The passage a note interrupts.
    interrupted: Option<(String, Vec<String>)>,
}

struct Tei<'a> {
    out: &'a mut Vec<Block>,
    open: Vec<Open>,
    kind: Kind,
    inside: bool,
    notes_open: usize,
    phrases: usize,
    /// A papyrus, where every line of the sheet is a passage.
    papyrus: bool,
    depth: u8,
    volume: Option<u32>,
    page: Option<u32>,
    /// Numbers of the divisions we are in, such as book and chapter.
    path: Vec<String>,
    /// How many numbers a reference to this edition has, and whether the last is that of a line.
    /// Zero if the file does not tell.
    levels: usize,
    lines: bool,
    label: Option<String>,
    /// The last column of Stephanus or the like, until a passage carries it.
    column: Option<String>,
    text: String,
    halves: Vec<String>,
    /// Volume and page on which the current passage starts.
    start: Option<(Option<u32>, Option<u32>)>,
    /// A word goes on over the end of a line or page.
    joins: bool,
    /// Passages written so far.
    passages: usize,
    notes: Vec<Block>,
}

pub(crate) fn read(source: &str, out: &mut Vec<Block>) -> Result<()> {
    let header = &source[..source.find("</teiHeader").unwrap_or_default()];
    let patterns = || LEVELS.captures_iter(header).filter_map(|c| c.get(1)).map(|m| m.as_str());
    let count = |pattern: &str| pattern.matches('$').count();
    let levels = patterns().map(count).max().unwrap_or_default();
    let lines = patterns().any(|p| count(p) == levels && p.rsplit('/').next().unwrap_or(p).contains("l["));

    let mut xml = Reader::from_str(source);
    // Some files close an element that was never opened, or close two in the wrong order.
    xml.config_mut().allow_unmatched_ends = true;
    xml.config_mut().check_end_names = false;
    let bad = |e: quick_xml::Error| Error::Invalid(format!("the XML cannot be read: {e}"));
    let mut tei = Tei {
        out,
        open: Vec::new(),
        kind: Kind::Paragraph,
        inside: false,
        notes_open: 0,
        phrases: 0,
        papyrus: header.contains("type=\"dclp\"") || header.contains("type=\"ddb-filename\""),
        depth: 0,
        volume: None,
        page: None,
        path: Vec::new(),
        levels,
        lines,
        label: None,
        column: None,
        text: String::new(),
        halves: Vec::new(),
        start: None,
        joins: false,
        passages: 0,
        notes: Vec::new(),
    };
    loop {
        match xml.read_event().map_err(bad)? {
            Event::Start(tag) => {
                let name = tag.local_name();
                let within = tei.open.last().map_or(&b""[..], |o| o.name.as_slice());
                if name.as_ref() == b"teiHeader"
                    || SKIPPED.contains(&name.as_ref())
                    || (within == b"choice" && SECOND.contains(&name.as_ref()))
                    || (within == b"abbr" && name.as_ref() == b"expan")
                    || (name.as_ref() == b"div" && attribute(&tag, "type").as_deref() == Some("bibliography"))
                {
                    xml.read_to_end(tag.name()).map_err(bad)?;
                } else {
                    tei.start(&tag);
                }
            }
            Event::Empty(tag) => tei.empty(&tag),
            Event::End(tag) => tei.end(tag.local_name().as_ref()),
            Event::Text(text) => tei.push(&text.decode().map_err(|e| bad(e.into()))?),
            Event::CData(text) => tei.push(&text.decode().map_err(|e| bad(e.into()))?),
            Event::GeneralRef(entity) => {
                let name = entity.decode().map_err(|e| bad(e.into()))?;
                match entity.resolve_char_ref().map_err(bad)? {
                    Some(c) => tei.push(c.encode_utf8(&mut [0; 4])),
                    None => match quick_xml::escape::resolve_html5_entity(&name) {
                        Some(text) => tei.push(text),
                        None => tei.push(&format!("&{name};")),
                    },
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    tei.flush();
    Ok(())
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let value = tag.try_get_attribute(name).ok()??;
    Some(String::from_utf8_lossy(&value.value).trim().to_owned())
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn block(kind: Kind, text: String) -> Block {
    Block {
        kind,
        level: 0,
        part: Part::Main,
        volume: None,
        page: None,
        label: None,
        text,
        hemistichs: Vec::new(),
    }
}

/// A number as references use them, not an address or a title.
fn number(tag: &BytesStart<'_>) -> Option<String> {
    let n = attribute(tag, "n")?;
    (!n.is_empty() && n.chars().count() <= 16 && !n.contains([':', '/', ' '])).then_some(n)
}

/// `Stephanus` pages and their columns, such as 327a.
fn column(n: &str) -> bool {
    n.len() > 1
        && n.ends_with(|c| matches!(c, 'a'..='f'))
        && n[..n.len() - 1].bytes().all(|b| b.is_ascii_digit())
}

/// Volume and page out of `23`, `p.23`, `v.1.p.23`, `V1_23` or `23a`.
fn page(n: &str) -> Option<(Option<u32>, u32)> {
    if n.contains("://") {
        return None;
    }
    let numbers: Vec<u32> = n
        .split(|c: char| !c.is_ascii_digit())
        .filter(|d| !d.is_empty())
        .filter_map(|d| d.parse().ok())
        .collect();
    let volume = numbers
        .first()
        .copied()
        .filter(|_| numbers.len() > 1 && n.trim_start_matches("p.").starts_with(['v', 'V']));
    Some((volume, *numbers.last()?))
}

impl Tei<'_> {
    fn within(&self, name: &[u8]) -> bool {
        self.open.iter().any(|o| o.name == name)
    }

    fn start(&mut self, tag: &BytesStart<'_>) {
        let name = tag.local_name().as_ref().to_vec();
        let mut open = Open { name, kind: self.kind, numbered: false, mark: None, interrupted: None };
        self.inside |= open.name == b"text";
        self.phrases += usize::from(open.name == b"phr");
        if !self.inside {
            return self.open.push(open);
        }
        // The heading has the volume and its year side by side.
        if self.papyrus && open.name == b"date" {
            self.text.push(' ');
        }
        if open.name == b"note" {
            open.interrupted = Some((std::mem::take(&mut self.text), std::mem::take(&mut self.halves)));
            self.notes_open += 1;
        } else if PASSAGES.contains(&open.name.as_slice()) || self.is_title(&open.name) {
            self.passage(tag, &mut open);
        } else {
            let signs = self.signs(tag, &open.name);
            open.mark = signs.map(|signs| Mark { signs, from: self.text.len(), passage: self.passages });
        }
        self.open.push(open);
    }

    /// The name of a division, which the archive of Ethiopia writes as a label.
    fn is_title(&self, name: &[u8]) -> bool {
        name == b"label" && self.open.last().is_some_and(|o| o.name == b"div")
    }

    fn passage(&mut self, tag: &BytesStart<'_>, open: &mut Open) {
        // A stage direction in the middle of a line, and the paragraphs of a note.
        let line = self.open.last().is_some_and(|o| o.name == b"l" || o.name == b"p");
        if self.notes_open > 0 || (open.name == b"stage" && line) {
            return self.text.push(' ');
        }
        self.flush();
        self.kind = match open.name.as_slice() {
            b"head" | b"titlePart" | b"label" => Kind::Heading,
            b"l" => Kind::Verse,
            b"speaker" => Kind::Speaker,
            b"stage" => Kind::Stage,
            _ => Kind::Paragraph,
        };
        match open.name.as_slice() {
            b"l" => {
                if let Some(n) = number(tag).filter(|_| self.lines || self.levels == 0) {
                    let above = if self.levels == 0 { self.path.len() } else { self.levels - 1 };
                    let path = self.path.iter().take(above).map(String::as_str);
                    self.label = Some(path.chain([n.as_str()]).collect::<Vec<_>>().join("."));
                }
            }
            name if name.starts_with(b"div") => {
                let kind = attribute(tag, "type").unwrap_or_default();
                // The one division around everything is numbered with the address of the edition.
                if matches!(kind.as_str(), "edition" | "translation") {
                    return;
                }
                self.depth += 1;
                let card =
                    attribute(tag, "subtype").as_deref() == Some("card") && (self.lines || self.levels == 0);
                if let Some(n) = number(tag).filter(|_| !card) {
                    self.path.push(n);
                    open.numbered = true;
                    let known = if self.levels == 0 { self.path.len() } else { self.levels };
                    if !(self.lines && known == 1) {
                        self.label = Some(self.path[..self.path.len().min(known)].join("."));
                    }
                }
            }
            _ => {}
        }
    }

    /// Signs that print uses for what the file says with an element.
    fn signs(&self, tag: &BytesStart<'_>, name: &[u8]) -> Option<(&'static str, &'static str)> {
        match name {
            // Words the editor takes out or puts in.
            b"del" | b"surplus" => Some(("[", "]")),
            b"add" | b"supplied" => Some(("⟨", "⟩")),
            b"q" | b"quote" | b"said" => {
                let look = attribute(tag, "rend").unwrap_or_default();
                let special = ["blockquote", "merge", "italic", "smallcaps"].iter().any(|r| look.contains(r));
                let who = attribute(tag, "who").is_some();
                let kind = attribute(tag, "type").is_some_and(|t| t != "spoken" && t != "written");
                if who || kind || (special && !look.contains("double") && !look.contains("single")) {
                    return None;
                }
                let inner = self.open.iter().any(|o| o.mark.as_ref().is_some_and(|m| m.signs.0 == "“"));
                Some(if inner { ("‘", "’") } else { ("“", "”") })
            }
            _ => None,
        }
    }

    fn empty(&mut self, tag: &BytesStart<'_>) {
        if !self.inside {
            return;
        }
        let name = tag.local_name();
        let joins = attribute(tag, "break").as_deref() == Some("no");
        match name.as_ref() {
            b"pb" if self.notes_open == 0 => {
                // An edition with several counts names them; the one without a name is the print.
                let counts = attribute(tag, "ed").is_none_or(|ed| ed == "print");
                if let Some((volume, page)) = attribute(tag, "n").filter(|_| counts).and_then(|n| page(&n)) {
                    (self.volume, self.page) = (volume, Some(page));
                }
                self.joins |= joins;
            }
            b"lb" if self.papyrus && self.notes_open == 0 && self.kind != Kind::Heading => {
                // A word that goes on in the next line.
                if joins && !self.text.trim().is_empty() {
                    self.text.truncate(self.text.trim_end().len());
                    self.text.push('-');
                }
                self.flush();
                self.kind = Kind::Verse;
                let path = self.path.iter().cloned().chain(number(tag));
                self.label = Some(path.collect::<Vec<_>>().join(".")).filter(|l| !l.is_empty());
            }
            b"lb" | b"cb" | b"milestone" if joins => self.joins = true,
            b"lb" | b"cb" => self.push(" "),
            b"caesura" if self.kind == Kind::Verse && self.notes_open == 0 => self.half(),
            b"gap" => self.push(" […] "),
            b"milestone" if self.notes_open == 0 => {
                let unit = attribute(tag, "unit").unwrap_or_default();
                if unit == "para" && !self.text.trim().is_empty() && self.kind == Kind::Paragraph {
                    self.flush();
                    self.label = self.column.take();
                }
                // Section 327 of the file is page 327, so its columns are finer numbers.
                let finer =
                    |n: &String| column(n) && self.path.last().is_some_and(|l| *l == n[..n.len() - 1]);
                if let Some(n) = number(tag).filter(finer) {
                    let path = self.path[..self.path.len() - 1].iter().map(String::as_str);
                    let label = path.chain([n.as_str()]).collect::<Vec<_>>().join(".");
                    if self.text.trim().is_empty() && self.kind == Kind::Paragraph {
                        self.label = Some(label);
                    } else {
                        self.column = Some(label);
                    }
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &[u8]) {
        // An element left open is closed by the one around it.
        let Some(at) = self.open.iter().rposition(|o| o.name == name) else { return };
        while self.open.len() > at {
            let open = self.open.pop().expect("there is one at this place");
            self.close(open);
        }
    }

    fn close(&mut self, open: Open) {
        if open.name == b"phr" {
            self.phrases -= 1;
            self.push(" ");
        }
        if !self.inside {
            return;
        }
        let name = open.name.as_slice();
        if let Some((text, halves)) = open.interrupted {
            self.notes_open -= 1;
            let note = tidy(&std::mem::replace(&mut self.text, text));
            self.halves = halves;
            if !note.is_empty() {
                self.notes.push(Block {
                    part: Part::Editor,
                    volume: self.volume,
                    page: self.page,
                    ..block(Kind::Paragraph, note)
                });
            }
            return;
        }
        if let Some(mark) = open.mark {
            let quote = matches!(mark.signs.0, "“" | "‘");
            match mark.passage == self.passages {
                true => self.wrap(mark.from, mark.signs, quote),
                // The words began in an earlier passage. Quotations of that length are set apart instead.
                false if !quote => self.wrap(0, mark.signs, false),
                false => {}
            }
            return;
        }
        if name == b"seg" && self.kind == Kind::Verse && self.open.last().is_some_and(|o| o.name == b"l") {
            return self.half();
        }
        if name == b"cell" {
            self.text.push(' ');
        }
        if (PASSAGES.contains(&name) || self.is_title(name)) && self.notes_open == 0 {
            let line = self.open.last().is_some_and(|o| o.name == b"l" || o.name == b"p");
            if name == b"stage" && line {
                return self.text.push(' ');
            }
            self.flush();
            self.kind = open.kind;
            if name.starts_with(b"div") {
                (self.label, self.column) = (None, None);
                self.depth = self.depth.saturating_sub(1);
            }
            if open.numbered {
                self.path.pop();
            }
            if name == b"text" {
                self.inside = self.within(b"text");
            }
        } else if PASSAGES.contains(&name) {
            self.text.push(' ');
        }
    }

    fn half(&mut self) {
        // Signs that are still open stay in one piece.
        if self.open.iter().any(|o| o.mark.is_some()) {
            return self.text.push(' ');
        }
        let half = tidy(&std::mem::take(&mut self.text));
        self.halves.push(half);
    }

    /// Puts signs around the text from a place on, unless it has them already.
    fn wrap(&mut self, from: usize, signs: (&str, &str), quote: bool) {
        let from = if self.text.is_char_boundary(from) { from.min(self.text.len()) } else { 0 };
        let words = &self.text[from..];
        let (start, end) = (from + words.len() - words.trim_start().len(), from + words.trim_end().len());
        if start >= end {
            return;
        }
        let before = self.text[..start].chars().next_back();
        let first = self.text[start..].chars().next();
        let marked = |c: Option<char>| match quote {
            true => c.is_some_and(|c| matches!(c, '"' | '“' | '”' | '‘' | '«' | '„' | '\'')),
            false => c.is_some_and(|c| signs.0.starts_with(c) || (signs.0 == "⟨" && matches!(c, '<' | '〈'))),
        };
        if marked(before) || marked(first) {
            return;
        }
        self.text.insert_str(end, signs.1);
        self.text.insert_str(start, signs.0);
    }

    fn push(&mut self, text: &str) {
        if !self.inside {
            return;
        }
        // Coptic is written without spaces inside a phrase; the file has them around every word.
        let joined;
        let mut text = text;
        if self.phrases > 0 {
            joined = text.split_whitespace().collect::<String>();
            text = &joined;
            if text.is_empty() {
                return;
            }
        }
        if self.joins {
            // Only the space around the break goes, and only once a word follows.
            let rest = text.trim_start();
            if rest.is_empty() {
                return;
            }
            self.text.truncate(self.text.trim_end().len());
            self.joins = false;
            text = rest;
        }
        if self.start.is_none() && self.notes_open == 0 && !text.trim().is_empty() {
            self.start = Some((self.volume, self.page));
        }
        self.text.push_str(text);
    }

    fn flush(&mut self) {
        let open: Vec<_> =
            self.open.iter().filter_map(|o| o.mark.as_ref()).map(|m| (m.signs, m.from, m.passage)).collect();
        for (signs, from, passage) in open.into_iter().rev() {
            if !matches!(signs.0, "“" | "‘") {
                self.wrap(if passage == self.passages { from } else { 0 }, signs, false);
            }
        }
        self.joins = false;
        let rest = tidy(&std::mem::take(&mut self.text));
        let mut halves = std::mem::take(&mut self.halves);
        if !halves.is_empty() && !rest.is_empty() {
            halves.push(rest.clone());
        }
        halves.retain(|h| !h.is_empty());
        let text = if halves.is_empty() { rest } else { halves.join(HEMISTICH_GAP) };
        let start = self.start.take();
        if !text.is_empty() {
            let heading = self.kind == Kind::Heading;
            let level = if heading { self.depth.max(1) } else { 0 };
            let hemistichs = if halves.len() > 1 { halves } else { Vec::new() };
            let plain = matches!(self.kind, Kind::Paragraph | Kind::Verse);
            let label = if plain { self.label.take() } else { None };
            let (volume, page) = start.unwrap_or_default();
            self.out.push(Block { level, volume, page, label, hemistichs, ..block(self.kind, text) });
            self.passages += 1;
        }
        self.out.append(&mut self.notes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(source: &str) -> Vec<(Kind, Option<String>, String)> {
        let mut out = Vec::new();
        read(source, &mut out).unwrap();
        out.into_iter().map(|b| (b.kind, b.label, b.text)).collect()
    }

    fn passage(kind: Kind, label: &str, text: &str) -> (Kind, Option<String>, String) {
        (kind, (!label.is_empty()).then(|| label.to_owned()), text.to_owned())
    }

    #[test]
    fn numbers_books_chapters_and_lines() {
        let prose = r##"<TEI><teiHeader><title>no</title><cRefPattern n="chapter" matchPattern="(\w+).(\w+)"
            replacementPattern="#xpath(/tei:TEI/tei:text/tei:body/tei:div/tei:div[@n='$1']/tei:div[@n='$2'])"/></teiHeader>
            <text><body><div type="edition" n="urn:cts:x"><div type="textpart" n="1"><head>One</head>
            <div type="textpart" n="1"><p>First <note><p>an aside</p></note>part<lb/>and <pb n="v.2.p.8"/>more &amp; &#946; &mdash;</p>
            <p>again</p></div></div></div></body></text></TEI>"##;
        assert_eq!(
            seen(prose),
            [
                passage(Kind::Heading, "", "One"),
                passage(Kind::Paragraph, "1.1", "First part and more & β —"),
                passage(Kind::Paragraph, "", "an aside"),
                passage(Kind::Paragraph, "", "again"),
            ]
        );
        let verse = r##"<TEI><teiHeader><cRefPattern matchPattern="(\w+).(\w+)"
            replacementPattern="#xpath(/tei:TEI/tei:text/tei:body/tei:div/tei:div[@n='$1']//tei:l[@n='$2'])"/></teiHeader>
            <text><body><div type="edition"><div n="3" type="textpart" subtype="book"><div subtype="card" n="1" type="textpart">
            <sp><speaker>Helen</speaker><l n="1">right<caesura/>left</l><l n="2">next</l></sp></div></div></div></body></text></TEI>"##;
        assert_eq!(
            seen(verse),
            [
                passage(Kind::Speaker, "", "Helen"),
                passage(Kind::Verse, "3.1", &format!("right{HEMISTICH_GAP}left")),
                passage(Kind::Verse, "3.2", "next"),
            ]
        );
    }

    #[test]
    fn writes_the_signs_of_print() {
        let text = |body: &str| seen(&format!("<TEI><text><body>{body}</body></text></TEI>"));
        let one = |body: &str| text(body)[0].2.clone();
        assert_eq!(one("<p>he said <q>go <q>now</q></q>, then</p>"), "he said “go ‘now’”, then");
        assert_eq!(one("<p>he said <quote>\"go\"</quote></p>"), "he said \"go\"");
        assert_eq!(one("<p>a<del>b</del> <add> c </add> [<surplus>d</surplus>]</p>"), "a[b] ⟨c⟩ [d]");
        assert_eq!(one("<p>πρῶτος ἐτόλ<pb n=\"284\" break=\"no\"/> μησε</p>"), "πρῶτος ἐτόλμησε");
        assert_eq!(one("<p><choice><sic>x</sic><corr>y</corr></choice> <sic>z</sic> <abbr>L.<expan>Lucius</expan></abbr></p>"), "y z L.");
        let lines = text("<del><l>one</l><l>two</l></del><l>three</l>");
        let lines: Vec<_> = lines.iter().map(|l| l.2.as_str()).collect();
        assert_eq!(lines, ["[one]", "[two]", "three"]);
        assert_eq!(text("<quote><l>one</l></quote><p>two</p>").len(), 2);
    }

    #[test]
    fn keeps_the_lines_of_a_papyrus() {
        let sheet = r#"<TEI><teiHeader><idno type="dclp">1</idno></teiHeader><text><body><head><title>P.Ryl. 1 44</title><date>1911</date></head>
            <div type="edition"><div type="textpart" n="i"><ab><lb n="1"/>μῆνιν <supplied>ἄει<lb n="2" break="no"/>δε</supplied> θεά</ab></div></div></body></text></TEI>"#;
        assert_eq!(
            seen(sheet),
            [
                passage(Kind::Heading, "", "P.Ryl. 1 44 1911"),
                passage(Kind::Verse, "i.1", "μῆνιν ⟨ἄει-⟩"),
                passage(Kind::Verse, "i.2", "⟨δε⟩ θεά"),
            ]
        );
    }

    #[test]
    fn reads_page_numbers() {
        assert_eq!(page("23"), Some((None, 23)));
        assert_eq!(page("p.182"), Some((None, 182)));
        assert_eq!(page("v.10.p.467"), Some((Some(10), 467)));
        assert_eq!(page("V1_23"), Some((Some(1), 23)));
        assert_eq!(page("9r"), Some((None, 9)));
        assert_eq!(page("https://x.org/1"), None);
    }

    #[test]
    fn keeps_the_columns_of_stephanus() {
        let source = r##"<TEI><teiHeader/><text><body><div type="edition"><div n="1"><div n="327"><p><milestone unit="section" n="327a"/>
            one <milestone unit="section" n="327b"/> two <milestone unit="section" n="327c"/> <milestone unit="para"/>three</p></div></div></div></body></text></TEI>"##;
        assert_eq!(
            seen(source),
            [passage(Kind::Paragraph, "1.327a", "one two"), passage(Kind::Paragraph, "1.327c", "three")]
        );
    }
}
