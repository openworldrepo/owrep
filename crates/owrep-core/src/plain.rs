//! Readers for the archives of China and Tibet, which mark their texts with signs of their own.

use std::sync::LazyLock;

use regex::Regex;

use crate::{Block, Kind, Part};

fn block(kind: Kind, text: String, volume: Option<u32>, page: Option<u32>, label: Option<String>) -> Block {
    let level = u8::from(kind == Kind::Heading);
    Block { kind, level, part: Part::Main, volume, page, label, text, hemistichs: Vec::new() }
}

/// Longest line that is taken for a heading, in characters.
const HEADING: usize = 14;

/// Reads a file of the Kanseki Repository. Its lines are those of the print, so they are joined to
/// paragraphs: a line shorter than the others ends one.
pub(crate) fn mandoku(source: &str, out: &mut Vec<Block>) {
    static PAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<pb:[^>]*_(\d+)-(\d+)[a-z]*>").expect("valid pattern"));
    static SIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&[\w-]+;").expect("valid pattern"));
    let lines: Vec<&str> = source.lines().map(|l| l.trim_end().trim_end_matches('¶')).collect();
    // The signs of the text in a line, and those of its notes. Notes stand in two columns.
    let signs = |line: &str| -> (usize, usize) {
        let mut found = (0, 0);
        for (at, piece) in line.split(['(', ')']).enumerate() {
            match (at % 2, piece.split_once('/')) {
                (0, _) => found.0 += piece.chars().count(),
                (_, Some((right, left))) => found.1 += right.chars().count().max(left.chars().count()),
                (_, None) => found.1 += piece.chars().count().div_ceil(2),
            }
        }
        found
    };
    let usual = |mut lengths: Vec<usize>| {
        lengths.sort_unstable();
        lengths.get(lengths.len() * 4 / 5).copied().unwrap_or_default()
    };
    let content =
        || lines.iter().filter(|l| !l.is_empty() && !l.starts_with(['#', '<'])).map(|l| (l, signs(l)));
    // The usual length of a line, for indented lines and for the others, and that of a line of notes.
    let full = [true, false].map(|inset| {
        usual(content().filter(|(l, n)| n.1 == 0 && l.starts_with('　') == inset).map(|(_, n)| n.0).collect())
    });
    let noted = usual(content().filter(|(_, n)| n.0 == 0).map(|(_, n)| n.1).collect());
    let long = |line: &str| {
        let (text, notes) = signs(line);
        text + if noted > 0 { notes * full[1].max(full[0]) / noted } else { notes }
    };
    let full = |inset: bool| if inset { full[0] } else { full[1] };
    let (mut volume, mut page) = (None, None);
    let mut start = (None, None);
    let mut text = String::new();
    let mut count = 0;
    let mut indented = false;
    let mut last = 0;
    let mut flush = |text: &mut String, start: (Option<u32>, Option<u32>), count: usize, indented: bool| {
        // Characters outside the common sets are written as references to a table.
        let done = SIGN.replace_all(text.trim(), "〓").replace('/', "").replace(")(", "");
        let done = done.split_whitespace().collect::<Vec<_>>().join("　");
        text.clear();
        if done.is_empty() {
            return;
        }
        let heading =
            count == 1 && indented && done.chars().filter(|c| !c.is_whitespace()).count() <= HEADING;
        let kind = if heading { Kind::Heading } else { Kind::Paragraph };
        out.push(block(kind, done, start.0, start.1, None));
    };
    for line in lines {
        if line.starts_with('#') {
            continue;
        }
        if let Some(found) = PAGE.captures(line) {
            volume = found[1].parse().ok().filter(|n| *n > 0);
            page = found[2].parse().ok();
        }
        let line = PAGE.replace_all(line, "");
        let line = line.trim_end_matches('¶');
        if let Some(title) = line.strip_prefix("**") {
            flush(&mut text, start, count, indented);
            let title = title.trim_start_matches('*').trim();
            text.push_str(title);
            flush(&mut text, (volume, page), 1, true);
            count = 0;
            continue;
        }
        let words = line.trim_start_matches(['　', ' ']);
        let inset = line.starts_with('　');
        if words.trim().is_empty() {
            // A page ends in the middle of a sentence; an empty line ends a paragraph.
            if line.is_empty() && full(indented) < 12 {
                flush(&mut text, start, count, indented);
                count = 0;
            }
            continue;
        }
        if count == 0 {
            (start, indented) = ((volume, page), inset);
        } else if count == 1 && indented && !inset && last + 2 >= full(false) {
            // Only the first line of the paragraph is indented; a short one has ended already.
            indented = false;
        } else if inset != indented {
            flush(&mut text, start, count, indented);
            (count, start, indented) = (0, (volume, page), inset);
        }
        text.push_str(words);
        count += 1;
        last = long(line);
        // Texts set in short lines are divided by empty lines instead.
        if full(inset) >= 12 && long(line) + 2 < full(inset) {
            flush(&mut text, start, count, indented);
            count = 0;
        }
    }
    flush(&mut text, start, count, indented);
}

