use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// The work, edition or format asked for does not exist.
    NotFound(String),
    /// A download failed or the server refused it.
    Network(String),
    /// A file does not match its published checksum.
    Checksum(String),
    /// The request cannot be carried out as given.
    Invalid(String),
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotFound(m) | Error::Network(m) | Error::Checksum(m) | Error::Invalid(m) => f.write_str(m),
            Error::Io(e) => e.fmt(f),
            Error::Json(e) => write!(f, "the data cannot be read: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        if e.is_io() {
            Error::Io(e.into())
        } else {
            Error::Json(e)
        }
    }
}

impl From<csv::Error> for Error {
    fn from(e: csv::Error) -> Self {
        Error::Io(e.into())
    }
}
