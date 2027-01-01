//! Every test works in its own temp folder, which is removed afterwards.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::time::Duration;

use std::fs::Metadata;

use tempfile::TempDir;

use super::*;
use crate::compare::PREFIX_LEN;
use oopsback_scan::{OFFLINE, RECALL_ON_DATA_ACCESS, RECALL_ON_OPEN};

struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Folder(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> PathBuf {
        // The same spelling the scan reports.
        fs::canonicalize(self.0.path()).unwrap()
    }

    /// Creates a file, and its parent folders if needed.
    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn scan(&self) -> Report {
        find_duplicates(&[self.path()], &Options::default())
    }
}

/// Just the paths, which is what most tests care about.
fn paths(report: &Report) -> Vec<Vec<PathBuf>> {
    let paths = |g: &DuplicateGroup| g.files.iter().map(|f| f.info.path.clone()).collect();
    report.groups.iter().map(paths).collect()
}

/// Opens a file so that nobody else can open it until the result is dropped.
fn lock(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[test]
fn same_content_with_different_names_is_a_group() {
    let folder = Folder::new();
    let a = folder.file("a.txt", b"hello");
    let b = folder.file(r"sub\b.dat", b"hello");
    folder.file("other.txt", b"something else");

    let report = folder.scan();
    assert_eq!(paths(&report), [[a, b]]);
    assert_eq!(report.files_scanned, 3);
    assert_eq!(report.reclaimable(), 5);
    assert_eq!(report.problems, []);
}

#[test]
fn same_size_but_different_content_is_not_a_group() {
    let folder = Folder::new();
    folder.file("a", b"hello");
    folder.file("b", b"world");
    assert_eq!(folder.scan().groups, []);
}

#[test]
fn a_different_ending_after_the_first_16_kib_is_noticed() {
    let folder = Folder::new();
    // Large enough to be read in several chunks.
    let mut content = vec![7; PREFIX_LEN as usize * 20];
    let a = folder.file("a", &content);
    let b = folder.file("b", &content);
    *content.last_mut().unwrap() = 8;
    folder.file("c", &content);

    assert_eq!(paths(&folder.scan()), [[a, b]]);
}

#[test]
fn files_around_the_prefix_length_are_compared_completely() {
    for size in [PREFIX_LEN - 1, PREFIX_LEN, PREFIX_LEN + 1] {
        let folder = Folder::new();
        let mut content = vec![7; size as usize];
        let a = folder.file("a", &content);
        let b = folder.file("b", &content);
        *content.last_mut().unwrap() = 8;
        folder.file("c", &content);
        assert_eq!(paths(&folder.scan()), [[a, b]], "size {size}");
    }
}

#[test]
fn empty_files_are_skipped_unless_asked_for() {
    let folder = Folder::new();
    folder.file("a", b"");
    folder.file("b", b"");
    let report = folder.scan();
    assert_eq!(report.groups, []);
    assert_eq!(report.empty_files, 2);

    let report = find_duplicates(&[folder.path()], &Options { min_size: 0 });
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.reclaimable(), 0);
}

#[test]
fn min_size_keeps_files_of_exactly_that_size() {
    let folder = Folder::new();
    for name in ["a", "b"] {
        folder.file(name, b"1234");
        folder.file(&format!("{name}{name}"), b"12345");
    }
    let report = find_duplicates(&[folder.path()], &Options { min_size: 5 });
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.groups[0].size, 5);
    assert_eq!(report.small_files, 2);
}

#[test]
fn hard_links_are_not_duplicates() {
    let folder = Folder::new();
    let a = folder.file("a", b"hello");
    fs::hard_link(&a, folder.path().join("b")).unwrap();
    let report = folder.scan();
    assert_eq!(report.groups, []);
    assert_eq!(report.hard_links, 1);
}

#[test]
fn a_real_copy_of_a_hard_linked_file_is_found_once() {
    let folder = Folder::new();
    let a = folder.file("a", b"hello");
    let b = folder.path().join("b");
    fs::hard_link(&a, &b).unwrap();
    let c = folder.file("c", b"hello");

    let report = folder.scan();
    assert_eq!(paths(&report), [[a, c]]);
    assert_eq!(report.groups[0].files[0].other_names, [b]);
    // Two real files, so one can go; the hard link adds nothing.
    assert_eq!(report.reclaimable(), 5);
}

