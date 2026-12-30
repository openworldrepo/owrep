//! An open text, kept in memory while it is read.

use std::sync::OnceLock;

use owrep_core::{fold, Block, Kind, Part, Spot};
use serde::Serialize;

/// Matches given for one search in a text.
const MATCHES: usize = 500;
const SNIPPET: usize = 90;

pub struct Text {
    pub key: String,
    pub blocks: Vec<Block>,
    folded: OnceLock<Vec<String>>,
}

/// A passage, with short names because thousands of them go to the page.
#[derive(Serialize)]
pub struct Passage<'a> {
    k: Kind,
    l: u8,
    /// Not the words of the author: a note of the editor or translator.
    a: bool,
    v: Option<u32>,
    p: Option<u32>,
    n: Option<&'a str>,
    t: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    s: &'a [String],
}

#[derive(Serialize)]
pub struct Place {
    at: usize,
    level: u8,
    text: String,
}

#[derive(Serialize)]
pub struct Found {
    total: usize,
    places: Vec<Place>,
}

impl Text {
    pub fn new(key: String, blocks: Vec<Block>) -> Text {
        Text { key, blocks, folded: OnceLock::new() }
    }

    pub fn passages(&self, from: usize, count: usize) -> Vec<Passage<'_>> {
        self.blocks
            .iter()
            .skip(from)
            .take(count)
            .map(|b| Passage {
                k: b.kind,
                l: b.level,
                a: b.part != Part::Main,
                v: b.volume,
                p: b.page,
                n: b.label.as_deref(),
                t: &b.text,
                s: &b.hemistichs,
            })
            .collect()
    }

    /// The first passage of a printed page, or the one with a number.
    pub fn spot(&self, spot: &Spot) -> Option<usize> {
        self.blocks.iter().position(|b| match (spot.page, &spot.label) {
            (Some(page), _) => b.page == Some(page) && (spot.volume.is_none() || b.volume == spot.volume),
            (None, Some(label)) => b.label.as_ref() == Some(label),
            (None, None) => false,
        })
    }

    pub fn contents(&self) -> Vec<Place> {
        let headings = self.blocks.iter().enumerate().filter(|(_, b)| b.kind == Kind::Heading);
        headings.map(|(at, b)| Place { at, level: b.level, text: shorten(&b.text, 0) }).collect()
    }

    /// Passages that hold the query, whatever its accents or spelling variants.
    pub fn find(&self, query: &str) -> Found {
        let query = fold(query);
        if query.is_empty() {
            return Found { total: 0, places: Vec::new() };
        }
        let folded = self.folded.get_or_init(|| self.blocks.iter().map(|b| fold(&b.text)).collect());
        let mut found = Found { total: 0, places: Vec::new() };
        for (at, text) in folded.iter().enumerate() {
            let Some(byte) = text.find(&query) else { continue };
            found.total += 1;
            if found.places.len() < MATCHES {
                // The folded text has the same words, so the match is about as far into the original.
                let block = &self.blocks[at];
                let share = byte as f64 / text.len() as f64;
                let middle = (block.text.chars().count() as f64 * share) as usize;
                found.places.push(Place {
                    at,
                    level: block.level,
                    text: shorten(&block.text, middle.saturating_sub(SNIPPET / 3)),
                });
            }
        }
        found
    }
}

/// About `SNIPPET` characters of a text from a place in it, cut between words.
fn shorten(text: &str, from: usize) -> String {
    let count = text.chars().count();
    if count <= SNIPPET {
        return text.to_owned();
    }
    let from = from.min(count - SNIPPET);
    let part: String = text.chars().skip(from).take(SNIPPET).collect();
    let part = match from {
        0 => part.as_str(),
        _ => part.split_once(' ').map_or(part.as_str(), |(_, rest)| rest),
    };
    let part =
        if from + SNIPPET < count { part.rsplit_once(' ').map_or(part, |(rest, _)| rest) } else { part };
    let (start, end) = (if from > 0 { "… " } else { "" }, if from + SNIPPET < count { " …" } else { "" });
    format!("{start}{part}{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_without_accents_and_shortens_between_words() {
        let source =
            "<TEI><text><body><div><head>A</head><p>μῆνιν ἄειδε θεά</p><p>two</p></div></body></text></TEI>";
        let blocks = owrep_core::parse_files("TEI", [source.as_bytes()]).unwrap();
        let text = Text::new("t".into(), blocks);
        let found = text.find("αειδε θεα");
        assert_eq!((found.total, found.places[0].at), (1, 1));
        assert_eq!(text.contents().len(), 1);
        assert_eq!(text.find("  ").total, 0);
        let long = "word ".repeat(60);
        let short = shorten(long.trim(), 100);
        assert!(short.starts_with("… word") && short.ends_with("word …"), "{short}");
    }
}
