//! Core of [Open World Repo](https://openworldrepo.com): a catalog of the world's written heritage,
//! search across scripts and spellings, verified downloads and export to common formats.
//!
//! A copy of the catalog is built in, so search works offline.
//!
//! ```
//! use owrep_core::{Filter, Library};
//!
//! let library = Library::open("/tmp/owrep-doc")?;
//! let hits = library.search("ilyada", &Filter::default());
//! assert_eq!(hits[0].slug, "homer-iliad");
//! # Ok::<(), owrep_core::Error>(())
//! ```

#![warn(rust_2018_idioms)]

mod catalog;
mod cite;
mod error;
mod export;
mod library;
#[cfg(feature = "net")]
mod net;
mod search;
mod tei;
mod text;

pub use catalog::{Edition, Relation, Source, Work};
pub use cite::{Citation, Cited, Day, Line, Spot, Style};
pub use error::Error;
pub use export::{escape, export, ExportOptions, Format};
pub use library::{default_home, Library};
pub use search::{fold, Centuries, Filter, Sort};
pub use text::{Block, Kind, Part};

pub type Result<T> = std::result::Result<T, Error>;

/// Reads a TEI file into passages, ready for [`export`](export()).
pub fn parse(source: &str) -> Result<Vec<Block>> {
    let mut blocks = Vec::new();
    tei::read(source, &mut blocks)?;
    Ok(blocks)
}
