use std::cmp::Reverse;
use std::str::FromStr;

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::{Error, Work};

/// Limits and orders a search. Empty fields do not limit. `category`, `region`, `language`
/// and `source` take several values with commas between them; one of them is enough.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub category: Option<String>,
    pub language: Option<String>,
    pub author: Option<String>,
    /// ID of an archive.
    pub source: Option<String>,
    pub title: Option<String>,
    /// Words of the printed edition a text follows: publisher, editor, place or year.
    pub imprint: Option<String>,
    pub region: Option<String>,
    /// Centuries of the author. Works without a known century are left out.
    pub century: Option<Centuries>,
    /// Only works with a text on this computer.
    pub saved: bool,
    pub sort: Sort,
}

/// The order of the works found. Works without a known century come last.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    /// Best match first; without a query, the order of the catalog.
    #[default]
    Relevance,
    Oldest,
    Newest,
    Title,
    Author,
    Longest,
}

impl Sort {
    pub const NAMES: [(&'static str, Sort); 6] = [
        ("relevance", Sort::Relevance),
        ("oldest", Sort::Oldest),
        ("newest", Sort::Newest),
        ("title", Sort::Title),
        ("author", Sort::Author),
        ("longest", Sort::Longest),
    ];
}

impl FromStr for Sort {
    type Err = Error;

    fn from_str(text: &str) -> Result<Sort, Error> {
        Sort::NAMES.iter().find(|(name, _)| *name == text).map(|(_, sort)| *sort).ok_or_else(|| {
            let known = Sort::NAMES.map(|(name, _)| name).join(", ");
            Error::Invalid(format!("cannot sort by \"{text}\"; there are: {known}"))
        })
    }
}

/// A span of centuries with both ends in it. Those before the Common Era are negative. `None`
/// leaves an end open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Centuries {
    pub from: Option<i32>,
    pub to: Option<i32>,
}

impl Centuries {
    fn hold(&self, century: Option<i32>) -> bool {
        century.is_some_and(|c| self.from.is_none_or(|from| from <= c) && self.to.is_none_or(|to| c <= to))
    }
}

/// `-4` for the 4th century BCE, `2` for the 2nd CE, `-5..-3`, `4..` or `..-1`.
impl FromStr for Centuries {
    type Err = Error;

    fn from_str(text: &str) -> Result<Centuries, Error> {
        let wrong = || {
            Error::Invalid(format!(
                "\"{text}\" is not a century; write -4 for the 4th BCE, 2, -5..-3, 4.. or ..-1"
            ))
        };
        let plain: String =
            text.chars().map(|c| if matches!(c, '–' | '−') { '-' } else { digit(c) }).collect();
        let century = |part: &str| match part.trim() {
            "" => Ok(None),
            part => part.parse::<i8>().ok().filter(|c| *c != 0).map(|c| Some(i32::from(c))).ok_or_else(wrong),
        };
        let span = match plain.split_once("..") {
            Some((from, to)) => Centuries { from: century(from)?, to: century(to)? },
            None => Centuries { from: century(&plain)?, to: century(&plain)? },
        };
        match (span.from, span.to) {
            (None, None) => Err(wrong()),
            (Some(from), Some(to)) if from > to => Err(wrong()),
            _ => Ok(span),
        }
    }
}

/// A word in search form, and for Latin letters what all spellings of it have in common.
struct Word {
    exact: String,
    loose: Option<String>,
}

impl Word {
    /// 2 if the word is the term, 1 if it starts with it, 0 if only another spelling does.
    fn fits(&self, term: &Word) -> Option<u32> {
        if self.exact.starts_with(&term.exact) {
            return Some(1 + u32::from(self.exact == term.exact));
        }
        let (own, other) = (self.loose.as_ref()?, term.loose.as_ref()?);
        (other.len() >= 4 && own.starts_with(other.as_str())).then_some(0)
    }
}

