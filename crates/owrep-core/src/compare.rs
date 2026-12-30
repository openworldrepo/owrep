//! Sets two texts side by side: which words they share, and where one goes on without the other.
//!
//! Runs of words that stand once in each text are found first and hold the two together, so that a
//! long book is compared as fast as a short one. What lies between them is compared word by word.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use serde::Serialize;

use crate::{fold, Block};

/// Words in a run that has to be the only one of its kind.
const RUN: usize = 4;
/// Cells of the largest table for a comparison word by word. Beyond it both sides count as different.
const TABLE: usize = 6_000_000;
/// The same while the two texts are being held together, when there are thousands of tables.
const GAP: usize = 200_000;
/// Words shown of a passage that only the other text has.
const SHOWN: usize = 60;

struct Word {
    block: u32,
    from: u32,
    to: u32,
    key: u64,
}

/// Two texts with the places where they agree.
pub struct Alignment {
    a: Vec<Word>,
    b: Vec<Word>,
    /// Places of the same word in both, in order.
    pairs: Vec<(u32, u32)>,
}

/// A stretch that both texts have, or that they have differently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stretch {
    pub same: bool,
    pub a: String,
    pub b: String,
    /// Words of `b` that were left out because there are too many.
    pub more: usize,
}

/// A passage of the first text with its counterpart in the second.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub at: usize,
    /// Passage of the second text where this one begins.
    pub other: Option<usize>,
    pub parts: Vec<Stretch>,
}

impl Row {
    pub fn differs(&self) -> bool {
        self.parts.iter().any(|p| !p.same)
    }
}

/// Characters of scripts that put no space between words: each stands for itself.
pub fn stands_alone(c: char) -> bool {
    matches!(c, '\u{3005}'..='\u{3007}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// The words of a text. Chinese and Japanese have a word for every character, and Tibetan for every
/// syllable, which a tsheg or a shad ends.
pub fn split_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '\u{f0b}'..='\u{f14}')).flat_map(|word| {
        let mut rest = word;
        std::iter::from_fn(move || {
            let first = rest.chars().next()?;
            let end = if stands_alone(first) {
                // A sign after the character goes with it.
                let more = rest.char_indices().skip(1).find(|(_, c)| c.is_alphanumeric());
                more.map_or(rest.len(), |(at, _)| at)
            } else {
                rest.find(stands_alone).unwrap_or(rest.len())
            };
            let (part, after) = rest.split_at(end);
            rest = after;
            Some(part)
        })
    })
}

/// How many words a text has.
pub fn count_words(text: &str) -> usize {
    split_words(text).filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

fn words(blocks: &[Block]) -> Vec<Word> {
    let mut words = Vec::new();
    for (block, text) in blocks.iter().enumerate() {
        let start = text.text.as_ptr() as usize;
        for word in split_words(&text.text) {
            let folded = fold(word);
            // Prints of Latin differ in u and v, i and j.
            let bare: String = folded
                .chars()
                .filter(|c| c.is_alphanumeric())
                .map(|c| match c {
                    'v' => 'u',
                    'j' => 'i',
                    c => c,
                })
                .collect();
            if bare.is_empty() {
                continue;
            }
            let from = word.as_ptr() as usize - start;
            let mut key = DefaultHasher::new();
            bare.hash(&mut key);
            words.push(Word {
                block: block as u32,
                from: from as u32,
                to: (from + word.len()) as u32,
                key: key.finish(),
            });
        }
    }
    words
}

/// Runs of words that stand only once, with their places.
fn once(words: &[Word]) -> HashMap<u64, u32> {
    let mut places: HashMap<u64, u32> = HashMap::with_capacity(words.len());
    for (at, run) in words.windows(RUN).enumerate() {
        let mut key = DefaultHasher::new();
        run.iter().for_each(|w| w.key.hash(&mut key));
        places.entry(key.finish()).and_modify(|p| *p = u32::MAX).or_insert(at as u32);
    }
    places.retain(|_, place| *place != u32::MAX);
    places
}

/// The longest series of pairs that goes forward in both texts.
fn forward(mut pairs: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    pairs.sort_unstable();
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; pairs.len()];
    for i in 0..pairs.len() {
        let place = ends.partition_point(|&e| pairs[e].1 < pairs[i].1);
        before[i] = place.checked_sub(1).map(|p| ends[p]);
        if place == ends.len() {
            ends.push(i);
        } else {
            ends[place] = i;
        }
    }
    let mut series = Vec::with_capacity(ends.len());
    let mut next = ends.last().copied();
    while let Some(i) = next {
        series.push(pairs[i]);
        next = before[i];
    }
    series.reverse();
    series
}

