use std::fmt;

/// The one error type shared by all crates, so the CLI (and later the GUI)
/// only has to know how to show one kind of error.
///
/// We write it by hand instead of using a helper crate such as `thiserror`,
/// to keep `core` free of dependencies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A planned feature that does not exist yet. Holds the feature name.
    NotImplemented(&'static str),

    /// A size or offset read from untrusted data points outside the data.
    /// This is the normal result of a damaged or hostile disk, not a bug.
    OutOfBounds { offset: u64, len: u64, total: u64 },

    /// A safety rule stopped the operation. Holds a reason for the user.
    Refused(&'static str),

    /// An operating-system I/O error. We keep only the kind, so that
    /// `Error` stays cheap to copy and compare in tests.
    Io(std::io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotImplemented(feature) => write!(f, "{feature} is not implemented yet"),
            Error::OutOfBounds { offset, len, total } => write!(
                f,
                "data is damaged: {len} bytes at offset {offset} is outside the {total}-byte source"
            ),
            Error::Refused(reason) => write!(f, "refused for your safety: {reason}"),
            Error::Io(kind) => write!(f, "input/output error: {kind}"),
        }
    }
}

impl std::error::Error for Error {}

// Lets the `?` operator turn an I/O error into our Error automatically.
impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Io(err.kind())
    }
}
