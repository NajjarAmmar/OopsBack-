//! Find files with identical content. Read-only: it only reports duplicates;
//! deleting them is the job of the `cleanup` crate.
//!
//! How it works, cheapest step first:
//! 1. `walk` lists the files. No content is read.
//! 2. `compare` groups them by size, then by a hash of the first 16 KiB, and
//!    only then by a hash of the full content.
//! 3. Every result is checked once more, in case a file changed meanwhile.

#![forbid(unsafe_code)]

mod compare;
mod file_check;
mod walk;

#[cfg(test)]
mod tests;

use std::io;
use std::path::{Path, PathBuf};

use file_check::{AttributeReader, Stopped};
use oopsback_core::FileInfo;

/// What the caller can choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Ignore files smaller than this many bytes. 0 includes empty files.
    pub min_size: u64,
}

impl Default for Options {
    /// Skips empty files: they are all "identical", and deleting them frees nothing.
    fn default() -> Self {
        Options { min_size: 1 }
    }
}

/// One real file on the disk, which may have several names (hard links).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateFile {
    pub info: FileInfo,
    /// Hard links to this same file that we met. They are not extra copies.
    pub other_names: Vec<PathBuf>,
    /// True if the file also has names outside the scanned folders.
    /// Deleting every name we list would then free no space.
    pub has_names_elsewhere: bool,
}

/// A set of files whose content is byte-for-byte the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateGroup {
    /// Size of each file in the group (they are all equal).
    pub size: u64,
    /// Always two or more files.
    pub files: Vec<DuplicateFile>,
}

impl DuplicateGroup {
    /// Bytes freed by keeping one copy and deleting the others with all their
    /// listed names.
    pub fn reclaimable(&self) -> u64 {
        // One copy always stays, and a file with names elsewhere frees nothing.
        let can_free = self.files.iter().filter(|f| !f.has_names_elsewhere).count();
        let copies = can_free.min(self.files.len().saturating_sub(1));
        self.size.saturating_mul(copies as u64)
    }
}

/// Why a file or folder is missing from the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Locked, no permission, damaged and so on. Holds the message to show.
    Unreadable(String),
    /// It was there when we listed it, and gone when we came to read it.
    Vanished,
    /// Its size, modified time or identity changed during the scan.
    Changed,
}

/// A file or folder we had to leave out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub reason: Reason,
}

/// Everything one scan found, including what it skipped and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Largest reclaimable space first.
    pub groups: Vec<DuplicateGroup>,
    /// Starting folders used, after dropping any that lie inside another.
    pub folders_scanned: u64,
    /// Every file met, including the skipped ones counted below.
    pub files_scanned: u64,
    pub empty_files: u64,
    /// Smaller than `Options::min_size`, but not empty.
    pub small_files: u64,
    /// Content is only in the cloud. Reading it would start a download.
    pub online_only_files: u64,
    pub online_only_folders: u64,
    /// Symbolic links and junctions, which are never followed.
    pub links: u64,
    /// Extra names of files already counted. Only files that share their size
    /// with another file are checked for this.
    pub hard_links: u64,
    pub problems: Vec<Problem>,
}

impl Report {
    /// Space freed by keeping one copy from every group.
    pub fn reclaimable(&self) -> u64 {
        self.groups
            .iter()
            .fold(0, |sum, group| sum.saturating_add(group.reclaimable()))
    }

    fn problem(&mut self, path: &Path, reason: Reason) {
        let path = path.to_path_buf();
        self.problems.push(Problem { path, reason });
    }

    fn io_problem(&mut self, path: &Path, err: &io::Error) {
        self.problem(path, Reason::from_io(err));
    }

    fn stopped(&mut self, path: &Path, why: Stopped) {
        match why {
            Stopped::OnlineOnly => self.online_only_files += 1,
            Stopped::Problem(reason) => self.problem(path, reason),
        }
    }
}

impl Reason {
    fn from_io(err: &io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::NotFound => Reason::Vanished,
            _ => Reason::Unreadable(err.to_string()),
        }
    }
}

/// Looks for duplicates in the given folders and everything below them.
///
/// This returns no `Result`: one bad file must not hide the other findings,
/// so every failure is listed in `Report::problems` instead.
pub fn find_duplicates(folders: &[PathBuf], options: &Options) -> Report {
    find_with(folders, options, &file_check::windows_attributes)
}

/// The real work. Tests call this with a fake `attributes` function, because
/// a test cannot create a genuine OneDrive file.
fn find_with(folders: &[PathBuf], options: &Options, attributes: AttributeReader) -> Report {
    let mut report = Report::default();
    let files = walk::list_files(folders, options, attributes, &mut report);
    let groups = compare::group_identical(files, attributes, &mut report);
    report.groups = compare::confirm_unchanged(groups, attributes, &mut report);
    compare::sort_groups(&mut report.groups);
    report.problems.sort_by(|a, b| a.path.cmp(&b.path));
    report
}
