//! Citations, in the styles that scholars are asked for and for reference managers.
//!
//! Names are cited as the catalog has them. They are not turned around, as ancient authors have no
//! family name to sort by.

use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::catalog::Names;
use crate::{Block, Edition, Error, Result, Source, Work};

const HOME: &str = "Open World Repo";
const ADDRESS: &str = "https://openworldrepo.com";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Apa,
    Chicago,
    Mla,
    Isnad,
    Bibtex,
    Ris,
}

impl Style {
    pub const ALL: [Style; 6] =
        [Style::Apa, Style::Chicago, Style::Mla, Style::Isnad, Style::Bibtex, Style::Ris];

    pub fn name(self) -> &'static str {
        match self {
            Style::Apa => "APA",
            Style::Chicago => "Chicago",
            Style::Mla => "MLA",
            Style::Isnad => "İSNAD",
            Style::Bibtex => "BibTeX",
            Style::Ris => "RIS",
        }
    }

    /// For programs such as Zotero, not for readers.
    pub fn is_data(self) -> bool {
        matches!(self, Style::Bibtex | Style::Ris)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Style::Bibtex => "bib",
            Style::Ris => "ris",
            _ => "txt",
        }
    }
}

impl FromStr for Style {
    type Err = Error;

    fn from_str(name: &str) -> Result<Style> {
        match name.to_lowercase().as_str() {
            "apa" => Ok(Style::Apa),
            "chicago" => Ok(Style::Chicago),
            "mla" => Ok(Style::Mla),
            "isnad" | "i̇snad" | "ısnad" => Ok(Style::Isnad),
            "bibtex" | "bib" => Ok(Style::Bibtex),
            "ris" => Ok(Style::Ris),
            _ => Err(Error::Invalid(format!(
                "unknown style \"{name}\"; use apa, chicago, mla, isnad, bibtex or ris"
            ))),
        }
    }
}

/// A place in a text: volume and page as printed, or the numbers that all editions share, such as
/// book and line `1.23`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    pub volume: Option<u32>,
    pub page: Option<u32>,
    pub label: Option<String>,
}

impl Spot {
    pub fn is_empty(&self) -> bool {
        self.page.is_none() && self.label.is_none()
    }
}

impl From<&Block> for Spot {
    fn from(block: &Block) -> Spot {
        Spot { volume: block.volume, page: block.page, label: block.label.clone() }
    }
}

/// `23`, or `1/23` for a page of a volume.
impl FromStr for Spot {
    type Err = Error;

    fn from_str(text: &str) -> Result<Spot> {
        let number = |part: &str| part.trim().parse().ok();
        let read = match text.split_once(['/', ':']) {
            Some((volume, page)) => number(volume).zip(number(page)).map(|(v, p)| (Some(v), p)),
            None => number(text).map(|p| (None, p)),
        };
        let (volume, page) =
            read.ok_or_else(|| Error::Invalid(format!("\"{text}\" is not a page; write 23 or 1/23")))?;
        Ok(Spot { volume, page: Some(page), label: None })
    }
}

/// The day on which a text was read, as `2026-12-28`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub year: i32,
    /// From 1 to 12.
    pub month: u8,
    pub day: u8,
}

impl Day {
    /// Today, by Universal Time.
    pub fn today() -> Day {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Day::from_days((seconds / 86_400) as i64)
    }

    /// From days since 1970, after Howard Hinnant's `civil_from_days`.
    fn from_days(days: i64) -> Day {
        let days = days + 719_468;
        let era = days.div_euclid(146_097);
        let of_era = days.rem_euclid(146_097);
        let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let shifted = (5 * of_year + 2) / 153;
        let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
        Day {
            year: (year + era * 400 + i64::from(month <= 2)) as i32,
            month: month as u8,
            day: (of_year - (153 * shifted + 2) / 5 + 1) as u8,
        }
    }

    fn in_words(self, months: [&str; 12]) -> &str {
        months[usize::from(self.month - 1)]
    }
}

