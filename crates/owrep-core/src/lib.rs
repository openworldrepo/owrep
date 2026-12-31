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
mod compare;
mod document;
mod error;
mod export;
mod library;
#[cfg(feature = "net")]
mod net;
mod pdf;
mod places;
mod plain;
mod search;
mod tei;
mod text;

pub use catalog::{Edition, Relation, Source, Work};
pub use cite::{Citation, Cited, Day, Line, Spot, Style};
pub use compare::{count_words, stands_alone, Alignment, Row, Stretch};
pub use document::{Document, Manner, Paper, Pointer};
pub use error::Error;
pub use export::{escape, export, ExportOptions, Format};
pub use library::{default_home, parse_files, Library, SEPARATOR};
#[cfg(feature = "net")]
pub use net::download;
pub use places::{addresses, set_aside, worth_waiting};
pub use search::{fold, Centuries, Filter, Sort};
pub use text::{Block, Kind, Part};

pub type Result<T> = std::result::Result<T, Error>;