/// About how long a passage of a Tibetan text gets, in characters.
const PASSAGE: usize = 1200;

/// Reads a volume of the Derge Kangyur: `[1b.1]` stands before a line, `{D1}` before a text, and
/// `(X,Y)` has a doubtful reading and a suggestion, of which the reading is kept.
pub(crate) fn esukhia(source: &str, volume: Option<u32>, out: &mut Vec<Block>) {
    static SIGN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[(\d+)x?[ab](?:\.\d+)?\]|\{([^}]*)\}|\(([^,()]*),[^()]*\)|\[([^\[\]]*)\]|#")
            .expect("valid pattern")
    });
    let mut text = String::new();
    let mut page = None;
    let mut start = None;
    let mut label = None;
    let mut push = |text: &mut String, start: &mut Option<u32>, label: &mut Option<String>| {
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        text.clear();
        if !words.is_empty() {
            out.push(block(Kind::Paragraph, words, volume, start.take(), label.take()));
        }
    };
    for line in source.trim_start_matches('\u{feff}').lines() {
        let mut last = 0;
        for found in SIGN.captures_iter(line) {
            let whole = found.get(0).expect("group 0");
            text.push_str(&line[last..whole.start()]);
            last = whole.end();
            if let Some(number) = found.get(1) {
                page = number.as_str().parse().ok();
            } else if let Some((reading, _)) = found.get(2).and_then(|m| m.as_str().split_once(',')) {
                text.push_str(reading);
            } else if let Some(name) = found.get(2) {
                push(&mut text, &mut start, &mut label);
                // Parts of a text have a number with a dash.
                label = Some(name.as_str().to_owned());
            } else if let Some(reading) = found.get(3).or(found.get(4)) {
                text.push_str(reading.as_str());
            }
        }
        text.push_str(&line[last..]);
        start = start.or(page);
        // A sentence may end here if the line does.
        if text.len() / 3 > PASSAGE && text.trim_end().ends_with('།') {
            push(&mut text, &mut start, &mut label);
        }
    }
    push(&mut text, &mut start, &mut label);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_lines_of_a_chinese_print() {
        let source =
            "# -*- mode: mandoku-view; -*-\n#+TITLE: 孫子\n<pb:KR3b0003_WYG_001-1a>¶\n　　始計第一¶\n\
            孫子曰兵者國之大事死生之地存亡之道不可不察¶\n也¶\n故經之以五事校之以計而索其情一二三四五六七¶\n\
            <pb:KR3b0003_WYG_001-2b>¶\n者(臣/)知之&KR0132;¶\n";
        let mut out = Vec::new();
        mandoku(source, &mut out);
        let seen: Vec<_> = out.iter().map(|b| (b.kind, b.volume, b.page, b.text.as_str())).collect();
        assert_eq!(
            seen,
            [
                (Kind::Heading, Some(1), Some(1), "始計第一"),
                (Kind::Paragraph, Some(1), Some(1), "孫子曰兵者國之大事死生之地存亡之道不可不察也"),
                (Kind::Paragraph, Some(1), Some(1), "故經之以五事校之以計而索其情一二三四五六七者(臣)知之〓"),
            ]
        );
    }

    #[test]
    fn reads_a_volume_of_the_kangyur() {
        let mut out = Vec::new();
        esukhia("[1a]\n[1b.1]{D1}{D1-1}ཀ་(མི་,མེ་)ཏོག\n[2a.1]ཁ[ལ་]#\n{D2}ག\n", Some(3), &mut out);
        let seen: Vec<_> =
            out.iter().map(|b| (b.label.as_deref(), b.volume, b.page, b.text.as_str())).collect();
        assert_eq!(
            seen,
            [(Some("D1-1"), Some(3), Some(1), "ཀ་མི་ཏོགཁལ་"), (Some("D2"), Some(3), Some(2), "ག")]
        );
    }
}
