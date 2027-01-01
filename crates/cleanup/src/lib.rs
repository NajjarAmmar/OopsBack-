//! Safe deletion of a file and its other copies.
//!
//! This is the only crate that will ever delete anything, and it is kept
//! apart from `recovery` so that the recovery code cannot gain delete powers.
//! Skeleton only: nothing here deletes yet. Planned for roadmap step 2.

#![forbid(unsafe_code)]

mod protected;

use std::path::Path;

use oopsback_core::Error;

pub use protected::is_protected_path;

/// Will move `file` and its identical copies to the Recycle Bin (the
/// default), after the safety checks in docs/REQUIREMENTS.md.
pub fn remove_file_and_copies(_file: &Path) -> Result<(), Error> {
    Err(Error::NotImplemented("clean"))
}
