//! Moves the extra copies of a file into quarantine, and back.
//!
//! Nothing in OopsBack deletes a user's file. This is the only crate that may
//! even move one, and it is kept apart from `recovery` for that reason.
//!
//! `preview` only reads. `execute` checks each file again and then moves it into
//! the `Quarantine`. See docs/adr/0002-quarantine.md.

#![forbid(unsafe_code)]
// Tests may delete their own files. See clippy.toml.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod cloud;
mod execute;
mod location;
mod plan;
mod protected;
mod quarantine;
mod risky;

#[cfg(test)]
mod quarantine_tests;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use oopsback_scan::{AttributeReader, Reason, Stopped};

pub use execute::{Outcome, execute};
pub use plan::{FileCopy, Plan, PlannedFile, Warning, preview};
pub use protected::is_protected_path;
pub use quarantine::{Contents, Item, Quarantine, RestoreError};

/// Why a file must not be moved. Whenever we cannot tell, we refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Windows could not give the final path. Holds its message.
    Unresolvable(String),
    /// The path is itself a link, so it is not a copy of anything.
    Link,
    /// In a system or program folder, or in a place we do not understand.
    Protected,
    /// A program, or a file that runs or installs something.
    ProgramFile,
    /// Inside AppData, .git or node_modules.
    ToolFolder,
    /// Next to a program, so it probably belongs to it.
    ProgramFolder,
    /// Already in quarantine.
    InQuarantine,
    OnlineOnly,
    /// Unreadable, vanished or changed.
    Unverified(Reason),
    /// A hard link to the file we keep. Moving it gains nothing.
    SameFileAsKept,
    /// Not byte-for-byte the same as the file we keep.
    DifferentContent,
    /// The path now leads somewhere else, or to another file.
    Moved,
    /// Another name of the same file was refused. Holds that name.
    OtherNameRefused(PathBuf),
    /// The move itself failed. Holds the message.
    MoveFailed(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Unresolvable(why) => write!(f, "its real location is unknown: {why}"),
            Refusal::Link => write!(f, "this is a link, not a file"),
            Refusal::Protected => write!(
                f,
                "protected: a system, program or settings folder, a network location, \
                 or a path OopsBack does not fully understand"
            ),
            Refusal::ProgramFile => write!(f, "a program or installer file"),
            Refusal::ToolFolder => write!(f, "inside AppData, .git or node_modules"),
            Refusal::ProgramFolder => {
                write!(
                    f,
                    "next to a program (.exe or .dll), so it may belong to it"
                )
            }
            Refusal::InQuarantine => write!(f, "already in the OopsBack quarantine"),
            Refusal::OnlineOnly => write!(f, "online-only, so its content cannot be checked"),
            Refusal::Unverified(reason) => write!(f, "{reason}"),
            Refusal::SameFileAsKept => write!(f, "the same file as the one to keep"),
            Refusal::DifferentContent => write!(f, "its content is different"),
            Refusal::Moved => write!(f, "the path no longer leads to the same file"),
            Refusal::OtherNameRefused(_) => write!(f, "another name of this file was refused"),
            Refusal::MoveFailed(why) => write!(f, "{why}"),
        }
    }
}

impl From<Stopped> for Refusal {
    fn from(why: Stopped) -> Self {
        match why {
            Stopped::OnlineOnly => Refusal::OnlineOnly,
            Stopped::Problem(reason) => Refusal::Unverified(reason),
        }
    }
}

/// The questions we ask about a path. Tests replace them, because their temp
/// folders are inside AppData, which is protected.
struct Checks<'a> {
    attributes: AttributeReader<'a>,
    is_protected: &'a dyn Fn(&Path) -> bool,
    is_cloud: &'a dyn Fn(&Path) -> bool,
    in_tool_folder: &'a dyn Fn(&Path) -> bool,
    is_downloads_or_desktop: &'a dyn Fn(&Path) -> bool,
}

/// Runs `work` with the real checks.
fn with_real_checks<T>(work: impl FnOnce(&Checks) -> T) -> T {
    let roots = cloud::known_roots();
    work(&Checks {
        attributes: &oopsback_scan::windows_attributes,
        is_protected: &is_protected_path,
        is_cloud: &|path| cloud::is_cloud_path(path, &roots),
        in_tool_folder: &risky::in_tool_folder,
        is_downloads_or_desktop: &risky::is_downloads_or_desktop,
    })
}
