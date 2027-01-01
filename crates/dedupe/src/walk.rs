//! Lists files without reading any content.

use std::fs;
use std::path::{Path, PathBuf};

use oopsback_core::FileInfo;

use crate::file_check::{AttributeReader, is_online_only};
use crate::{Options, Reason, Report};

/// Returns every file below `folders` worth comparing. Everything else is
/// counted in `report`.
pub fn list_files(
    folders: &[PathBuf],
    options: &Options,
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<FileInfo> {
    let mut files = Vec::new();
    // Our own to-do list instead of a function that calls itself: this list
    // lives on the heap, so very deep folders cannot overflow the stack.
    let mut to_visit = starting_folders(folders, attributes, report);
    report.folders_scanned = to_visit.len() as u64;

    while let Some(folder) = to_visit.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(err) => {
                report.io_problem(&folder, &err);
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
                    report.io_problem(&folder, &err);
                    break;
                }
            };
            // `is_symlink` is true for junctions too.
            if metadata.is_symlink() {
                report.links += 1;
                continue;
            }
            let online_only = is_online_only(attributes(&path, &metadata));
            if metadata.is_dir() {
                if online_only {
                    report.online_only_folders += 1;
                } else {
                    to_visit.push(path);
                }
                continue;
            }
            report.files_scanned += 1;
            if online_only {
                report.online_only_files += 1;
                continue;
            }
            files.extend(local_file(path, options, report));
        }
    }
    files
}

/// Decides whether a file that is on this computer is worth comparing.
fn local_file(path: PathBuf, options: &Options, report: &mut Report) -> Option<FileInfo> {
    // Ask again for this one file: for hard links, the size and time in the
    // folder listing can be out of date.
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(err) => {
            report.io_problem(&path, &err);
            return None;
        }
    };
    if !metadata.is_file() {
        report.problem(&path, Reason::Changed);
        return None;
    }
    let size = metadata.len();
    if size < options.min_size {
        if size == 0 {
            report.empty_files += 1;
        } else {
            report.small_files += 1;
        }
        return None;
    }
    Some(FileInfo {
        path,
        size,
        modified: metadata.modified().ok(),
    })
}

/// Checks the folders the user typed, and drops any that lie inside another
/// one, so that no file is counted twice.
fn starting_folders(
    folders: &[PathBuf],
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<PathBuf> {
    let mut real_paths = Vec::new();
    for folder in folders {
        match real_path(folder, attributes, report) {
            Ok(path) => real_paths.extend(path),
            Err(reason) => report.problem(folder, reason),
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
    report: &mut Report,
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
        report.online_only_folders += 1;
        return Ok(None);
    }
    let path = fs::canonicalize(folder).map_err(|err| Reason::from_io(&err))?;
    Ok(Some(path))
}
