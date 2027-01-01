//! The real Recycle Bin. ONLY BUILT WITH THE `recycle-bin` FEATURE, which is
//! off. See G6 in docs/THREAT_MODEL.md before turning it on.

use std::io;

use crate::{Deleter, VerifiedCopy};

/// Moves files to the Windows Recycle Bin.
///
/// `trash` 5.4.2 uses `ITransferSource::RecycleItem`. Older versions used a
/// call that deletes for good when a file cannot be recycled, so the version
/// is pinned exactly. Never change it without reading the new source.
#[derive(Debug, Default)]
pub struct RecycleBin;

impl Deleter for RecycleBin {
    fn recycle(&mut self, copy: &VerifiedCopy) -> io::Result<()> {
        trash::delete(copy.path()).map_err(|err| match err {
            trash::Error::Os { description, .. } | trash::Error::Unknown { description } => {
                io::Error::other(description)
            }
            other => io::Error::other(format!("{other:?}")),
        })
    }
}
