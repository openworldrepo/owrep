//! Where the files of Open World Repo can be had: from GitHub, and from the copy that is made on Hugging Face
//! after every release.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::Edition;

/// Holds the catalog, and the texts of editions that name no other repository.
const REPOSITORY: &str = "openworldrepo/openworldrepo";
const GITHUB: &str = "https://raw.githubusercontent.com";
#[cfg(feature = "net")]
const RELEASES: &str = "https://github.com";
const COPY: &str = "https://huggingface.co/datasets";

/// Stands for the version number in the address of a release.
#[cfg(feature = "net")]
pub(crate) const LATEST: &str = "{latest}";

/// A server that did not answer is asked last for this long.
const REST: Duration = Duration::from_secs(600);
static SILENT: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// Where an edition can be downloaded, best first, with the address of each of its files.
pub fn addresses(edition: &Edition) -> Vec<Vec<String>> {
    // The paths of our own are names as they are; the addresses of the archives are ready for use.
    let repository = edition.repository.as_deref().unwrap_or(REPOSITORY);
    let ours = edition.path.iter().flat_map(|path| hosted(repository, &quoted(path)));
    let mut places: Vec<Vec<String>> = ours
        .chain(edition.external_url.clone())
        .map(|place| match edition.parts.as_slice() {
            [] => vec![place],
            parts => {
                parts.iter().map(|part| format!("{}/{}", place.trim_end_matches('/'), quoted(part))).collect()
            }
        })
        .collect();
    places.sort_by_key(|files| is_silent(&files[0]));
    places
}

/// Whether nothing better comes after a place, so that it is worth waiting for: the places after it are on
/// servers that did not answer.
pub fn worth_waiting(places: &[Vec<String>], place: usize) -> bool {
    places[place + 1..].iter().all(|files| is_silent(&files[0]))
}

/// Remembers that the server of this address did not answer, so that others are asked before it.
pub fn set_aside(url: &str) {
    if let Ok(mut silent) = SILENT.lock() {
        silent.retain(|(host, since)| since.elapsed() < REST && host != server(url));
        silent.push((server(url).to_owned(), Instant::now()));
    }
}

/// Where the catalog can be had: the address of its version number, and the folder of the files of a version.
#[cfg(feature = "net")]
pub(crate) fn catalogs() -> Vec<[String; 2]> {
    let [github, copy] = hosted(REPOSITORY, "VERSION");
    let release = format!("{RELEASES}/{REPOSITORY}/releases/download/v{LATEST}");
    let copied = format!("{COPY}/{REPOSITORY}/resolve/main/release");
    let mut all = vec![[github, release], [copy, copied]];
    all.sort_by_key(|[version, _]| is_silent(version));
    all
}

fn hosted(repository: &str, path: &str) -> [String; 2] {
    [format!("{GITHUB}/{repository}/main/{path}"), format!("{COPY}/{repository}/resolve/main/{path}")]
}

fn server(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or(url)
}

fn is_silent(url: &str) -> bool {
    SILENT.lock().is_ok_and(|s| s.iter().any(|(host, since)| host == server(url) && since.elapsed() < REST))
}

fn quoted(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b))
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_server_is_asked_last() {
        let mut edition: Edition = serde_json::from_str(
            r#"{"source_id": "x", "type": "text", "format": "TEI", "language": "ar", "license": "x",
                "path": "text/a b/1", "parts": ["1.xml", "$2.xml"],
                "external_url": "https://archive.example/folder/"}"#,
        )
        .unwrap();
        let first = |edition: &Edition| -> Vec<String> {
            addresses(edition).into_iter().map(|files| files[0].clone()).collect()
        };
        let github = "https://raw.githubusercontent.com/openworldrepo/openworldrepo/main/text/a%20b/1/1.xml";
        let copy =
            "https://huggingface.co/datasets/openworldrepo/openworldrepo/resolve/main/text/a%20b/1/1.xml";
        let archive = "https://archive.example/folder/1.xml";
        assert_eq!(first(&edition), [github, copy, archive]);
        assert_eq!(addresses(&edition)[2][1], "https://archive.example/folder/%242.xml");
        set_aside(github);
        assert_eq!(first(&edition), [copy, archive, github]);
        let places = addresses(&edition);
        assert_eq!([0, 1, 2].map(|i| worth_waiting(&places, i)), [false, true, true]);
        edition.path = None;
        assert_eq!(first(&edition), [archive]);
    }
}