#[test]
fn hard_links_outside_the_scan_free_no_space() {
    let folder = Folder::new();
    let outside = Folder::new();
    for name in ["a", "b"] {
        let path = folder.file(name, b"hello");
        fs::hard_link(path, outside.path().join(name)).unwrap();
    }
    let report = folder.scan();
    assert_eq!(report.groups.len(), 1);
    assert!(report.groups[0].files.iter().all(|f| f.has_names_elsewhere));
    assert_eq!(report.reclaimable(), 0);
}

#[test]
fn overlapping_folders_count_each_file_once() {
    let folder = Folder::new();
    let a = folder.file(r"sub\a", b"hello");
    let b = folder.file(r"sub\b", b"hello");
    // A neighbour whose name only starts the same must still be scanned.
    folder.file(r"sub2\x", b"unique!");

    let sub = folder.path().join("sub");
    let typed = [
        sub.clone(),
        folder.path().join("sub2"),
        folder.path(),
        PathBuf::from(sub.to_str().unwrap().to_uppercase()),
        folder.0.path().join(r"sub\..\sub"),
    ];
    let report = find_duplicates(&typed, &Options::default());
    assert_eq!(paths(&report), [[a.clone(), b.clone()]]);
    assert_eq!(report.files_scanned, 3);
    assert_eq!(report.folders_scanned, 1);

    let report = find_duplicates(&typed[..2], &Options::default());
    assert_eq!(report.files_scanned, 3);
    assert_eq!(report.folders_scanned, 2);
}

#[test]
fn an_unreadable_file_is_reported_and_does_not_stop_the_scan() {
    let folder = Folder::new();
    let a = folder.file("a", b"hello");
    let b = folder.file("b", b"hello");
    let locked = folder.file("locked", b"hello");
    let _lock = lock(&locked);

    let report = folder.scan();
    assert_eq!(paths(&report), [[a, b]]);
    assert_eq!(report.problems.len(), 1);
    assert_eq!(report.problems[0].path, locked);
    assert!(matches!(report.problems[0].reason, Reason::Unreadable(_)));
}

#[test]
fn a_file_with_a_unique_size_is_never_opened() {
    let folder = Folder::new();
    folder.file("a", b"hello");
    let _lock = lock(&folder.file("unique", b"another size"));
    // Opening the locked file would have been reported as a problem.
    assert_eq!(folder.scan().problems, []);
}

#[test]
fn a_bad_starting_folder_does_not_stop_the_others() {
    let folder = Folder::new();
    folder.file("a", b"hello");
    folder.file("b", b"hello");
    let missing = folder.path().join("missing");
    let not_a_folder = folder.path().join("a");
    let report = find_duplicates(&[missing, not_a_folder, folder.path()], &Options::default());
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.problems.len(), 2);
}

#[test]
fn arabic_and_other_names_work() {
    let folder = Folder::new();
    let a = folder.file(r"صور العائلة\صورة ١.jpg", b"hello");
    let b = folder.file("写真😀.jpg", b"hello");
    let report = folder.scan();
    let mut expected = vec![a, b];
    expected.sort();
    assert_eq!(paths(&report), [expected]);
}

#[test]
fn names_that_are_not_valid_unicode_work() {
    let folder = Folder::new();
    // Half of a surrogate pair: allowed by Windows, but not valid Unicode.
    let name = OsString::from_wide(&[0x61, 0xD800]);
    assert!(name.to_str().is_none());
    let odd = folder.path().join(name);
    fs::write(&odd, b"hello").unwrap();
    folder.file("b", b"hello");
    assert!(paths(&folder.scan())[0].contains(&odd));
}

#[test]
fn junctions_are_not_followed() {
    let folder = Folder::new();
    let outside = Folder::new();
    outside.file("a", b"hello");
    folder.file("b", b"hello");
    let junction = folder.path().join("junction");
    // mklink does not understand the \\?\ prefix, so use the plain paths.
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(folder.0.path().join("junction"))
        .arg(outside.0.path())
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");

    let report = folder.scan();
    assert_eq!(report.groups, []);
    assert_eq!(report.links, 1);
    assert_eq!(report.files_scanned, 1);

    // Not even when the user types the junction itself.
    let report = find_duplicates(&[junction], &Options::default());
    assert_eq!(report.folders_scanned, 0);
    assert_eq!(report.problems.len(), 1);
}