/// Makes Sokrates and Socrates one, or Aeschylus and Aiskhylos, Mahābhārata and Mahabarata: names in
/// Latin letters follow the habits of Latin, English, Turkish and scholarly transcription.
fn loose(word: &str) -> Option<String> {
    if !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let pairs = [
        ("kh", "h"),
        ("ch", "h"),
        ("ph", "f"),
        ("th", "t"),
        ("rh", "r"),
        ("bh", "b"),
        ("dh", "d"),
        ("gh", "g"),
        ("sh", "s"),
        ("ks", "x"),
        ("ae", "e"),
        ("ai", "e"),
        ("oe", "e"),
        ("oi", "e"),
        ("ou", "u"),
        ("ei", "i"),
    ];
    let plain = pairs.iter().fold(word.to_owned(), |word, (two, one)| word.replace(two, one));
    let mut out = String::with_capacity(plain.len());
    for c in plain.chars() {
        let c = match c {
            'c' | 'q' => 'k',
            'y' | 'j' => 'i',
            'w' | 'u' => 'v',
            c => c,
        };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    // Greek names end in -os and -on, Latin ones in -us and -um.
    for (greek, latin) in [("os", "vs"), ("on", "vm")] {
        if let Some(stem) = out.strip_suffix(greek).filter(|stem| stem.len() >= 4) {
            out = format!("{stem}{latin}");
        }
    }
    Some(out)
}

/// What a work is found by, in search form. Made once for the whole catalog.
pub(crate) struct Keys {
    title: Vec<Word>,
    author: Vec<Word>,
    /// IDs of the work and its editions.
    ids: Vec<String>,
    imprint: Vec<Word>,
    /// Every name with a space on both ends, to find a phrase in.
    names: Vec<String>,
}

impl Keys {
    pub(crate) fn new(work: &Work) -> Keys {
        let titles = || work.title.values().chain(&work.aliases).map(String::as_str);
        let authors = || work.author.values().map(String::as_str);
        let ids = work.sources.iter().filter_map(|e| e.upstream_id.as_deref());
        let notes = work.sources.iter().flat_map(|e| {
            let note = e.extra.get("edition_note").and_then(serde_json::Value::as_str);
            let print = [&e.editor, &e.publisher, &e.publication_year].map(Option::as_deref);
            print.into_iter().chain([note]).flatten()
        });
        Keys {
            title: spelled(titles()),
            author: spelled(authors()),
            ids: words([work.slug.as_str(), work.id.as_str()].into_iter().chain(ids)),
            imprint: spelled(notes),
            names: titles().chain(authors()).map(|name| format!(" {} ", fold(name))).collect(),
        }
    }
}

/// A question as people write it: words, `"exact phrases"` and `-words` that must not be there.
struct Query {
    terms: Vec<Word>,
    phrases: Vec<String>,
    without: Vec<String>,
}

impl Query {
    fn new(text: &str) -> Query {
        let mut query = Query { terms: Vec::new(), phrases: Vec::new(), without: Vec::new() };
        for (i, part) in text.split(['"', '“', '”', '«', '»']).enumerate() {
            if i % 2 == 1 {
                let phrase = fold(part);
                if !phrase.is_empty() {
                    query.phrases.push(format!(" {phrase} "));
                }
                continue;
            }
            for word in part.split_whitespace() {
                match word.strip_prefix('-').filter(|rest| rest.starts_with(char::is_alphanumeric)) {
                    Some(rest) => query.without.extend(fold(rest).split_whitespace().map(str::to_owned)),
                    None => query.terms.extend(spelled(std::iter::once(word))),
                }
            }
        }
        query
    }

    /// `None` if the work does not match. Words of the title weigh most, then those of the author.
    fn score(&self, keys: &Keys) -> Option<u32> {
        if self.without.iter().any(|out| keys.title.iter().chain(&keys.author).any(|w| w.exact == *out))
            || !self.phrases.iter().all(|p| keys.names.iter().any(|name| name.contains(p.as_str())))
        {
            return None;
        }
        let best = |words: &[Word], term: &Word, weight: u32| {
            words.iter().filter_map(|w| w.fits(term)).max().map(|f| weight + f)
        };
        self.terms.iter().try_fold(0, |sum, term| {
            // A short number is not looked for inside the IDs: too many hold it.
            let text = &term.exact;
            let short = text.len() < 4 && text.bytes().all(|b| b.is_ascii_digit());
            let id = keys.ids.iter().any(|id| if short { id == text } else { id.starts_with(text.as_str()) });
            let found = best(&keys.title, term, 4).max(best(&keys.author, term, 2)).max(id.then_some(0));
            found.map(|s| sum + s)
        })
    }
}

/// Whether every word of the text is the start of one of the words.
fn starts(text: &Option<String>, words: &[Word]) -> bool {
    text.as_ref().is_none_or(|t| {
        spelled(std::iter::once(t.as_str())).iter().all(|term| words.iter().any(|w| w.fits(term).is_some()))
    })
}

fn one_of(list: &Option<String>, fits: impl Fn(&str) -> bool) -> bool {
    list.as_ref().is_none_or(|l| l.split(',').any(|value| fits(value.trim())))
}

impl Filter {
    fn accepts(&self, work: &Work, keys: &Keys, saved: &impl Fn(&Work) -> bool) -> bool {
        one_of(&self.category, |c| c == work.category)
            && one_of(&self.language, |l| work.languages.iter().any(|own| own == l))
            && one_of(&self.region, |r| r == work.region)
            && one_of(&self.source, |s| work.sources.iter().any(|e| e.source_id == s))
            && self.century.is_none_or(|centuries| centuries.hold(work.author_century))
            && starts(&self.author, &keys.author)
            && starts(&self.title, &keys.title)
            && starts(&self.imprint, &keys.imprint)
            && (!self.saved || saved(work))
    }
}

/// Reduces text to its search form: lower case, no diacritics or accents in any script, one form
/// of sigma, unified Arabic letter variants, no leading Arabic article, punctuation as spaces.
/// For matching only, never for display.
pub fn fold(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.nfkd() {
        match c {
            // The vowel signs of Indian scripts are letters of their own.
            '\u{900}'..='\u{dff}' if is_combining_mark(c) => plain.push(c),
            c if is_combining_mark(c) => {}
            'ـ' | '\'' | '’' | '‘' | '`' | 'ʿ' | 'ʾ' | 'ʼ' => {}
            'ٱ' => plain.push('ا'),
            'ى' | 'ی' => plain.push('ي'),
            'ة' => plain.push('ه'),
            'ک' | 'گ' | 'ڭ' => plain.push('ك'),
            'ı' => plain.push('i'),
            'ς' | 'ϲ' => plain.push('σ'),
            'æ' | 'Æ' => plain.push_str("ae"),
            'œ' | 'Œ' => plain.push_str("oe"),
            '۰'..='۹' | '٠'..='٩' => plain.push(digit(c)),
            c if c.is_alphanumeric() => plain.extend(c.to_lowercase().filter(|c| !is_combining_mark(*c))),
            _ => plain.push(' '),
        }
    }
    let mut out = String::with_capacity(plain.len());
    for word in plain.split_whitespace() {
        let bare = word.strip_prefix("ال").filter(|rest| rest.chars().count() >= 2).unwrap_or(word);
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(bare);
    }
    out
}

/// An Arabic or Persian digit as a Latin one; anything else as it is.
fn digit(c: char) -> char {
    match c {
        '۰'..='۹' | '٠'..='٩' => char::from(b'0' + (c as u32 & 15) as u8),
        _ => c,
    }
}

fn words<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<String> {
    texts.flat_map(|t| fold(t).split_whitespace().map(str::to_owned).collect::<Vec<_>>()).collect()
}

fn spelled<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<Word> {
    words(texts).into_iter().map(|exact| Word { loose: loose(&exact), exact }).collect()
}

/// Every query word must match the start of a word in the title, author, alias or an ID.
/// Title matches come first, then exact words, then catalog order.
pub(crate) fn search<'a>(
    works: &'a [Work],
    keys: &[Keys],
    query: &str,
    filter: &Filter,
    saved: impl Fn(&Work) -> bool,
) -> Vec<&'a Work> {
    let query = Query::new(query);
    let mut hits: Vec<(u32, &Work)> = works
        .iter()
        .zip(keys)
        .filter(|(work, keys)| filter.accepts(work, keys, &saved))
        .filter_map(|(work, keys)| query.score(keys).map(|score| (score, work)))
        .collect();
    let year = |w: &Work| w.author_century;
    match filter.sort {
        // Of works that fit alike, the ones known everywhere come first; those have a name in Turkish.
        Sort::Relevance => hits.sort_by_key(|(score, w)| Reverse((*score, w.title.contains_key("tr")))),
        Sort::Oldest => hits.sort_by_key(|(_, w)| year(w).unwrap_or(i32::MAX)),
        Sort::Newest => hits.sort_by_key(|(_, w)| Reverse(year(w).unwrap_or(i32::MIN))),
        Sort::Title => hits.sort_by_cached_key(|(_, w)| fold(w.title())),
        Sort::Author => hits.sort_by_cached_key(|(_, w)| (fold(w.author()), year(w))),
        Sort::Longest => hits
            .sort_by_key(|(_, w)| Reverse(w.sources.iter().filter_map(|e| e.size_bytes).max().unwrap_or(0))),
    }
    hits.into_iter().map(|(_, w)| w).collect()
}

