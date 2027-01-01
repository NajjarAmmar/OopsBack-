//! Lists files without reading any content.

use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

use oopsback_core::FileInfo;

use crate::file_check::{AttributeReader, is_online_only};
use crate::{Problem, Reason};

/// The folder that holds quarantined files. `cleanup` creates it. Its name is
/// here because every scan must leave it out.
pub const QUARANTINE_FOLDER: &str = ".oopsback-quarantine";

/// `true` for a quarantine folder and everything inside it. Expects a real path.
pub fn is_in_quarantine(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case(QUARANTINE_FOLDER))
}

/// Every file below the given folders, and what was left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Files whose content is on this computer.
    pub files: Vec<FileInfo>,
    /// Files whose content is only in the cloud. Reading one would download it.
    pub online_only: Vec<FileInfo>,
    /// Starting folders used, after dropping any that lie inside another.
    pub folders_scanned: u64,
    /// Every file met, including online-only ones and ones with a problem.
    pub files_scanned: u64,
    /// Folders we did not enter, because even listing them could use the network.
    pub online_only_folders: u64,
    /// Symbolic links and junctions, which are never followed.
    pub links: u64,
    pub problems: Vec<Problem>,
}

impl Listing {
    fn problem(&mut self, path: &Path, reason: Reason) {
        self.problems.push(Problem::new(path, reason));
    }

    fn io_problem(&mut self, path: &Path, err: &io::Error) {
        self.problem(path, Reason::from_io(err));
    }
}

/// Lists every file in `folders` and everything below them.
///
/// Use `windows_attributes` for `attributes`; only tests pass something else.
pub fn list_files(folders: &[PathBuf], attributes: AttributeReader) -> Listing {
    let mut listing = Listing::default();
    // Our own to-do list instead of a function that calls itself: this list
    // lives on the heap, so very deep folders cannot overflow the stack.
    let mut to_visit = starting_folders(folders, attributes, &mut listing);
    listing.folders_scanned = to_visit.len() as u64;

    while let Some(folder) = to_visit.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(err) => {
                listing.io_problem(&folder, &err);
                continue;
            }
        };
        for entry in entries {
            // On Windows this metadata comes with the folder listing, so the
            // file itself has not been opened yet.
            let listed = entry.and_then(|e| Ok((e.path(), e.metadata()?)));
            let (path, metadata) = match listed {
                Ok(listed) => listed,
                Err(err) => {
                    // A failing listing may return the same error for ever.
                    listing.io_problem(&folder, &err);
                    break;
                }
            };
            // `is_symlink` is true for junctions too.
            if metadata.is_symlink() {
                listing.links += 1;
                continue;
            }
            let online_only = is_online_only(attributes(&path, &metadata));
            if metadata.is_dir() {
                if is_in_quarantine(&path) {
                    continue;
                }
                if online_only {
                    listing.online_only_folders += 1;
                } else {
                    to_visit.push(path);
                }
                continue;
            }
            listing.files_scanned += 1;
            if online_only {
                listing.online_only.push(file_info(path, &metadata));
                continue;
            }
            // Ask again for this one file: for hard links, the size and time
            // in the folder listing can be out of date.
            match fs::symlink_metadata(&path) {
                Ok(fresh) if fresh.is_file() => listing.files.push(file_info(path, &fresh)),
                Ok(_) => listing.problem(&path, Reason::Changed),
                Err(err) => listing.io_problem(&path, &err),
            }
        }
    }
    listing
}

fn file_info(path: PathBuf, metadata: &Metadata) -> FileInfo {
    FileInfo {
        path,
        size: metadata.len(),
        modified: metadata.modified().ok(),
    }
}

/// Checks the folders the user typed, and drops any that lie inside another
/// one, so that no file is counted twice.
fn starting_folders(
    folders: &[PathBuf],
    attributes: AttributeReader,
    listing: &mut Listing,
) -> Vec<PathBuf> {
    let mut real_paths = Vec::new();
    for folder in folders {
        match real_path(folder, attributes, listing) {
            Ok(path) => real_paths.extend(path),
            Err(reason) => listing.problem(folder, reason),
        }
    }
    // Sorting puts a folder directly before everything inside it, so comparing
    // with the last one kept is enough.
    real_paths.sort();
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in real_paths {
        // `starts_with` compares whole names: `C:\ab` is not inside `C:\a`.
        if !kept.last().is_some_and(|parent| path.starts_with(parent)) {
            kept.push(path);
        }
    }
    kept
}

/// The full path as Windows knows it. This removes `..`, short names and
/// differences in case, so two spellings of one folder become equal. It also
/// allows paths longer than the old 260-character limit.
fn real_path(
    folder: &Path,
    attributes: AttributeReader,
    listing: &mut Listing,
) -> Result<Option<PathBuf>, Reason> {
    let message = |text: &str| Reason::Unreadable(text.to_string());
    let metadata = fs::symlink_metadata(folder).map_err(|err| match Reason::from_io(&err) {
        // It was never there, so "vanished during the scan" would mislead.
        Reason::Vanished => message("folder not found"),
        other => other,
    })?;
    if metadata.is_symlink() {
        return Err(message("this is a link, and links are not followed"));
    }
    if !metadata.is_dir() {
        return Err(message("this is not a folder"));
    }
    if is_online_only(attributes(folder, &metadata)) {
        listing.online_only_folders += 1;
        return Ok(None);
    }
    let path = fs::canonicalize(folder).map_err(|err| Reason::from_io(&err))?;
    if is_in_quarantine(&path) {
        return Err(message(
            "this is the OopsBack quarantine, which is never scanned",
        ));
    }
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RECALL_ON_DATA_ACCESS, windows_attributes};

    #[test]
    fn quarantine_folders_are_never_listed() {
        let temp = tempfile::tempdir().unwrap();
        // Windows ignores case, so we must too.
        let hidden = temp.path().join(".OopsBack-Quarantine");
        fs::create_dir_all(hidden.join("3f9a1c07")).unwrap();
        fs::write(hidden.join("3f9a1c07").join("file"), b"hello").unwrap();
        fs::write(temp.path().join("normal"), b"hello").unwrap();

        let listing = list_files(&[temp.path().to_path_buf()], &windows_attributes);
        assert!(matches!(listing.files.as_slice(), [f] if f.path.ends_with("normal")));

        // Nor when asked for directly, or from a folder inside it.
        for folder in [hidden.clone(), hidden.join("3f9a1c07")] {
            let listing = list_files(&[folder], &windows_attributes);
            assert_eq!(listing.files, []);
            assert_eq!(listing.problems.len(), 1);
        }
    }

    #[test]
    fn local_and_online_only_files_are_listed_apart() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("local"), b"hello").unwrap();
        fs::write(temp.path().join("cloud"), b"hello, cloud").unwrap();
        let fake = |path: &Path, metadata: &Metadata| {
            let cloud = path.ends_with("cloud");
            windows_attributes(path, metadata) | if cloud { RECALL_ON_DATA_ACCESS } else { 0 }
        };

        let listing = list_files(&[temp.path().to_path_buf()], &fake);
        assert_eq!(listing.files_scanned, 2);
        assert_eq!(listing.problems, []);
        assert!(matches!(listing.files.as_slice(), [f] if f.size == 5));
        // The size is known from the folder listing, without a download.
        assert!(matches!(listing.online_only.as_slice(), [f] if f.size == 12));
    }
}