#[test]
fn symbolic_links_are_not_followed() {
    let folder = Folder::new();
    let a = folder.file("a", b"hello");
    // Windows allows symbolic links only to admins or in Developer Mode.
    if let Err(err) = std::os::windows::fs::symlink_file(&a, folder.path().join("link")) {
        // On CI nobody would notice a skipped check, so there it is a failure.
        if std::env::var_os("CI").is_some() {
            panic!("CI must be able to create symbolic links: {err}");
        }
        // Not `eprintln!`: cargo hides what a passing test prints that way.
        let message = format!("\nSKIPPED symbolic_links_are_not_followed: {err}\n");
        std::io::Write::write_all(&mut std::io::stderr(), message.as_bytes()).unwrap();
        return;
    }
    let report = folder.scan();
    assert_eq!(report.links, 1);
    assert_eq!(report.files_scanned, 1);
    assert_eq!(report.groups, []);
}

#[test]
fn very_deep_folders_work() {
    let folder = Folder::new();
    // About 1000 characters, far beyond the old limit of 260.
    let deep = vec!["deep"; 200].join(r"\");
    folder.file("a", b"hello");
    folder.file(&format!(r"{deep}\b"), b"hello");
    let report = folder.scan();
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.problems, []);
}

#[test]
fn online_only_files_are_skipped_without_being_opened() {
    for flag in [OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS] {
        let folder = Folder::new();
        folder.file("a", b"hello");
        let cloud = folder.file("cloud", b"hello");
        // Opening this file would fail and show up as a problem, which proves
        // that it is never opened.
        let _lock = lock(&cloud);
        let fake = |path: &Path, metadata: &Metadata| {
            let extra = if path == cloud { flag } else { 0 };
            windows_attributes(path, metadata) | extra
        };
        let report = find_with(&[folder.path()], &Options::default(), &fake);
        assert_eq!(report.online_only_files, 1);
        assert_eq!(report.files_scanned, 2);
        assert_eq!(report.groups, []);
        assert_eq!(report.problems, []);
    }
}

#[test]
fn a_file_moved_to_the_cloud_during_the_scan_is_not_opened() {
    let folder = Folder::new();
    folder.file("a", b"hello");
    let cloud = folder.file("cloud", b"hello");
    let _lock = lock(&cloud);
    // Local when listed, online-only the next time we ask. `Cell` lets the
    // closure change a value even though it is only borrowed.
    let asked = std::cell::Cell::new(0);
    let fake = |path: &Path, _: &Metadata| {
        if path != cloud {
            return 0;
        }
        asked.set(asked.get() + 1);
        if asked.get() > 1 {
            RECALL_ON_DATA_ACCESS
        } else {
            0
        }
    };
    let report = find_with(&[folder.path()], &Options::default(), &fake);
    assert_eq!(asked.get(), 2);
    assert_eq!(report.online_only_files, 1);
    assert_eq!(report.problems, []);
}

#[test]
fn online_only_folders_are_not_entered() {
    let folder = Folder::new();
    folder.file(r"cloud\a", b"hello");
    let cloud = folder.path().join("cloud");
    let fake = |path: &Path, _: &Metadata| if path == cloud { RECALL_ON_OPEN } else { 0 };
    let report = find_with(&[folder.path()], &Options::default(), &fake);
    assert_eq!(report.online_only_folders, 1);
    assert_eq!(report.files_scanned, 0);
}

/// Does something to the file at this path.
type Change = fn(&Path);

/// Ways a file can change while a scan is running, and the expected reason.
fn changes() -> [(Change, Reason); 4] {
    let new_size = |path: &Path| fs::write(path, b"longer now").unwrap();
    let new_time = |path: &Path| {
        let file = OpenOptions::new().write(true).open(path).unwrap();
        let time = file.metadata().unwrap().modified().unwrap();
        file.set_modified(time + Duration::from_secs(5)).unwrap();
    };
    let removed = |path: &Path| fs::remove_file(path).unwrap();
    // A different file with the same content, size and time.
    let replaced = |path: &Path| {
        let time = fs::metadata(path).unwrap().modified().unwrap();
        let new = path.with_extension("new");
        fs::write(&new, b"hello").unwrap();
        let file = OpenOptions::new().write(true).open(&new).unwrap();
        file.set_modified(time).unwrap();
        drop(file);
        fs::rename(&new, path).unwrap();
    };
    [
        (new_size, Reason::Changed),
        (new_time, Reason::Changed),
        (removed, Reason::Vanished),
        (replaced, Reason::Changed),
    ]
}