#[cfg(test)]
mod tests {
    use super::{fold, loose, Centuries};

    #[test]
    fn folds_scripts_and_marks() {
        assert_eq!(fold("Ἰλιάς"), "ιλιασ");
        assert_eq!(fold("Περὶ τῆς ψυχῆς"), fold("ΠΕΡΙ ΤΗΣ ΨΥΧΗΣ"));
        assert_eq!(fold("Mahābhārata, Suśrutasaṃhitā"), "mahabharata susrutasamhita");
        assert!(fold("महाभारतम्").starts_with(&fold("महाभारत")));
        assert_eq!(fold("Cæsar Œdipus"), "caesar oedipus");
        assert_eq!(fold("İlyada IŞIK"), "ilyada isik");
        assert_eq!(fold("صَحِيحُ البُخَارِيّ"), "صحيح بخاري");
    }

    #[test]
    fn unites_spellings_of_a_name() {
        for (one, two) in [
            ("sokrates", "socrates"),
            ("aiskhylos", "aeschylus"),
            ("herodotos", "herodotus"),
            ("thukydides", "thucydides"),
            ("ploutarchos", "plutarchus"),
            ("juppiter", "iuppiter"),
            ("mahabarata", "mahabharata"),
            ("epikouros", "epicurus"),
        ] {
            assert_eq!(loose(one), loose(two), "{one}");
        }
    }

    #[test]
    fn reads_centuries() {
        let span = |text: &str| text.parse::<Centuries>().ok().map(|c| (c.from, c.to));
        assert_eq!(span("-4"), Some((Some(-4), Some(-4))));
        assert_eq!(span("−5 .. -3"), Some((Some(-5), Some(-3))));
        assert_eq!(span("4.."), Some((Some(4), None)));
        assert_eq!(span("..-1"), Some((None, Some(-1))));
        for wrong in ["", "..", "0", "3..-3", "abc", "1..2..3"] {
            assert_eq!(span(wrong), None, "{wrong}");
        }
    }
}
