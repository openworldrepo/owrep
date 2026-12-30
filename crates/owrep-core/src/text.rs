use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Heading,
    Paragraph,
    Verse,
    /// Who speaks in a play or dialogue.
    Speaker,
    /// A stage direction.
    Stage,
}

/// Who a passage belongs to, where the edition says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Main,
    /// A note of the editor or translator.
    Editor,
}

/// A passage of a text and the printed page it starts on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    #[serde(rename = "type")]
    pub kind: Kind,
    /// Depth of a heading, from 1. Zero for other passages.
    pub level: u8,
    pub part: Part,
    pub volume: Option<u32>,
    pub page: Option<u32>,
    /// Where the passage stands in every edition of the work: book, chapter and section as `1.2.3`,
    /// book and line as `1.23`. Only on the first passage of a section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub text: String,
    /// The halves of a line of verse.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hemistichs: Vec<String>,
}

impl Block {
    /// A plain paragraph without a place in a print.
    pub fn paragraph(text: impl Into<String>) -> Block {
        Block {
            kind: Kind::Paragraph,
            level: 0,
            part: Part::Main,
            volume: None,
            page: None,
            label: None,
            text: text.into(),
            hemistichs: Vec::new(),
        }
    }
}

pub(crate) const HEMISTICH_GAP: &str = "\u{2003}\u{2003}";