#[test]
fn a_file_that_changes_before_it_is_read_is_left_out() {
    // Without the last one: nothing was read yet, so the new file is fine.
    for (change, reason) in changes().into_iter().take(3) {
        let folder = Folder::new();
        let a = folder.file("a", b"hello");
        let b = folder.file("b", b"hello");
        let c = folder.file("c", b"hello");
        let mut report = Report::default();
        let roots = [folder.path()];
        let files = walk::list_files(
            &roots,
            &Options::default(),
            &windows_attributes,
            &mut report,
        );
        change(&c);
        let groups = compare::group_identical(files, &windows_attributes, &mut report);

        let found: Vec<_> = groups[0].iter().map(|f| f.file.info.path.clone()).collect();
        assert_eq!(groups.len(), 1);
        assert_eq!(found.len(), 2);
        assert!(found.contains(&a) && found.contains(&b));
        assert_eq!(report.problems, [Problem { path: c, reason }]);
    }
}

#[test]
fn a_file_that_changes_after_it_was_read_is_left_out() {
    for (change, reason) in changes() {
        let folder = Folder::new();
        folder.file("a", b"hello");
        let b = folder.file("b", b"hello");
        let mut report = Report::default();
        let roots = [folder.path()];
        let files = walk::list_files(
            &roots,
            &Options::default(),
            &windows_attributes,
            &mut report,
        );
        let groups = compare::group_identical(files, &windows_attributes, &mut report);
        assert_eq!(groups.len(), 1);
        change(&b);
        // Only one unchanged file is left, so there is no group any more.
        let groups = compare::confirm_unchanged(groups, &windows_attributes, &mut report);
        assert_eq!(groups, []);
        assert_eq!(report.problems, [Problem { path: b, reason }]);
    }
}

#[test]
fn groups_that_free_most_space_come_first() {
    let folder = Folder::new();
    for name in ["a", "b", "c", "d"] {
        folder.file(&format!("small-{name}"), b"1234"); // frees 3 x 4 = 12
    }
    for name in ["a", "b"] {
        folder.file(&format!("large-{name}"), b"1234567"); // frees 7
    }
    let report = folder.scan();
    let freed: Vec<u64> = report.groups.iter().map(|g| g.reclaimable()).collect();
    assert_eq!(freed, [12, 7]);
    assert_eq!(report.reclaimable(), 19);
}

#[test]
fn copies_of_one_file_are_found_and_its_hard_links_are_not_copies() {
    let folder = Folder::new();
    let outside = Folder::new();
    let chosen = folder.file("m", b"hello");
    let link = folder.path().join("a-link");
    fs::hard_link(&chosen, &link).unwrap();
    let copy = folder.file("copy", b"hello");
    folder.file("x", b"world");
    folder.file("y", b"world");

    // Inside the scanned folder, where it must not become its own copy.
    let found = find_copies(&chosen, &[folder.path()]).unwrap();
    assert_eq!(found.file.info.path, chosen);
    assert_eq!(found.file.other_names, [link]);
    let paths: Vec<_> = found.copies.iter().map(|f| f.info.path.clone()).collect();
    assert_eq!(paths, [copy]);

    // And outside it.
    let other = outside.file("other", b"hello");
    let found = find_copies(&other, &[folder.path()]).unwrap();
    assert_eq!(found.copies.len(), 2);
}

#[test]
fn copies_are_refused_for_empty_online_only_and_missing_files() {
    let folder = Folder::new();
    let empty = folder.file("empty", b"");
    assert!(find_copies(&empty, &[folder.path()]).is_err());
    assert!(find_copies(&folder.path(), &[folder.path()]).is_err());
    assert!(find_copies(&folder.path().join("missing"), &[folder.path()]).is_err());

    let cloud = folder.file("cloud", b"hello");
    let fake = |_: &Path, _: &Metadata| RECALL_ON_DATA_ACCESS;
    assert!(copies::find_copies_with(&cloud, &[folder.path()], &fake).is_err());
}