impl FromStr for Day {
    type Err = Error;

    fn from_str(text: &str) -> Result<Day> {
        let mut parts = text.split('-').map(|p| p.parse::<i32>().ok());
        let mut next = || parts.next().flatten();
        match (next(), next(), next()) {
            (Some(year), Some(month @ 1..=12), Some(day @ 1..=31)) => {
                Ok(Day { year, month: month as u8, day: day as u8 })
            }
            _ => Err(Error::Invalid(format!("\"{text}\" is not a day; write 2026-12-28"))),
        }
    }
}

const ENGLISH: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const SHORT: [&str; 12] =
    ["Jan.", "Feb.", "Mar.", "Apr.", "May", "June", "July", "Aug.", "Sept.", "Oct.", "Nov.", "Dec."];
const TURKISH: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım",
    "Aralık",
];

/// A line of a citation. The title is apart because it is set in italics.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Line {
    pub before: String,
    pub title: String,
    pub after: String,
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}{}", self.before, self.title, self.after)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Citation {
    /// For the text or a footnote, with the place. Empty for BibTeX and RIS.
    pub note: Line,
    /// For the bibliography, or the whole record for BibTeX and RIS.
    pub entry: Line,
}

/// What is cited, and in which language its names are given.
#[derive(Clone, Copy)]
pub struct Cited<'a> {
    pub work: &'a Work,
    pub edition: &'a Edition,
    pub source: Option<&'a Source>,
    /// `tr` for names as they are written in Turkish, `original` for the title in its own language.
    /// Names that are not known in it are given as the catalog has them.
    pub names: &'a str,
}

