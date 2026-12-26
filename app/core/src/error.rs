use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// What can go wrong here. `to_string` gives a text fit to show.
#[derive(Debug)]
pub enum Error {
    /// A film or folder could not be read.
    File(std::io::Error),
    /// The store could not be read or written.
    Store(rusqlite::Error),
    /// The store was written by a newer version of the app. It is left untouched.
    NewerStore,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File(e) if e.kind() == std::io::ErrorKind::NotFound => {
                write!(f, "The file is not there.")
            }
            Error::File(e) => write!(f, "The file could not be read: {e}"),
            Error::Store(e) => write!(f, "The saved places could not be used: {e}"),
            Error::NewerStore => write!(f, "The saved places come from a newer version of ScoutVision."),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::File(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Store(e)
    }
}