impl Alignment {
    pub fn new(a: &[Block], b: &[Block]) -> Alignment {
        let (a, b) = (words(a), words(b));
        let there = once(&b);
        let runs = once(&a).into_iter().filter_map(|(key, at)| Some((at, *there.get(&key)?))).collect();
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        for (at, other) in forward(runs) {
            for step in 0..RUN as u32 {
                let pair = (at + step, other + step);
                if pairs.last().is_none_or(|last| last.0 < pair.0 && last.1 < pair.1) {
                    pairs.push(pair);
                }
            }
        }
        let mut alignment = Alignment { a, b, pairs: Vec::new() };
        // Words that stand often, as in a chain of narrators, are found between the sure places.
        let mut all = Vec::with_capacity(pairs.len());
        let mut here = (0, 0);
        let end = (alignment.a.len() as u32, alignment.b.len() as u32);
        for pair in pairs.into_iter().chain([end]) {
            let next = (pair.0 as usize, pair.1 as usize);
            if (next.0 - here.0).saturating_mul(next.1 - here.1) <= GAP {
                let mut same = HashMap::new();
                alignment.between(here, next, &mut same);
                let mut same: Vec<_> = same.into_iter().map(|(x, y)| (x as u32, y as u32)).collect();
                same.sort_unstable();
                all.extend(same);
            }
            if pair != end {
                all.push(pair);
            }
            here = (next.0 + 1, next.1 + 1);
        }
        alignment.pairs = all;
        alignment
    }

    /// The share of the first text that stands in the second, from 0 to 1.
    pub fn shared(&self) -> f64 {
        if self.a.is_empty() {
            0.0
        } else {
            self.pairs.len() as f64 / self.a.len() as f64
        }
    }

    /// The passage of the second text that goes with a passage of the first, if the two have
    /// anything in common around it.
    pub fn counterpart(&self, at: usize) -> Option<usize> {
        let word = self.a.partition_point(|w| (w.block as usize) < at);
        let next = self.pairs.partition_point(|p| (p.0 as usize) < word);
        let before = next.checked_sub(1).map(|i| self.pairs[i]);
        let other = match (before, self.pairs.get(next).copied()) {
            (_, Some(after)) if after.0 as usize == word => after.1 as usize,
            (Some(before), Some(after)) => {
                // Between two places both know, as far in as in the first text.
                let share = (word as f64 - f64::from(before.0)) / f64::from(after.0 - before.0);
                f64::from(before.1) as usize + (f64::from(after.1 - before.1) * share) as usize
            }
            (None, Some(after)) => after.1 as usize,
            (Some(before), None) => before.1 as usize,
            (None, None) => return None,
        };
        self.b.get(other).map(|w| w.block as usize)
    }