impl Cited<'_> {
    pub fn cite(&self, style: Style, spot: &Spot, read: Day) -> Citation {
        match style {
            Style::Apa => self.apa(spot),
            Style::Chicago => self.chicago(spot, read),
            Style::Mla => self.mla(spot, read),
            Style::Isnad => self.isnad(spot, read),
            Style::Bibtex => self.data(self.bibtex(read)),
            Style::Ris => self.data(self.ris(read)),
        }
    }

    fn data(&self, record: String) -> Citation {
        Citation { note: Line::default(), entry: Line { before: record, ..Line::default() } }
    }

    fn name(&self, names: &Names, language: &str) -> String {
        let language = if language == "original" { self.work.original_language.as_str() } else { language };
        let name = names.get(language).or_else(|| names.get("canonical"));
        name.map(|n| n.trim().to_owned()).unwrap_or_default()
    }

    fn title(&self, language: &str) -> String {
        self.name(&self.work.title, language)
    }

    fn author(&self, language: &str) -> String {
        if self.work.has_author() {
            self.name(&self.work.author, language)
        } else {
            String::new()
        }
    }

    /// The print behind the text: editor or translator, publisher and year.
    fn imprint(&self, turkish: bool, year: bool) -> Option<String> {
        let edition = self.edition;
        let translated = edition.language != self.work.original_language && edition.language != "mul";
        let role = match (translated, turkish) {
            (true, false) => "translated by ",
            (false, false) => "edited by ",
            (true, true) => "çev. ",
            (false, true) => "ed. ",
        };
        let editor = edition.editor.as_ref().map(|e| format!("{role}{}", e.replace("; ", ", ")));
        let year = edition.publication_year.clone().filter(|_| year);
        let parts: Vec<String> = [editor, edition.publisher.clone(), year]
            .into_iter()
            .flatten()
            .map(|p| p.trim_matches([' ', ',', ';', ':', '/', '.']).to_owned())
            .filter(|p| !p.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    /// The same as a sentence of its own.
    fn printed(&self, turkish: bool) -> String {
        let print = self.imprint(turkish, true).unwrap_or_default();
        let mut letters = print.chars();
        let first = letters.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        led(&ended(&(first + letters.as_str())), " ")
    }

    /// The digital text itself: its permanent ID, `owr-000001.grc.1`. Catalogs before 0.0.5 have none, and
    /// their texts go by the name that the archive gives them: `Perseus Digital Library 7d430e7, tlg0012.tlg001.perseus-grc2`.
    fn text(&self) -> String {
        if let Some(id) = &self.edition.id {
            return id.clone();
        }
        // "SARIT: Search and Retrieval of Indic Texts" is known by its short name.
        let name = self.source.map_or(self.edition.source_id.as_str(), |s| s.name.as_str());
        let mut text = name.split(':').next().unwrap_or(name).to_owned();
        for (gap, part) in [(" ", &self.edition.upstream_version), (", ", &self.edition.upstream_id)] {
            if let Some(part) = part {
                text += gap;
                text += part;
            }
        }
        text
    }

    pub fn url(&self) -> String {
        format!("{ADDRESS}/{}", self.edition.id.as_ref().unwrap_or(&self.work.id))
    }

    fn apa(&self, spot: &Spot) -> Citation {
        let (author, title) = (self.author(self.names), self.title(self.names));
        // Turkish writers use the style with their own short forms.
        let (undated, volume, page) =
            if self.names == "tr" { ("t.y.", "C.", "s.") } else { ("n.d.", "Vol.", "p.") };
        let undated = self.edition.publication_year.as_deref().unwrap_or(undated);
        let place = match spot {
            Spot { volume: Some(v), page: Some(p), .. } => format!(", {volume} {v}, {page} {p}"),
            Spot { page: Some(p), .. } => format!(", {page} {p}"),
            _ => labelled(spot),
        };
        let print = self.imprint(self.names == "tr", false).map(|i| format!(" ({i})")).unwrap_or_default();
        let rest = format!("{print} [{}]. {}. {}", self.text(), HOME, self.url());
        if author.is_empty() {
            return Citation {
                note: line("(", &title, format!(", {undated}{place})")),
                entry: line("", &title, format!(". ({undated}).{rest}")),
            };
        }
        Citation {
            note: line(&format!("({author}, {undated}{place})"), "", ""),
            entry: line(&format!("{} ({undated}). ", ended(&author)), &title, rest),
        }
    }

    fn chicago(&self, spot: &Spot, read: Day) -> Citation {
        let (author, title) = (self.author(self.names), self.title(self.names));
        let place = match spot {
            Spot { volume: Some(volume), page: Some(page), .. } => format!(", {volume}:{page}"),
            Spot { page: Some(page), .. } => format!(", {page}"),
            _ => labelled(spot),
        };
        let print = self.printed(false);
        let accessed = format!("Accessed {} {}, {}", read.in_words(ENGLISH), read.day, read.year);
        let (site, url) = (HOME, self.url());
        Citation {
            note: line(&led(&author, ", "), &title, format!("{place}, {site}, {url}.")),
            entry: line(
                &led(&ended(&author), " "),
                &title,
                format!(". {print}{}. {site}. {accessed}. {url}.", self.text()),
            ),
        }
    }

    fn mla(&self, spot: &Spot, read: Day) -> Citation {
        let (author, title) = (self.author(self.names), self.title(self.names));
        let place = match spot {
            Spot { volume: Some(volume), page: Some(page), .. } => format!(" {volume}: {page}"),
            Spot { page: Some(page), .. } => format!(" {page}"),
            _ => spot.label.as_ref().map(|l| format!(" {l}")).unwrap_or_default(),
        };
        let print = self.printed(false);
        let accessed = format!("Accessed {} {} {}", read.day, read.in_words(SHORT), read.year);
        Citation {
            note: match author.as_str() {
                "" => line("(", &title, format!("{place})")),
                _ => line(&format!("({author}{place})"), "", ""),
            },
            entry: line(
                &led(&ended(&author), " "),
                &title,
                format!(". {print}{}. {}, {}. {accessed}.", self.text(), HOME, self.url()),
            ),
        }
    }

    /// The Turkish style for theology, so names, words and months are Turkish.
    fn isnad(&self, spot: &Spot, read: Day) -> Citation {
        let (author, title) = (self.author("tr"), self.title("tr"));
        let place = match spot {
            Spot { volume: Some(volume), page: Some(page), .. } => format!(", {volume}/{page}"),
            Spot { page: Some(page), .. } => format!(", {page}"),
            _ => labelled(spot),
        };
        let print = self.printed(true);
        let read = format!("Erişim {} {} {}", read.day, read.in_words(TURKISH), read.year);
        Citation {
            note: line(&led(&author, ", "), &title, format!("{place}.")),
            entry: line(
                &led(&ended(&author), " "),
                &title,
                format!(". {print}{}. {}. {read}. {}", self.text(), HOME, self.url()),
            ),
        }
    }

    fn bibtex(&self, read: Day) -> String {
        let clean = |text: &str| {
            let mut out = String::new();
            for c in text.chars() {
                match c {
                    '&' | '%' | '$' | '#' | '_' => out.extend(['\\', c]),
                    '{' | '}' | '\\' => {}
                    _ => out.push(c),
                }
            }
            out
        };
        let key: String = self
            .edition
            .id
            .as_ref()
            .unwrap_or(&self.work.id)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let author = self.author(self.names);
        let mut fields = Vec::new();
        if !author.is_empty() {
            fields.push(("author", format!("{{{}}}", clean(&author))));
        }
        fields.push(("title", format!("{{{}}}", clean(&self.title(self.names)))));
        let edition = self.edition;
        let translated = edition.language != self.work.original_language && edition.language != "mul";
        let role = if translated { "translator" } else { "editor" };
        // Each name in braces, or a comma in it would turn it around.
        let people =
            |e: &String| e.split("; ").map(|p| format!("{{{}}}", clean(p))).collect::<Vec<_>>().join(" and ");
        fields.extend(edition.editor.as_ref().map(|e| (role, people(e))));
        fields.extend(edition.publisher.as_ref().map(|p| ("publisher", clean(p))));
        fields.extend(edition.publication_year.as_ref().map(|y| ("year", clean(y))));
        fields.push(("howpublished", format!("{}, {}", HOME, clean(&self.text()))));
        fields.push(("language", self.edition.language.clone()));
        fields.push(("url", self.url()));
        fields.push(("urldate", format!("{}-{:02}-{:02}", read.year, read.month, read.day)));
        let fields: Vec<String> =
            fields.iter().map(|(name, value)| format!("  {name} = {{{value}}}")).collect();
        format!("@book{{{key},\n{}\n}}\n", fields.join(",\n"))
    }

    fn ris(&self, read: Day) -> String {
        let author = self.author(self.names);
        let mut lines = vec![("TY", "BOOK".to_owned())];
        if !author.is_empty() {
            // Without a comma the whole of it is taken for one name.
            lines.push(("AU", author.replace(',', "")));
        }
        lines.push(("TI", self.title(self.names)));
        let edition = self.edition;
        let translated = edition.language != self.work.original_language && edition.language != "mul";
        for name in edition.editor.iter().flat_map(|e| e.split("; ")) {
            lines.push((if translated { "A4" } else { "ED" }, name.replace(',', "")));
        }
        lines.extend(edition.publisher.clone().map(|p| ("PB", p)));
        lines.extend(edition.publication_year.clone().map(|y| ("PY", y)));
        lines.push(("N1", self.text()));
        lines.push(("LA", self.edition.language.clone()));
        lines.push(("DB", HOME.to_owned()));
        lines.push(("AN", self.edition.id.as_ref().unwrap_or(&self.work.id).clone()));
        lines.push(("UR", self.url()));
        lines.push(("Y2", format!("{}/{:02}/{:02}", read.year, read.month, read.day)));
        lines.push(("ER", String::new()));
        lines.iter().map(|(tag, value)| format!("{tag}  - {value}\r\n")).collect()
    }
}

fn line(before: &str, title: &str, after: impl Into<String>) -> Line {
    Line { before: before.to_owned(), title: title.to_owned(), after: after.into() }
}

/// The text with what follows it, unless there is no text.
fn led(text: &str, gap: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("{text}{gap}")
    }
}

