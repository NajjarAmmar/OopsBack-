//! Read-only recovery of deleted files from USB drives and SD cards.
//!
//! The rule for this crate: it can READ the drive being scanned, and
//! nothing else. There is no function here that writes to the source.
//! Recovered bytes only go to a `Write` target that the caller provides,
//! and the caller must first pass `check_output_not_on_source`.
//!
//! Skeleton only. FAT32, then exFAT and NTFS, will be added later as
//! implementations of `FileSystemReader` (roadmap steps 4 and 5).

#![forbid(unsafe_code)]

mod disk_guard;
mod reader;
mod source;

use std::path::Path;

use oopsback_core::Error;

pub use disk_guard::{DiskIdentity, PhysicalDiskId, check_output_not_on_source};
pub use reader::{DeletedEntry, FileSystemReader};
pub use source::{MemorySource, SectorSource};

/// Will scan `source` for deleted files and save them into `output`.
pub fn recover_deleted_files(_source: &Path, _output: &Path) -> Result<(), Error> {
    Err(Error::NotImplemented("recover"))
}
