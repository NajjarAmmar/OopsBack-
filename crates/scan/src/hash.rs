use std::io::{self, Read};

pub use blake3::Hash;
use blake3::Hasher;
use oopsback_core::FileInfo;

use crate::Reason;
use crate::file_check::{self, OpenFile, Stopped};

/// Hashes the first `len` bytes of a file that was just opened, or the whole
/// file if it is shorter.
pub fn hash_start(expected: &FileInfo, open: &mut OpenFile, len: u64) -> Result<Hash, Stopped> {
    let wanted = len.min(expected.size);
    let hash = hash_exactly(&mut open.file, wanted)?;
    file_check::still_unchanged(expected, open)?;
    // Too few bytes means the file was cut short while we were reading it.
    hash.ok_or(Stopped::Problem(Reason::Changed))
}

/// Hashes exactly `len` bytes, or returns `None` if there are fewer.
fn hash_exactly(source: impl Read, len: u64) -> io::Result<Option<Hash>> {
    let mut hasher = Hasher::new();
    // `update_reader` reads in small chunks, so memory use stays the same for
    // any file size. `take` stops us chasing a file that keeps growing.
    hasher.update_reader(source.take(len))?;
    Ok((hasher.count() == len).then(|| hasher.finalize()))
}
