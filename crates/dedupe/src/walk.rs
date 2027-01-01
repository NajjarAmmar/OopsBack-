//! Lists the files worth comparing. The walking itself is in the `scan` crate.

use std::path::PathBuf;

use oopsback_core::FileInfo;
use oopsback_scan::AttributeReader;

use crate::{Options, Report};

/// Returns every file below `folders` worth comparing. Everything else is
/// counted in `report`.
pub fn list_files(
    folders: &[PathBuf],
    options: &Options,
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<FileInfo> {
    let listing = oopsback_scan::list_files(folders, attributes);
    report.folders_scanned += listing.folders_scanned;
    report.files_scanned += listing.files_scanned;
    report.online_only_files += listing.online_only.len() as u64;
    report.online_only_folders += listing.online_only_folders;
    report.links += listing.links;
    report.problems.extend(listing.problems);

    let mut files = listing.files;
    files.retain(|file| {
        if file.size >= options.min_size {
            return true;
        }
        if file.size == 0 {
            report.empty_files += 1;
        } else {
            report.small_files += 1;
        }
        false
    });
    files
}
