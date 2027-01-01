//! Shared types and errors for every OopsBack crate.
//!
//! This crate must never touch the disk. Keeping it pure means every other
//! crate can depend on it without gaining any power to read or change files.

// Also set in the workspace lints; repeated here so the rule still holds
// if this crate is ever built on its own or its Cargo.toml loses `[lints]`.
#![forbid(unsafe_code)]

mod error;
mod file_info;
mod range;

pub use error::Error;
pub use file_info::FileInfo;
pub use range::checked_range;
