use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

use crate::search::{fold, search, Keys};
use crate::{tei, Block, Edition, Error, Filter, Result, Source, Work};

/// Version of the catalog built into this release.
const BUILT_IN: &str = "0.0.1";
const RAW: &str = "https://raw.githubusercontent.com/openworldrepo/openworldrepo/main";
#[cfg(feature = "net")]
const RELEASES: &str = "https://github.com/openworldrepo/openworldrepo/releases/download";

/// The catalog and the texts downloaded so far.
pub struct Library {
    home: PathBuf,
    version: String,
    works: Vec<Work>,
    sources: Vec<Source>,
    /// Search keys of `works`, made at the first search.
    keys: OnceLock<Vec<Keys>>,
}

/// `OWREP_HOME` if set, otherwise the user's data folder.
pub fn default_home() -> PathBuf {
    std::env::var_os("OWREP_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("owrep"))
}

impl Library {
    /// Opens the library kept in `home`. The folder is created only when something is saved.
    /// Uses the downloaded catalog if it is newer than the built-in one.
    pub fn open(home: impl Into<PathBuf>) -> Result<Library> {
        let home = home.into();
        if let Ok(version) = fs::read_to_string(home.join("catalog/VERSION")) {
            let version = version.trim();
            if newer(version, BUILT_IN) {
                let folder = home.join("catalog").join(version);
                let saved = fs::read(folder.join("index.json"))
                    .and_then(|index| Ok((index, fs::read(folder.join("sources.json"))?)));
                if let Ok((index, sources)) = saved {
                    if let Ok(library) = Library::from_json(home.clone(), version, &index, &sources) {
                        return Ok(library);
                    }
                }
            }
        }
        let index = unpack(include_bytes!("../data/index.json.gz"))?;
        Library::from_json(home, BUILT_IN, &index, include_bytes!("../data/sources.json"))
    }

    fn from_json(home: PathBuf, version: &str, index: &[u8], sources: &[u8]) -> Result<Library> {
        let (works, sources) = (serde_json::from_slice(index)?, serde_json::from_slice(sources)?);
        Ok(Library { home, version: version.to_owned(), works, sources, keys: OnceLock::new() })
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Version of the catalog in use.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The works in Open World Repo.
    pub fn works(&self) -> &[Work] {
        &self.works
    }

    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    /// Works whose title, author or alias match every word of the query, best first. `"a phrase"` in
    /// quotes must be there as it is, a `-word` must not. An empty query returns every work the
    /// filter accepts. If the query is an ID, that work
    /// comes first, and alone if it is written as `owr-11`.
    pub fn search(&self, query: &str, filter: &Filter) -> Vec<&Work> {
        let keys = self.keys.get_or_init(|| self.works.iter().map(Keys::new).collect());
        let files = if filter.saved { self.saved_files() } else { HashSet::new() };
        let saved = |w: &Work| {
            w.sources.iter().any(|e| e.checksum_sha256.as_ref().is_some_and(|s| files.contains(s)))
        };
        let find = |query: &str| search(&self.works, keys, query, filter, saved);
        let mut hits = find(query);
        if let Ok(named) = self.work(query) {
            if find("").iter().any(|w| w.id == named.id) {
                if query.trim().to_lowercase().starts_with("owr-") {
                    return vec![named];
                }
                hits.retain(|w| w.id != named.id);
                hits.insert(0, named);
            }
        }
        hits
    }

    /// Checksums of the texts on this computer.
    fn saved_files(&self) -> HashSet<String> {
        let files = fs::read_dir(self.home.join("files")).into_iter().flatten().flatten();
        files.filter_map(|f| f.file_name().into_string().ok()).collect()
    }

    /// Finds a work by ID (`owr-000001`, `owr-1` or just `1`), slug or upstream ID.
    pub fn work(&self, key: &str) -> Result<&Work> {
        let key = key.trim();
        let id = key.to_lowercase();
        let id = match fold(id.strip_prefix("owr-").unwrap_or(&id)).parse::<u32>() {
            Ok(number) => format!("owr-{number:06}"),
            Err(_) => id,
        };
        self.works
            .iter()
            .find(|w| {
                w.id == id || w.slug == id || w.sources.iter().any(|s| s.upstream_id.as_deref() == Some(key))
            })
            .ok_or_else(|| Error::NotFound(format!("no work with ID \"{key}\"")))
    }

    /// An edition of a work by its number, counted from 1. The default is the first one with a text.
    pub fn edition<'a>(&self, work: &'a Work, number: Option<usize>) -> Result<&'a Edition> {
        match number {
            Some(n) => n.checked_sub(1).and_then(|i| work.sources.get(i)).ok_or_else(|| {
                Error::NotFound(format!("{} has editions 1 to {}, not {n}", work.id, work.sources.len()))
            }),
            None => work
                .sources
                .iter()
                .find(|s| s.layer == "text")
                .or(work.sources.first())
                .ok_or_else(|| Error::NotFound(format!("{} has no editions", work.id))),
        }
    }

    /// The edition an upstream ID stands for, such as `tlg0012.tlg001.perseus-eng3`.
    pub fn named_edition<'a>(&self, work: &'a Work, key: &str) -> Option<&'a Edition> {
        work.sources.iter().find(|s| s.upstream_id.as_deref() == Some(key.trim()))
    }

    /// The first edition in a language.
    pub fn edition_in<'a>(&self, work: &'a Work, language: &str) -> Result<&'a Edition> {
        work.sources.iter().find(|s| s.language == language).ok_or_else(|| {
            let known = work.languages.join(", ");
            Error::NotFound(format!("{} is not there in \"{language}\"; there is: {known}", work.id))
        })
    }

    /// Works that point to this one, with the kind of relation.
    pub fn related_to<'a>(&'a self, work: &Work) -> Vec<(&'a str, &'a Work)> {
        self.works
            .iter()
            .flat_map(|w| w.relations.iter().map(move |r| (r, w)))
            .filter(|(r, _)| r.target == work.id)
            .map(|(r, w)| (r.kind.as_str(), w))
            .collect()
    }

    /// Returns the file of an edition, downloading it on first use. Its checksum is always verified.
    pub fn fetch(&self, edition: &Edition) -> Result<PathBuf> {
        let Some(sum) = &edition.checksum_sha256 else {
            return Err(Error::Invalid(
                "this edition has no checksum, so it cannot be downloaded safely".into(),
            ));
        };
        if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Invalid("this edition has an invalid checksum".into()));
        }
        let file = self.home.join("files").join(sum);
        if fs::read(&file).is_ok_and(|data| sha256(&data) == *sum) {
            return Ok(file);
        }
        let hosted = edition.path.as_ref().map(|path| format!("{RAW}/{path}"));
        let mut failure = Error::NotFound("this edition has no download address".into());
        for url in hosted.iter().chain(&edition.external_url) {
            match download(url) {
                Ok(data) if sha256(&data) == *sum => {
                    write_atomic(&file, &data)?;
                    return Ok(file);
                }
                Ok(_) => failure = Error::Checksum(format!("{url} does not match its published checksum")),
                Err(e) => failure = e,
            }
        }
        Err(failure)
    }

    /// The text of an edition as passages, ready for [`export`](crate::export()).
    pub fn read(&self, edition: &Edition) -> Result<Vec<Block>> {
        if edition.format != "TEI" {
            return Err(Error::Invalid(format!(
                "{} files cannot be converted; use get for the original file",
                edition.format
            )));
        }
        let data = fs::read(self.fetch(edition)?)?;
        let source =
            std::str::from_utf8(&data).map_err(|_| Error::Invalid("the text is not valid UTF-8".into()))?;
        let mut blocks = Vec::new();
        tei::read(source, &mut blocks)?;
        match blocks.is_empty() {
            true => Err(Error::Invalid("there is no running text in this edition".into())),
            false => Ok(blocks),
        }
    }

    /// Downloads the latest catalog. Returns `true` if it is newer than the one in use.
    #[cfg(feature = "net")]
    pub fn update(&mut self) -> Result<bool> {
        let latest = String::from_utf8_lossy(&download(&format!("{RAW}/VERSION"))?).trim().to_owned();
        if parts(&latest).is_none() {
            return Err(Error::Network("the catalog server sent an invalid version number".into()));
        }
        if !newer(&latest, &self.version) {
            return Ok(false);
        }
        let base = format!("{RELEASES}/v{latest}");
        let sums = String::from_utf8_lossy(&download(&format!("{base}/SHA256SUMS"))?).into_owned();
        let get = |name: &str| -> Result<Vec<u8>> {
            let data = download(&format!("{base}/{name}"))?;
            let sum = sha256(&data);
            match sums.lines().any(|l| l.split_whitespace().eq([sum.as_str(), name])) {
                true => Ok(data),
                false => Err(Error::Checksum(format!("{name} does not match its published checksum"))),
            }
        };
        let (index, sources) = (get("index.json")?, get("sources.json")?);
        let fresh = Library::from_json(self.home.clone(), &latest, &index, &sources)?;
        let folder = self.home.join("catalog");
        write_atomic(&folder.join(&latest).join("index.json"), &index)?;
        write_atomic(&folder.join(&latest).join("sources.json"), &sources)?;
        write_atomic(&folder.join("VERSION"), latest.as_bytes())?;
        *self = fresh;
        Ok(true)
    }
}

#[cfg(feature = "net")]
use crate::net::download;

#[cfg(not(feature = "net"))]
fn download(url: &str) -> Result<Vec<u8>> {
    Err(Error::Network(format!("built without network support, cannot download {url}")))
}

fn unpack(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    GzDecoder::new(data).read_to_end(&mut out)?;
    Ok(out)
}

fn sha256(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let numbers: Vec<u32> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    numbers.try_into().ok()
}

fn newer(version: &str, than: &str) -> bool {
    parts(version) > parts(than)
}

fn write_atomic(file: &Path, data: &[u8]) -> Result<()> {
    let folder = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let part = folder.join(format!("{name}.{}.part", std::process::id()));
    fs::write(&part, data)?;
    fs::rename(&part, file).inspect_err(|_| drop(fs::remove_file(&part)))?;
    Ok(())
}
