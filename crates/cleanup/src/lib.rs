//! Safe deletion of the extra copies of a file.
//!
//! This is the only crate that may ever delete anything, and it is kept apart
//! from `recovery` so that the recovery code cannot gain delete powers.
//!
//! `preview` only reads. `execute` checks each file again and then hands it to
//! a `Deleter`. The real one, `RecycleBin`, is switched off: it is only built
//! with the `recycle-bin` feature. G6 in docs/THREAT_MODEL.md explains why.

#![forbid(unsafe_code)]

mod cloud;
mod execute;
mod location;
mod plan;
mod protected;
#[cfg(feature = "recycle-bin")]
mod recycle_bin;
mod risky;
mod streams;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use oopsback_scan::{AttributeReader, Reason, Stopped};

pub use execute::{Deleter, Outcome, VerifiedCopy, execute};
pub use plan::{FileCopy, Plan, PlannedFile, Warning, preview};
pub use protected::is_protected_path;
#[cfg(feature = "recycle-bin")]
pub use recycle_bin::RecycleBin;
use streams::Streams;

/// Why a file must not be deleted. Whenever we cannot tell, we refuse.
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
    /// It carries alternate data streams, which we do not compare.
    ExtraData,
    /// We could not find out whether it carries any.
    ExtraDataUnknown,
    OnlineOnly,
    /// Unreadable, vanished or changed.
    Unverified(Reason),
    /// A hard link to the file we keep. Deleting it frees nothing.
    SameFileAsKept,
    /// Not byte-for-byte the same as the file we keep.
    DifferentContent,
    /// The path now leads somewhere else, or to another file.
    Moved,
    /// Another name of the same file was refused. Holds that name.
    OtherNameRefused(PathBuf),
    /// The delete itself failed. Holds the message.
    DeleteFailed(String),
    /// Windows said it was recycled, or failed, but the file was deleted for good.
    DeletedForGood,
    /// Not tried, because an earlier file was deleted for good.
    Stopped,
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
            Refusal::ExtraData => write!(f, "has hidden extra data (alternate data streams)"),
            Refusal::ExtraDataUnknown => {
                write!(
                    f,
                    "could not check for hidden extra data (alternate data streams)"
                )
            }
            Refusal::OnlineOnly => write!(f, "online-only, so its content cannot be checked"),
            Refusal::Unverified(reason) => write!(f, "{reason}"),
            Refusal::SameFileAsKept => write!(f, "the same file as the one to keep"),
            Refusal::DifferentContent => write!(f, "its content is different"),
            Refusal::Moved => write!(f, "the path no longer leads to the same file"),
            Refusal::OtherNameRefused(_) => write!(f, "another name of this file was refused"),
            Refusal::DeleteFailed(why) => write!(f, "{why}"),
            Refusal::DeletedForGood => write!(
                f,
                "WARNING: it is gone, but not in the Recycle Bin. The kept file has the same content"
            ),
            Refusal::Stopped => write!(f, "not tried, because of the warning above"),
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
    streams: &'a dyn Fn(&[PathBuf]) -> Vec<Streams>,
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
        streams: &streams::check,
    })
}
