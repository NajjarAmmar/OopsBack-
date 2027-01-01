//! Finds the copies of one chosen file.

use std::fs;
use std::path::{Path, PathBuf};

use oopsback_core::{Error, FileInfo};
use oopsback_scan::{AttributeReader, is_online_only, windows_attributes};

use crate::{DuplicateFile, Options, Report, compare, walk};

/// The chosen file and its identical copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copies {
    /// The chosen file. Its hard links are in `other_names`, never in `copies`.
    pub file: DuplicateFile,
    pub copies: Vec<DuplicateFile>,
    /// What the scan met and skipped. `groups` is always empty here.
    pub report: Report,
}

/// Looks in `folders` for files with the same content as `file`.
pub fn find_copies(file: &Path, folders: &[PathBuf]) -> Result<Copies, Error> {
    find_copies_with(file, folders, &windows_attributes)
}

pub(crate) fn find_copies_with(
    file: &Path,
    folders: &[PathBuf],
    attributes: AttributeReader,
) -> Result<Copies, Error> {
    // The real path, in the same spelling the folder listing uses.
    let path = fs::canonicalize(file)?;
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file() {
        return Err(Error::Refused("the path to clean up must be a file"));
    }
    if is_online_only(attributes(&path, &metadata)) {
        return Err(Error::Refused(
            "this file is online-only, and comparing it would download it",
        ));
    }
    if metadata.len() == 0 {
        return Err(Error::Refused(
            "the file is empty, so every empty file would count as its copy",
        ));
    }
    let chosen = FileInfo {
        path,
        size: metadata.len(),
        modified: metadata.modified().ok(),
    };

    let mut report = Report::default();
    let mut files = walk::list_files(folders, &Options::default(), attributes, &mut report);
    // Only files of the same size can be copies. The chosen file is added back
    // once, whether or not it lies inside one of the folders.
    files.retain(|f| f.size == chosen.size && f.path != chosen.path);
    files.push(chosen.clone());

    let groups = compare::group_identical(files, attributes, &mut report);
    let groups = compare::confirm_unchanged(groups, attributes, &mut report);
    report.problems.sort_by(|a, b| a.path.cmp(&b.path));

    let mut found = DuplicateFile {
        info: chosen.clone(),
        other_names: Vec::new(),
        has_names_elsewhere: false,
    };
    let mut copies = Vec::new();
    let is_chosen =
        |f: &DuplicateFile| f.info.path == chosen.path || f.other_names.contains(&chosen.path);
    if let Some(group) = groups.into_iter().find(|g| g.files.iter().any(is_chosen)) {
        for mut file in group.files {
            if !is_chosen(&file) {
                copies.push(file);
                continue;
            }
            // Another hard link may be listed first. Show the name the user chose.
            file.other_names.push(file.info.path);
            file.other_names.retain(|name| *name != chosen.path);
            file.info = chosen.clone();
            found = file;
        }
    }
    Ok(Copies {
        file: found,
        copies,
        report,
    })
}