    /// `count` passages of the first text from `from` on, with what the second has instead.
    pub fn rows(&self, a: &[Block], b: &[Block], from: usize, count: usize) -> Vec<Row> {
        let until = (from + count).min(a.len());
        let start = self.a.partition_point(|w| (w.block as usize) < from);
        let end = self.a.partition_point(|w| (w.block as usize) < until);
        // The nearest sure places around the passages.
        let first = self.pairs.partition_point(|p| (p.0 as usize) < start).checked_sub(1);
        let last = self.pairs.partition_point(|p| (p.0 as usize) < end);
        let left = first.map_or((0, 0), |i| (self.pairs[i].0 as usize, self.pairs[i].1 as usize));
        let right =
            self.pairs.get(last).map_or((self.a.len(), self.b.len()), |p| (p.0 as usize, p.1 as usize));
        let mut same: HashMap<usize, usize> = HashMap::new();
        let mut here = left;
        let inside = self.pairs[first.unwrap_or(0).min(last)..last].iter();
        for (x, y) in inside.map(|p| (p.0 as usize, p.1 as usize)).chain([right]) {
            self.between(here, (x, y), &mut same);
            if x < self.a.len() && y < self.b.len() {
                same.insert(x, y);
                here = (x + 1, y + 1);
            }
        }

        // Where the second text stands when the first passage begins: after the last word both have,
        // or after what it has instead of the end of the passage before.
        let known = (left.0..start).rev().find_map(|i| same.get(&i).map(|y| (i, *y)));
        let mut other_at = match known {
            _ if start == 0 => 0,
            Some((i, y)) if i + 1 == start => y + 1,
            _ => (start..=right.0).find_map(|i| same.get(&i).copied()).unwrap_or(right.1),
        };
        let mut word = start;
        let mut rows = Vec::with_capacity(until.saturating_sub(from));
        for at in from..until {
            let mut parts: Vec<Stretch> = Vec::new();
            let mut beginning = None;
            let stop = self.a.partition_point(|w| w.block as usize <= at);
            while word < stop {
                let run = (word..stop).take_while(|i| same.get(i) == Some(&(other_at + i - word))).count();
                if run > 0 {
                    beginning.get_or_insert(other_at);
                    parts.push(Stretch {
                        same: true,
                        a: said(a, &self.a[word..word + run]),
                        b: said(b, &self.b[other_at..other_at + run]),
                        more: 0,
                    });
                    word += run;
                    other_at += run;
                    continue;
                }
                let next = (word..stop).find(|i| same.get(i).is_some_and(|y| *y >= other_at));
                // At the end of a passage the next one tells how much belongs to this.
                let (next, goal) = match next {
                    Some(i) => (i, same[&i]),
                    None => {
                        let later =
                            (stop..=right.0).find_map(|i| same.get(&i).copied().filter(|y| *y >= other_at));
                        (stop, later.unwrap_or(if until == a.len() { right.1 } else { other_at }))
                    }
                };
                let gone = &self.b[other_at..goal];
                let shown = gone.len().min(SHOWN);
                parts.push(Stretch {
                    same: false,
                    a: said(a, &self.a[word..next]),
                    b: said(b, &gone[..shown]),
                    more: gone.len() - shown,
                });
                word = next;
                other_at = goal;
            }
            let other = beginning.and_then(|y| self.b.get(y)).map(|w| w.block as usize);
            rows.push(Row { at, other, parts });
        }
        rows
    }

