//! Find files by name, type, size and date. Read-only: never changes a file,
//! and never even opens one. Names, sizes and dates come from Windows.
//!
//! Every search looks at the disk again. An index may come later.

#![forbid(unsafe_code)]
// Tests may delete their own files. See clippy.toml.
#![cfg_attr(test, allow(clippy::disallowed_methods))]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use oopsback_core::FileInfo;
use oopsback_scan::{AttributeReader, Problem, windows_attributes};

/// What to look for. An empty field means "any"; a file must match them all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// Part of the file name, ignoring case.
    pub name_contains: Option<String>,
    /// File extensions, e.g. "jpg". A file needs only one of them.
    pub extensions: Vec<String>,
    /// Smallest and largest size in bytes, both included.
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    /// At this moment or later.
    pub modified_from: Option<SystemTime>,
    /// Earlier than this moment.
    pub modified_before: Option<SystemTime>,
}

impl SearchQuery {
    fn matches(&self, file: &FileInfo) -> bool {
        self.name_matches(&file.path)
            && self.min_size.is_none_or(|min| file.size >= min)
            && self.max_size.is_none_or(|max| file.size <= max)
            // A file with an unknown date never matches a date filter.
            && self
                .modified_from
                .is_none_or(|from| file.modified.is_some_and(|time| time >= from))
            && self
                .modified_before
                .is_none_or(|before| file.modified.is_some_and(|time| time < before))
    }

