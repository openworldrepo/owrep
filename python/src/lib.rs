use std::path::PathBuf;

use owrep::app::shortcut::{set_launcher, Launcher};
use owrep_core::{
    default_home, export, Cited, Day, Edition, Error, ExportOptions, Filter, Format, Library, Result, Spot,
    Style, Work,
};
use pyo3::exceptions::{PyConnectionError, PyLookupError, PyOSError, PyValueError};
use pyo3::prelude::*;

fn to_py(e: Error) -> PyErr {
    let message = e.to_string();
    match e {
        Error::NotFound(_) => PyLookupError::new_err(message),
        Error::Network(_) | Error::Checksum(_) => PyConnectionError::new_err(message),
        Error::Io(_) => PyOSError::new_err(message),
        _ => PyValueError::new_err(message),
    }
}

fn library() -> PyResult<Library> {
    Library::open(default_home()).map_err(to_py)
}

fn json(value: &impl serde::Serialize) -> PyResult<String> {
    serde_json::to_string(value).map_err(|e| to_py(e.into()))
}

/// The edition asked for by number, by language or by its own ID.
fn choose<'a>(
    library: &'a Library,
    key: &str,
    edition: Option<usize>,
    language: Option<&str>,
) -> Result<(&'a Work, &'a Edition)> {
    let work = library.work(key)?;
    match (edition, language, library.named_edition(work, key)) {
        (None, Some(language), _) => Ok((work, library.edition_in(work, language)?)),
        (None, None, Some(edition)) => Ok((work, edition)),
        _ => Ok((work, library.edition(work, edition)?)),
    }
}

/// `python` is the interpreter that a shortcut has to start.
#[pyfunction]
fn main(py: Python<'_>, args: Vec<String>, python: PathBuf) -> u8 {
    if !python.as_os_str().is_empty() {
        owrep::upgrade::set_python(&python);
        let args = ["-m", "owrep", "app", "--from-shortcut"].map(Into::into).to_vec();
        set_launcher(Launcher { program: python, args, in_menu: false });
    }
    py.detach(|| owrep::run(args))
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn search(
    query: &str,
    category: Option<String>,
    region: Option<String>,
    language: Option<String>,
    author: Option<String>,
    source: Option<String>,
    title: Option<String>,
    imprint: Option<String>,
    century: Option<String>,
    saved: bool,
    sort: &str,
) -> PyResult<String> {
    let century = century.map(|c| c.parse()).transpose().map_err(to_py)?;
    let sort = sort.parse().map_err(to_py)?;
    let filter = Filter { category, region, language, author, source, title, imprint, century, saved, sort };
    json(&library()?.search(query, &filter))
}

#[pyfunction]
fn work(key: &str) -> PyResult<String> {
    json(library()?.work(key).map_err(to_py)?)
}

#[pyfunction]
fn sources() -> PyResult<String> {
    json(&library()?.sources())
}

#[pyfunction]
fn fetch(py: Python<'_>, key: &str, edition: Option<usize>, language: Option<String>) -> PyResult<PathBuf> {
    let library = library()?;
    let (_, edition) = choose(&library, key, edition, language.as_deref()).map_err(to_py)?;
    py.detach(|| library.fetch(edition)).map_err(to_py)
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn convert(
    py: Python<'_>,
    key: &str,
    format: &str,
    edition: Option<usize>,
    language: Option<String>,
    links: bool,
    ids: bool,
    pages: bool,
    notes: bool,
) -> PyResult<String> {
    let format: Format = format.parse().map_err(to_py)?;
    let library = library()?;
    let (work, edition) = choose(&library, key, edition, language.as_deref()).map_err(to_py)?;
    py.detach(|| {
        let blocks = library.read(edition)?;
        let mut out = Vec::new();
        let options = ExportOptions { links, ids, pages, notes };
        export(&mut out, format, work, edition, library.source(&edition.source_id), &blocks, options)?;
        String::from_utf8(out).map_err(|e| Error::Invalid(e.to_string()))
    })
    .map_err(to_py)
}

/// The citation for the text and the entry for the bibliography.
#[pyfunction]
fn cite(
    key: &str,
    style: &str,
    page: Option<&str>,
    number: Option<String>,
    names: &str,
    edition: Option<usize>,
    language: Option<&str>,
) -> PyResult<(String, String)> {
    let style: Style = style.parse().map_err(to_py)?;
    let spot = match page {
        Some(page) => page.parse().map_err(to_py)?,
        None => Spot { label: number, ..Spot::default() },
    };
    let library = library()?;
    let (work, edition) = choose(&library, key, edition, language).map_err(to_py)?;
    let cited = Cited { work, edition, source: library.source(&edition.source_id), names };
    let citation = cited.cite(style, &spot, Day::today());
    Ok((citation.note.to_string(), citation.entry.to_string()))
}

#[pyfunction]
fn update(py: Python<'_>) -> PyResult<(bool, String)> {
    let mut library = library()?;
    let changed = py.detach(|| library.update()).map_err(to_py)?;
    Ok((changed, library.version().to_owned()))
}

#[pymodule]
fn _owrep(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(main, m)?)?;
    m.add_function(wrap_pyfunction!(search, m)?)?;
    m.add_function(wrap_pyfunction!(work, m)?)?;
    m.add_function(wrap_pyfunction!(sources, m)?)?;
    m.add_function(wrap_pyfunction!(fetch, m)?)?;
    m.add_function(wrap_pyfunction!(convert, m)?)?;
    m.add_function(wrap_pyfunction!(cite, m)?)?;
    m.add_function(wrap_pyfunction!(update, m)?)
}