/// The text with a full stop, unless it has one.
fn ended(text: &str) -> String {
    if text.is_empty() || text.ends_with('.') {
        text.to_owned()
    } else {
        format!("{text}.")
    }
}

/// `, 1.23` for a place that has numbers.
fn labelled(spot: &Spot) -> String {
    spot.label.as_ref().map(|l| format!(", {l}")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;

    #[test]
    fn days_are_counted_as_the_calendar_does() {
        for (days, text) in [(0, "1970-01-01"), (11_016, "2000-02-29"), (20_815, "2026-12-28")] {
            assert_eq!(Day::from_days(days), text.parse().unwrap());
        }
        assert!("2026-13-01".parse::<Day>().is_err());
    }

    #[test]
    fn a_place_is_cited_in_every_style() {
        let library = Library::open(std::env::temp_dir().join("owrep-cite")).unwrap();
        let work = library.work("1").unwrap();
        let source = library.source("perseus");
        let cited = Cited { work, edition: &work.sources[1], source, names: "en" };
        let day = "2026-12-28".parse().unwrap();
        let line = Spot { label: Some("1.23".into()), ..Spot::default() };
        let note = |style| cited.cite(style, &line, day).note.to_string();
        let entry = |style| cited.cite(style, &line, day).entry.to_string();
        assert_eq!(note(Style::Apa), "(Homer, 1924-1925, 1.23)");
        assert_eq!(
            entry(Style::Apa),
            "Homer. (1924-1925). Iliad (translated by Augustus Taber Murray, William Heinemann, Ltd) [owr-000001.en.1]. \
             Open World Repo. https://openworldrepo.com/owr-000001.en.1"
        );
        assert_eq!(
            note(Style::Chicago),
            "Homer, Iliad, 1.23, Open World Repo, https://openworldrepo.com/owr-000001.en.1."
        );
        assert_eq!(note(Style::Mla), "(Homer 1.23)");
        assert_eq!(note(Style::Isnad), "Homeros, İlyada, 1.23.");
        assert!(entry(Style::Isnad).starts_with("Homeros. İlyada. Çev. Augustus Taber Murray, "));
        assert!(entry(Style::Isnad).contains("Erişim 28 Aralık 2026."));
        assert!(entry(Style::Mla).ends_with("Accessed 28 Dec. 2026."));
        let bib = entry(Style::Bibtex);
        assert!(bib.contains("translator = {{Augustus Taber Murray}}"), "{bib}");
        assert_eq!(bib.matches('{').count(), bib.matches('}').count());
        assert!(entry(Style::Ris).contains("A4  - Augustus Taber Murray\r\n"));
        let own = Cited { names: "original", edition: &work.sources[0], ..cited };
        assert_eq!(own.cite(Style::Mla, &line, day).entry.title, "Ἰλιάς");
        let page = "1/23".parse().unwrap();
        assert_eq!(own.cite(Style::Isnad, &page, day).note.to_string(), "Homeros, İlyada, 1/23.");
    }

    #[test]
    fn every_edition_of_the_catalog_can_be_cited() {
        let library = Library::open(std::env::temp_dir().join("owrep-cite")).unwrap();
        for work in library.works() {
            for edition in &work.sources {
                for names in ["en", "tr", "original"] {
                    let cited = Cited { work, edition, source: library.source(&edition.source_id), names };
                    for style in Style::ALL {
                        let Citation { note, entry } = cited.cite(style, &Spot::default(), Day::today());
                        let around = format!("{}|{}", entry.before, entry.after);
                        assert!(around.contains("https://"), "{}: {entry}", work.id);
                        for bad in ["..", ". .", ", ,", "()", "  ("] {
                            assert!(
                                style.is_data() || !around.contains(bad),
                                "{}: {bad} in {entry}",
                                work.id
                            );
                        }
                        assert!(style.is_data() || note.to_string().len() > 3, "{}", work.id);
                    }
                }
            }
        }
    }
}
