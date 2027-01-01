use std::io::Write;

use oopsback_core::Error;

/// One deleted file found by a `FileSystemReader`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedEntry {
    /// Meaningful only to the reader that produced it (for example a
    /// directory-entry position). Used to ask that reader for the file.
    pub id: u64,
    /// The name as found on the disk. UNTRUSTED: it can contain `..`, `\`,
    /// drive letters or reserved names. Never use it as a path directly;
    /// see docs/THREAT_MODEL.md.
    pub name: String,
    /// The size the disk claims. UNTRUSTED: it can be larger than the disk.
    pub size: u64,
}

/// The stable interface every file-system format (FAT32, exFAT, NTFS)
/// implements. The rest of the app only talks to this trait, so a new
/// format can be added without changing anything else.
///
/// Implementations must treat all disk data as untrusted: check every size
/// and offset (see `oopsback_core::checked_range`) and return an error
/// instead of panicking.
pub trait FileSystemReader {
    /// Short display name of the format, such as "FAT32".
    fn format_name(&self) -> &'static str;

    /// Lists the deleted files that still have an entry on the disk.
    fn list_deleted(&mut self) -> Result<Vec<DeletedEntry>, Error>;

    /// Writes the recoverable bytes of `entry` into `out` and returns how
    /// many bytes were written. The data may be partly or fully overwritten;
    /// this is never a promise that the file is intact.
    ///
    /// `out` is chosen by the caller, who must have already checked that it
    /// is not on the source disk (`check_output_not_on_source`).
    fn recover_to(&mut self, entry: &DeletedEntry, out: &mut dyn Write) -> Result<u64, Error>;
}
