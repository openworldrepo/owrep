use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Names by language code, plus `canonical`.
pub type Names = BTreeMap<String, String>;

/// One work. Unknown fields of newer catalogs are kept in `extra`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Work {
    pub id: String,
    pub slug: String,
    pub title: Names,
    pub author: Names,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Century in which the author lived. Those before the Common Era are negative: -4 is the 4th BCE.
    #[serde(default)]
    pub author_century: Option<i32>,
    /// The dates of the author in the words of the source, such as "ca. 480-411 B.C".
    #[serde(default)]
    pub author_dates: Option<String>,
    pub category: String,
    /// The tradition a work belongs to, such as `mediterranean` or `south-asia`.
    #[serde(default)]
    pub region: String,
    pub original_language: String,
    pub languages: Vec<String>,
    #[serde(default)]
    pub relations: Vec<Relation>,
    pub sources: Vec<Edition>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relation {
    #[serde(rename = "type")]
    pub kind: String,
    pub target: String,
}

/// One edition of a work, as held by an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edition {
    /// Permanent ID: `owr-000001.grc.1`. Catalogs before 0.0.5 have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub source_id: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub upstream_id: Option<String>,
    #[serde(default)]
    pub upstream_version: Option<String>,
    #[serde(default)]
    pub upstream_url: Option<String>,
    #[serde(rename = "type")]
    pub layer: String,
    pub format: String,
    pub language: String,
    #[serde(default)]
    pub path: Option<String>,
    /// The repository that holds `path`, if it is not that of the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[serde(default)]
    pub external_url: Option<String>,
    /// File names of an edition in several files. `path` and `external_url` are then their folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    #[serde(default)]
    pub editor: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub publication_year: Option<String>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub checksum_sha256: Option<String>,
    pub license: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// An archive that editions come from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Work {
    pub fn title(&self) -> &str {
        name(&self.title)
    }

    pub fn author(&self) -> &str {
        name(&self.author)
    }

    /// Works without a known author are filed under a collection or a word for that.
    pub fn has_author(&self) -> bool {
        let name = self.author();
        !(["Anonymous", "Old Testament", "New Testament", "Hebrew Bible", "Homeric Hymns", "Suda"]
            .contains(&name)
            || name.starts_with("Anonym")
            || name.starts_with("Catenae")
            || name.starts_with("Testamentum"))
    }

    /// Title in the original language, if it is recorded.
    pub fn original_title(&self) -> Option<&str> {
        self.title.get(&self.original_language).map(String::as_str)
    }
}

fn name(names: &Names) -> &str {
    names.get("canonical").map_or("", String::as_str)
}