    /// The common words between two places, by the longest common series.
    fn between(&self, from: (usize, usize), to: (usize, usize), same: &mut HashMap<usize, usize>) {
        let (mut x, mut y) = from;
        let (mut x_end, mut y_end) = to;
        while x < x_end && y < y_end && self.a[x].key == self.b[y].key {
            same.insert(x, y);
            (x, y) = (x + 1, y + 1);
        }
        while x < x_end && y < y_end && self.a[x_end - 1].key == self.b[y_end - 1].key {
            (x_end, y_end) = (x_end - 1, y_end - 1);
            same.insert(x_end, y_end);
        }
        let (rows, columns) = (x_end.saturating_sub(x), y_end.saturating_sub(y));
        if rows == 0 || columns == 0 || (rows + 1) * (columns + 1) > TABLE {
            return;
        }
        let width = columns + 1;
        let mut table = vec![0u32; (rows + 1) * width];
        for i in (0..rows).rev() {
            for j in (0..columns).rev() {
                table[i * width + j] = if self.a[x + i].key == self.b[y + j].key {
                    table[(i + 1) * width + j + 1] + 1
                } else {
                    table[(i + 1) * width + j].max(table[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < rows && j < columns {
            if self.a[x + i].key == self.b[y + j].key {
                same.insert(x + i, y + j);
                (i, j) = (i + 1, j + 1);
            } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
}

/// The words as they are written, with what stands between them.
fn said(blocks: &[Block], words: &[Word]) -> String {
    let mut text = String::new();
    let mut last: Option<&Word> = None;
    for word in words {
        let line = &blocks[word.block as usize].text;
        match last {
            Some(l) if l.block == word.block => text += &line[l.to as usize..word.to as usize],
            Some(_) => {
                text.push(' ');
                text += &line[word.from as usize..word.to as usize];
            }
            None => text += &line[word.from as usize..word.to as usize],
        }
        last = Some(word);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    fn both(a: &str, b: &str) -> (Vec<Block>, Vec<Block>, Alignment) {
        let lines = |t: &str| t.lines().map(Block::paragraph).collect::<Vec<_>>();
        let (a, b) = (lines(a), lines(b));
        let alignment = Alignment::new(&a, &b);
        (a, b, alignment)
    }

    #[test]
    fn vowel_signs_do_not_count_and_other_words_do() {
        let (a, b, alignment) = both(
            "قال رسول الله صلى الله عليه وسلم إنما الأعمال بالنيات",
            "قَالَ رسول الله عليه السلام إنما الاعمال بالنية",
        );
        let rows = alignment.rows(&a, &b, 0, 9);
        let same: Vec<bool> = rows[0].parts.iter().map(|p| p.same).collect();
        assert_eq!(same, [true, false, true, false, true, false], "{rows:?}");
        assert_eq!(rows[0].parts[0].b, "قَالَ رسول الله");
        assert_eq!((rows[0].parts[5].a.as_str(), rows[0].parts[5].b.as_str()), ("بالنيات", "بالنية"));
    }

    #[test]
    fn scripts_without_spaces_are_compared_too() {
        assert_eq!(split_words("子曰:學而, abc").collect::<Vec<_>>(), ["子", "曰:", "學", "而,", "abc"]);
        assert_eq!(count_words("བཀྲ་ཤིས་བདེ་ལེགས།"), 4);
        assert_eq!(count_words("μῆνιν ἄειδε θεὰ"), 3);
        let (a, b, alignment) = both("子曰學而時習之不亦說乎", "子曰:學而時習之,不亦悅乎");
        let parts = &alignment.rows(&a, &b, 0, 1)[0].parts;
        let differ: Vec<_> = parts.iter().filter(|p| !p.same).map(|p| (p.a.as_str(), p.b.as_str())).collect();
        assert_eq!(differ, [("說", "悅")]);
        // Accents do not count in Greek.
        let (a, b, alignment) =
            both("μῆνιν ἄειδε θεὰ Πηληϊάδεω Ἀχιλῆος", "μηνιν αειδε, θεα Πηληιάδεω Ἀχιλῆος");
        assert!(!alignment.rows(&a, &b, 0, 1)[0].differs());
        let (a, b, alignment) = both("Arma virumque cano, Troiae", "arma uirumque cano Trojae");
        assert!(!alignment.rows(&a, &b, 0, 1)[0].differs());
    }

    #[test]
    fn passages_find_each_other_across_what_only_one_text_has() {
        let line = |n: usize| format!("w{n}a w{n}b w{n}c w{n}d w{n}e w{n}f");
        let a: Vec<String> = (0..50).map(line).collect();
        let mut b = a.clone();
        b.remove(20);
        b.insert(5, "something that the first one lacks".into());
        b[31] = "w31a w31b x w31d w31e w31f".into();
        let (a, b, alignment) = both(&a.join("\n"), &b.join("\n"));
        assert_eq!(alignment.counterpart(4), Some(4));
        assert_eq!(alignment.counterpart(10), Some(11));
        assert_eq!(alignment.counterpart(40), Some(40));
        let rows = alignment.rows(&a, &b, 0, 50);
        let differ: Vec<usize> = rows.iter().filter(|r| r.differs()).map(|r| r.at).collect();
        assert_eq!(differ, [5, 20, 31]);
        assert_eq!(rows[5].parts[0].b, "something that the first one lacks");
        // The same passages alone say the same.
        for (at, row) in rows.iter().enumerate() {
            assert_eq!(alignment.rows(&a, &b, at, 1)[0].parts, row.parts, "{at}");
        }
        assert!(alignment.shared() > 0.9);
        assert!(Alignment::new(&a, &[]).counterpart(3).is_none());
    }
}