    fn name_matches(&self, path: &Path) -> bool {
        // "Lossy" turns invalid Unicode into a placeholder, so that the rest
        // of such a name can still be found.
        let lower = |text: Option<&std::ffi::OsStr>| {
            text.map(|t| t.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        };
        if let Some(part) = &self.name_contains
            && !lower(path.file_name()).contains(&part.to_lowercase())
        {
            return false;
        }
        let extension = lower(path.extension());
        self.extensions.is_empty()
            || self.extensions.iter().any(|wanted| {
                // People type both "jpg" and ".jpg".
                wanted.trim_start_matches('.').to_lowercase() == extension
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile {
    pub info: FileInfo,
    /// The content is only in the cloud. Opening the file would download it.
    pub online_only: bool,
}

/// What one search found, including what it skipped and why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchReport {
    /// Sorted by path.
    pub files: Vec<FoundFile>,
    pub folders_scanned: u64,
    /// Every file met, whether or not it matched.
    pub files_scanned: u64,
    pub online_only_folders: u64,
    /// Symbolic links and junctions, which are never followed.
    pub links: u64,
    pub problems: Vec<Problem>,
}

/// Searches `folders` and everything below them.
pub fn search(folders: &[PathBuf], query: &SearchQuery) -> SearchReport {
    search_with(folders, query, &windows_attributes)
}

fn search_with(
    folders: &[PathBuf],
    query: &SearchQuery,
    attributes: AttributeReader,
) -> SearchReport {
    let listing = oopsback_scan::list_files(folders, attributes);
    let local = listing.files.into_iter().map(|info| (info, false));
    let online = listing.online_only.into_iter().map(|info| (info, true));
    let mut files: Vec<FoundFile> = local
        .chain(online)
        .filter(|(info, _)| query.matches(info))
        .map(|(info, online_only)| FoundFile { info, online_only })
        .collect();
    files.sort_by(|a, b| a.info.path.cmp(&b.info.path));
    let mut problems = listing.problems;
    problems.sort_by(|a, b| a.path.cmp(&b.path));
    SearchReport {
        files,
        folders_scanned: listing.folders_scanned,
        files_scanned: listing.files_scanned,
        online_only_folders: listing.online_only_folders,
        links: listing.links,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;
    use tempfile::TempDir;

    fn folder(files: &[(&str, usize)]) -> TempDir {
        let temp = tempfile::tempdir().unwrap();
        for (name, size) in files {
            let path = temp.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![1; *size]).unwrap();
        }
        temp
    }

    /// The names found, in order.
    fn names(temp: &TempDir, query: SearchQuery) -> Vec<String> {
        let report = search(&[temp.path().to_path_buf()], &query);
        assert_eq!(report.problems, []);
        let name = |f: &FoundFile| {
            f.info
                .path
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_string()
        };
        report.files.iter().map(name).collect()
    }

    fn named(text: &str) -> SearchQuery {
        SearchQuery {
            name_contains: Some(text.to_string()),
            ..SearchQuery::default()
        }
    }

    #[test]
    fn no_filter_finds_everything_below_the_folder() {
        let temp = folder(&[("a.txt", 1), (r"sub\b.txt", 0)]);
        assert_eq!(names(&temp, SearchQuery::default()), ["a.txt", "b.txt"]);
    }

    #[test]
    fn name_ignores_case_and_works_in_any_language() {
        let temp = folder(&[("Holiday.JPG", 1), ("صورة العائلة.jpg", 1), ("ÉTÉ.txt", 1)]);
        assert_eq!(names(&temp, named("hOLi")), ["Holiday.JPG"]);
        assert_eq!(names(&temp, named("العائلة")), ["صورة العائلة.jpg"]);
        assert_eq!(names(&temp, named("été")), ["ÉTÉ.txt"]);
        // Only the file's own name counts, not its folder.
        let temp = folder(&[(r"holiday\notes.txt", 1)]);
        assert!(names(&temp, named("holiday")).is_empty());
    }

    #[test]
    fn type_matches_any_listed_extension_and_nothing_else() {
        let temp = folder(&[("a.JPG", 1), ("b.png", 1), ("c.jpg.txt", 1), ("jpg", 1)]);
        let query = SearchQuery {
            extensions: vec!["jpg".to_string(), ".PNG".to_string()],
            ..SearchQuery::default()
        };
        assert_eq!(names(&temp, query), ["a.JPG", "b.png"]);
    }

    #[test]
    fn size_limits_are_included() {
        let temp = folder(&[("1", 1), ("2", 2), ("3", 3), ("4", 4)]);
        let query = SearchQuery {
            min_size: Some(2),
            max_size: Some(3),
            ..SearchQuery::default()
        };
        assert_eq!(names(&temp, query), ["2", "3"]);
    }

    #[test]
    fn dates_include_the_start_and_exclude_the_end() {
        let temp = folder(&[("1", 1), ("2", 1), ("3", 1)]);
        let day = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + n * 86_400);
        for (name, n) in [("1", 1), ("2", 2), ("3", 3)] {
            let file = File::options().write(true).open(temp.path().join(name));
            file.unwrap().set_modified(day(n)).unwrap();
        }
        let query = SearchQuery {
            modified_from: Some(day(2)),
            modified_before: Some(day(3)),
            ..SearchQuery::default()
        };
        assert_eq!(names(&temp, query), ["2"]);
    }

    #[test]
    fn all_filters_must_match() {
        let temp = folder(&[("cat.jpg", 5), ("cat.txt", 5), ("cat2.jpg", 1)]);
        let query = SearchQuery {
            extensions: vec!["jpg".to_string()],
            min_size: Some(2),
            ..named("cat")
        };
        assert_eq!(names(&temp, query), ["cat.jpg"]);
    }

    #[test]
    fn files_are_never_opened_and_online_only_ones_are_marked() {
        let temp = folder(&[("cloud", 7), ("local", 7)]);
        // Nobody can open these files now, so any attempt would be a problem.
        let lock = |name| {
            let mut options = OpenOptions::new();
            options.read(true).share_mode(0);
            options.open(temp.path().join(name)).unwrap()
        };
        let _locks = (lock("cloud"), lock("local"));
        let fake = |path: &Path, _: &fs::Metadata| {
            if path.ends_with("cloud") {
                oopsback_scan::RECALL_ON_DATA_ACCESS
            } else {
                0
            }
        };
        let folders = [temp.path().to_path_buf()];
        let report = search_with(&folders, &SearchQuery::default(), &fake);
        assert_eq!(report.problems, []);
        let marks: Vec<_> = report
            .files
            .iter()
            .map(|f| (f.info.size, f.online_only))
            .collect();
        assert_eq!(marks, [(7, true), (7, false)]);
    }

    #[test]
    fn a_missing_folder_is_reported_and_the_others_are_searched() {
        let temp = folder(&[("a", 1)]);
        let folders = [temp.path().join("missing"), temp.path().to_path_buf()];
        let report = search(&folders, &SearchQuery::default());
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.problems.len(), 1);
    }
}
