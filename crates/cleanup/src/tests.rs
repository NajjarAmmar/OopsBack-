//! Every test works in its own temp folder. The fake `Deleter` moves files to a
//! "bin" folder inside it, as the real Recycle Bin would.

use std::cell::Cell;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::process::Command;

use oopsback_core::FileInfo;
use oopsback_scan::{PINNED, RECALL_ON_DATA_ACCESS, windows_attributes};
use tempfile::TempDir;

use super::*;
use crate::execute::execute_with;
use crate::plan::preview_with;

const CONTENT: &[u8] = b"the same content";

#[derive(Default)]
struct FakeDeleter {
    asked: Vec<PathBuf>,
    fail: bool,
}

impl Deleter for FakeDeleter {
    fn recycle(&mut self, copy: &VerifiedCopy) -> io::Result<()> {
        self.asked.push(copy.path().to_path_buf());
        if self.fail {
            return Err(io::Error::other("the Recycle Bin is not available"));
        }
        // Renaming also proves that our own open files do not block a move.
        let bin = copy.path().with_extension("recycled");
        fs::rename(copy.path(), bin)
    }
}

struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        let folder = Folder(tempfile::tempdir().unwrap());
        for name in ["protected", "cloud"] {
            fs::create_dir(folder.path(name)).unwrap();
        }
        folder
    }

    fn path(&self, name: &str) -> PathBuf {
        fs::canonicalize(self.0.path()).unwrap().join(name)
    }

    fn file(&self, name: &str, content: &[u8]) -> FileCopy {
        let path = self.path(name);
        fs::write(&path, content).unwrap();
        copy_at(&path)
    }
}

fn copy_at(path: &Path) -> FileCopy {
    let metadata = fs::metadata(path).unwrap();
    FileCopy {
        info: FileInfo {
            path: path.to_path_buf(),
            size: metadata.len(),
            modified: metadata.modified().ok(),
        },
        other_names: Vec::new(),
    }
}

/// In tests, a folder called "protected" or "cloud" is one.
fn inside(path: &Path, folder: &str) -> bool {
    path.components().any(|part| part.as_os_str() == folder)
}

const TEST_CHECKS: Checks = Checks {
    attributes: &windows_attributes,
    is_protected: &|path| inside(path, "protected"),
    is_cloud: &|path| inside(path, "cloud"),
    // The real rule also covers AppData, where the temp folders are.
    in_tool_folder: &|path| inside(path, ".git") || inside(path, "node_modules"),
    is_downloads_or_desktop: &|folder| folder.ends_with("Downloads"),
    streams: &|paths| vec![Streams::Clean; paths.len()],
};

fn plan(keep: &FileCopy, copies: &[FileCopy]) -> Plan {
    preview_with(keep, copies, &TEST_CHECKS).unwrap()
}

fn paths(files: &[PlannedFile]) -> Vec<&Path> {
    files.iter().map(|f| f.info.path.as_path()).collect()
}

/// Runs the plan with a fake deleter. Returns what it was asked to delete, and
/// the first refusal.
fn run(plan: &Plan) -> (Vec<PathBuf>, Option<Refusal>) {
    let mut fake = FakeDeleter::default();
    let outcomes = execute_with(plan, &mut fake, &TEST_CHECKS).unwrap();
    (
        fake.asked,
        outcomes.into_iter().find_map(|o| o.result.err()),
    )
}

/// Says clearly that a test could not run here. On CI nobody would notice, so
/// there it is a failure.
fn skip(test: &str, why: &str) {
    if std::env::var_os("CI").is_some() {
        panic!("CI must be able to run {test}: {why}");
    }
    // Not `eprintln!`: cargo hides what a passing test prints that way.
    let message = format!("\nSKIPPED {test}: {why}\n");
    io::Write::write_all(&mut io::stderr(), message.as_bytes()).unwrap();
}

/// Windows makes junctions, but Rust's standard library cannot yet.
fn junction(link: &Path, target: &Path) {
    // mklink does not understand the \\?\ prefix.
    let plain = |p: &Path| p.to_str().unwrap().replacen(r"\\?\", "", 1);
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J", &plain(link), &plain(target)])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[test]
fn a_plan_keeps_the_chosen_file_and_deletes_nothing() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("copy", CONTENT);

    let plan = plan(&keep, std::slice::from_ref(&copy));
    assert_eq!(plan.keep.info, keep.info);
    assert_eq!(paths(&plan.delete), [&copy.info.path]);
    assert_eq!(plan.refused, []);
    assert_eq!(plan.reclaimable(), CONTENT.len() as u64);
    assert_eq!(fs::read(&copy.info.path).unwrap(), CONTENT);
}

#[test]
fn the_kept_file_is_never_planned_for_deletion() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let link = folder.path("link");
    fs::hard_link(&keep.info.path, &link).unwrap();

    // Even if the caller wrongly lists the kept file, or a hard link to it.
    let plan = plan(&keep, &[keep.clone(), copy_at(&link)]);
    assert_eq!(plan.delete, []);
    let reasons: Vec<_> = plan.refused.iter().map(|(_, why)| why).collect();
    assert_eq!(reasons, [&Refusal::SameFileAsKept; 2]);
    assert_eq!(run(&plan).0, [] as [PathBuf; 0]);
}

#[test]
fn hard_links_of_a_copy_count_as_one_copy() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let mut copy = folder.file("copy", CONTENT);
    let link = folder.path("link");
    fs::hard_link(&copy.info.path, &link).unwrap();

    // Known together: one file with two names.
    copy.other_names.push(link.clone());
    let both = plan(&keep, std::slice::from_ref(&copy));
    assert_eq!(both.delete.len(), 1);
    assert_eq!(both.delete[0].warnings, []);
    assert_eq!(both.reclaimable(), CONTENT.len() as u64);
    assert_eq!(run(&both).0, [copy.info.path.clone(), link.clone()]);

    // The fake has moved them away, so make new ones.
    let copy = folder.file("copy", CONTENT);
    fs::hard_link(&copy.info.path, &link).unwrap();

    // Listed apart by mistake: still one file, and we warn about the other name.
    let apart = plan(&keep, &[copy_at(&copy.info.path), copy_at(&link)]);
    assert_eq!(apart.delete.len(), 1);
    assert_eq!(apart.delete[0].warnings, [Warning::NamesElsewhere]);
    assert_eq!(apart.reclaimable(), 0);
}

#[test]
fn protected_files_are_refused_and_may_still_be_kept() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let system = folder.file(r"protected\file", CONTENT);

    let refused = plan(&keep, std::slice::from_ref(&system));
    assert_eq!(refused.delete, []);
    assert_eq!(refused.refused[0].1, Refusal::Protected);

    assert_eq!(plan(&system, &[keep]).delete.len(), 1);
}

#[test]
fn one_protected_name_protects_the_whole_file() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let mut copy = folder.file("copy", CONTENT);
    let system = folder.path(r"protected\link");
    fs::hard_link(&copy.info.path, &system).unwrap();
    copy.other_names.push(system.clone());

    let plan = plan(&keep, &[copy]);
    assert_eq!(plan.delete, []);
    assert_eq!(plan.refused[0].1, Refusal::OtherNameRefused(system));
}

#[test]
fn junctions_are_resolved_before_the_protected_check() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    folder.file(r"protected\file", CONTENT);
    junction(&folder.path("harmless"), &folder.path("protected"));

    let hidden = copy_at(&folder.path(r"harmless\file"));
    // The text alone looks fine. Only the real location gives it away.
    assert!(!(TEST_CHECKS.is_protected)(&hidden.info.path));
    let plan = plan(&keep, &[hidden]);
    assert_eq!(plan.delete, []);
    assert_eq!(plan.refused[0].1, Refusal::Protected);
}

#[test]
fn short_names_are_resolved_before_the_protected_check() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    folder.file(r"protected\file", CONTENT);
    // cmd's `%~s` gives the short name, such as PROTEC~1.
    let long = folder.path("protected");
    let plain = long.to_str().unwrap().replacen(r"\\?\", "", 1);
    let output = Command::new("cmd")
        .args([
            "/d",
            "/c",
            "for",
            "%I",
            "in",
            &format!("({plain})"),
            "do",
            "@echo",
            "%~sI",
        ])
        .output()
        .unwrap();
    let short = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let short_folder = PathBuf::from(&short);
    if !short.contains('~') || inside(&short_folder, "protected") || !short_folder.is_dir() {
        // Windows can be set not to create short names.
        return skip("short_names_are_resolved", "Windows made no short name");
    }

    let plan = plan(&keep, &[copy_at(&short_folder.join("file"))]);
    assert_eq!(plan.delete, []);
    assert_eq!(plan.refused[0].1, Refusal::Protected);
}

#[test]
fn paths_that_cannot_be_resolved_are_refused() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let gone = folder.file("gone", CONTENT);
    fs::remove_file(&gone.info.path).unwrap();

    let result = plan(&keep, std::slice::from_ref(&gone));
    assert_eq!(result.delete, []);
    assert!(matches!(result.refused[0].1, Refusal::Unresolvable(_)));
    // Nothing can be planned without a file that is certain to stay.
    assert!(preview_with(&gone, &[keep], &TEST_CHECKS).is_err());
}

#[test]
fn a_junction_itself_is_not_a_file_to_delete() {
    let folder = Folder::new();
    let link = folder.path("junction");
    junction(&link, &folder.path("cloud"));
    let result = location::safe_location(&link, &TEST_CHECKS);
    assert_eq!(result, Err(Refusal::Link));
}

#[test]
fn cloud_synced_files_get_a_warning() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let by_folder = folder.file(r"cloud\file", CONTENT);
    let pinned = folder.file("pinned", CONTENT);
    let normal = folder.file("normal", CONTENT);
    let attributes = |path: &Path, _: &Metadata| if path.ends_with("pinned") { PINNED } else { 0 };
    let checks = Checks {
        attributes: &attributes,
        ..TEST_CHECKS
    };
    let plan = preview_with(&keep, &[by_folder, pinned, normal], &checks).unwrap();
    let warnings: Vec<_> = plan.delete.iter().map(|f| f.warnings.as_slice()).collect();
    let cloud = [Warning::CloudSynced];
    assert_eq!(warnings, [cloud.as_slice(), cloud.as_slice(), &[]]);
}

#[test]
fn online_only_files_are_refused_without_being_opened() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let cloud = folder.file("online", CONTENT);
    let _lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&cloud.info.path)
        .unwrap();
    let attributes = |path: &Path, _: &Metadata| {
        if path.ends_with("online") {
            RECALL_ON_DATA_ACCESS
        } else {
            0
        }
    };
    let checks = Checks {
        attributes: &attributes,
        ..TEST_CHECKS
    };
    let plan = preview_with(&keep, &[cloud], &checks).unwrap();
    assert_eq!(plan.delete, []);
    assert_eq!(plan.refused[0].1, Refusal::OnlineOnly);
}

/// Overwrites a file and puts its old modified time back, as some programs do.
fn change_secretly(path: &Path, content: &[u8]) {
    let time = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, content).unwrap();
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn content_is_compared_again_just_before_deleting() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let changed = folder.file("changed", CONTENT);
    let good = folder.file("good", CONTENT);
    let plan = plan(&keep, &[changed.clone(), good.clone()]);

    // Same size, same time, same file. Only the bytes give it away.
    change_secretly(&changed.info.path, b"the SAME content");
    let (asked, refusal) = run(&plan);
    assert_eq!(asked, [good.info.path]);
    assert_eq!(refusal, Some(Refusal::DifferentContent));
}

#[test]
fn a_difference_late_in_a_large_file_is_found() {
    let folder = Folder::new();
    let mut content = vec![7; 300_000];
    let keep = folder.file("keep", &content);
    let copy = folder.file("copy", &content);
    assert_eq!(run(&plan(&keep, &[copy])).0.len(), 1);

    // The fake has moved that copy away, so make a new one.
    let copy = folder.file("copy", &content);
    let plan = plan(&keep, std::slice::from_ref(&copy));
    *content.last_mut().unwrap() = 8;
    change_secretly(&copy.info.path, &content);
    assert_eq!(run(&plan), (vec![], Some(Refusal::DifferentContent)));
}

#[test]
fn a_file_replaced_by_another_one_is_not_deleted() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("copy", CONTENT);
    let plan = plan(&keep, std::slice::from_ref(&copy));

    // Same content, size and time, but a different file.
    let new = folder.file("new", CONTENT);
    let time = copy.info.modified.unwrap();
    let file = File::options().write(true).open(&new.info.path).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    fs::rename(&new.info.path, &copy.info.path).unwrap();
    assert_eq!(run(&plan), (vec![], Some(Refusal::Moved)));
}

#[test]
fn a_copy_replaced_by_a_hard_link_to_the_kept_file_is_not_deleted() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("copy", CONTENT);
    let time = keep.info.modified.unwrap();
    let file = File::options().write(true).open(&copy.info.path).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    let plan = plan(&keep, &[copy_at(&copy.info.path)]);

    fs::remove_file(&copy.info.path).unwrap();
    fs::hard_link(&keep.info.path, &copy.info.path).unwrap();
    assert_eq!(run(&plan), (vec![], Some(Refusal::SameFileAsKept)));
}

#[test]
fn a_folder_swapped_for_a_junction_is_noticed() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    fs::create_dir(folder.path("sub")).unwrap();
    let copy = folder.file(r"sub\copy", CONTENT);
    let plan = plan(&keep, &[copy]);

    fs::rename(folder.path("sub"), folder.path("moved")).unwrap();
    junction(&folder.path("sub"), &folder.path("moved"));
    assert_eq!(run(&plan), (vec![], Some(Refusal::Moved)));
}

#[test]
fn nothing_is_deleted_if_the_kept_file_changed_or_vanished() {
    for remove in [true, false] {
        let folder = Folder::new();
        let keep = folder.file("keep", CONTENT);
        let copy = folder.file("copy", CONTENT);
        let plan = plan(&keep, &[copy]);
        if remove {
            fs::remove_file(&keep.info.path).unwrap();
        } else {
            fs::write(&keep.info.path, b"new and longer content").unwrap();
        }
        let mut fake = FakeDeleter::default();
        assert!(execute_with(&plan, &mut fake, &TEST_CHECKS).is_err());
        assert_eq!(fake.asked, [] as [PathBuf; 0]);
    }
}

#[test]
fn files_cannot_change_while_one_is_being_deleted() {
    /// Tries to interfere at the worst moment, as another program might.
    struct Interfering {
        keep: PathBuf,
        blocked: Cell<usize>,
    }
    impl Deleter for Interfering {
        fn recycle(&mut self, copy: &VerifiedCopy) -> io::Result<()> {
            let attempts = [
                File::options().write(true).open(&self.keep).map(drop),
                fs::remove_file(&self.keep),
                File::options().write(true).open(copy.path()).map(drop),
            ];
            self.blocked
                .set(attempts.iter().filter(|a| a.is_err()).count());
            fs::rename(copy.path(), copy.path().with_extension("recycled"))
        }
    }
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("copy", CONTENT);
    let plan = plan(&keep, &[copy]);
    let mut deleter = Interfering {
        keep: keep.info.path.clone(),
        blocked: Cell::new(0),
    };
    execute_with(&plan, &mut deleter, &TEST_CHECKS).unwrap();
    assert_eq!(deleter.blocked.get(), 3);
    assert_eq!(fs::read(&keep.info.path).unwrap(), CONTENT);
}

#[test]
fn a_failed_deletion_is_reported_and_the_rest_continue() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copies = [folder.file("a", CONTENT), folder.file("b", CONTENT)];
    let plan = plan(&keep, &copies);
    let mut fake = FakeDeleter {
        fail: true,
        ..FakeDeleter::default()
    };
    let outcomes = execute_with(&plan, &mut fake, &TEST_CHECKS).unwrap();
    assert_eq!(fake.asked.len(), 2);
    assert!(
        outcomes
            .iter()
            .all(|o| matches!(o.result, Err(Refusal::DeleteFailed(_))))
    );
}

#[test]
fn the_real_checks_protect_appdata() {
    // Temp folders are in AppData, so the public functions must refuse them.
    let folder = Folder::new();
    if !is_protected_path(&folder.path("copy")) {
        return skip(
            "the_real_checks_protect_appdata",
            "temp files are not in AppData",
        );
    }
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("copy", CONTENT);
    let plan = preview(&keep, &[copy]).unwrap();
    assert_eq!(plan.delete, []);
    assert_eq!(plan.refused[0].1, Refusal::Protected);
}

#[test]
fn program_files_are_refused() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    fs::create_dir(folder.path("Downloads")).unwrap();
    // Even where a program next to a file is no problem.
    let copies = [
        folder.file(r"Downloads\setup.EXE", CONTENT),
        folder.file("a.ps1", CONTENT),
    ];
    let plan = plan(&keep, &copies);
    assert_eq!(plan.delete, []);
    assert!(
        plan.refused
            .iter()
            .all(|(_, why)| *why == Refusal::ProgramFile)
    );
}

#[test]
fn files_in_git_and_node_modules_are_refused() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    for name in [".git", "node_modules"] {
        fs::create_dir_all(folder.path(name).join("sub")).unwrap();
        let copy = folder.file(&format!(r"{name}\sub\copy"), CONTENT);
        assert_eq!(plan(&keep, &[copy]).refused[0].1, Refusal::ToolFolder);
    }
}

#[test]
fn files_next_to_a_program_are_refused_except_in_downloads() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    for (name, program) in [
        ("game", "GAME.EXE"),
        ("library", "x.dll"),
        ("Downloads", "a.exe"),
    ] {
        fs::create_dir_all(folder.path(name).join("sub")).unwrap();
        folder.file(&format!(r"{name}\{program}"), b"program");
    }
    let refused = |name: &str| {
        let plan = plan(&keep, &[folder.file(name, CONTENT)]);
        plan.refused.first().map(|(_, why)| why.clone())
    };
    assert_eq!(refused(r"game\data"), Some(Refusal::ProgramFolder));
    assert_eq!(refused(r"library\data"), Some(Refusal::ProgramFolder));
    // Only programs directly in the same folder count.
    assert_eq!(refused(r"game\sub\data"), None);
    assert_eq!(refused(r"Downloads\data"), None);
    // The exception is for the top level only.
    folder.file(r"Downloads\sub\b.dll", b"program");
    assert_eq!(refused(r"Downloads\sub\data"), Some(Refusal::ProgramFolder));
}

#[test]
fn a_program_that_appears_after_the_plan_stops_the_deletion() {
    let folder = Folder::new();
    fs::create_dir(folder.path("sub")).unwrap();
    let keep = folder.file("keep", CONTENT);
    let plan = plan(&keep, &[folder.file(r"sub\copy", CONTENT)]);
    folder.file(r"sub\new.exe", b"program");
    assert_eq!(run(&plan), (vec![], Some(Refusal::ProgramFolder)));
}

#[test]
fn files_with_hidden_streams_are_refused_in_the_plan_and_again_before_deleting() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let clean = folder.file("clean", CONTENT);
    let extra = folder.file("extra", CONTENT);
    let strange = folder.file("strange", CONTENT);
    let streams = |paths: &[PathBuf]| {
        let answer = |path: &PathBuf| match path.file_name().and_then(|name| name.to_str()) {
            Some("extra") => Streams::Extra,
            Some("strange") => Streams::Unknown,
            _ => Streams::Clean,
        };
        paths.iter().map(answer).collect()
    };
    let checks = Checks {
        streams: &streams,
        ..TEST_CHECKS
    };
    let copies = [clean.clone(), extra, strange];
    let result = preview_with(&keep, &copies, &checks).unwrap();
    assert_eq!(paths(&result.delete), [&clean.info.path]);
    let reasons: Vec<_> = result.refused.iter().map(|(_, why)| why).collect();
    assert_eq!(reasons, [&Refusal::ExtraData, &Refusal::ExtraDataUnknown]);

    // No answer at all counts as unknown.
    let silent = Checks {
        streams: &|_| Vec::new(),
        ..TEST_CHECKS
    };
    assert_eq!(preview_with(&keep, &copies, &silent).unwrap().delete, []);

    // Planned when everything was clean, and attached afterwards.
    let plan = plan(&keep, &copies);
    let mut fake = FakeDeleter::default();
    let outcomes = execute_with(&plan, &mut fake, &checks).unwrap();
    assert_eq!(fake.asked, [clean.info.path]);
    assert_eq!(outcomes[1].result, Err(Refusal::ExtraData));
    assert_eq!(outcomes[2].result, Err(Refusal::ExtraDataUnknown));
}

#[test]
fn a_permanent_deletion_is_noticed_and_stops_everything() {
    /// What Windows must never do. It deletes only files the test created.
    struct Destroyer {
        report_success: bool,
    }
    impl Deleter for Destroyer {
        fn recycle(&mut self, copy: &VerifiedCopy) -> io::Result<()> {
            fs::remove_file(copy.path())?;
            if self.report_success {
                Ok(())
            } else {
                Err(io::Error::other("some error"))
            }
        }
    }
    for report_success in [true, false] {
        let folder = Folder::new();
        let keep = folder.file("keep", CONTENT);
        let mut first = folder.file("a", CONTENT);
        let second = folder.file("b", CONTENT);
        // Also noticed when the file still has another name.
        let link = folder.path("link");
        fs::hard_link(&first.info.path, &link).unwrap();
        first.other_names.push(link.clone());

        let plan = plan(&keep, &[first, second.clone()]);
        let mut destroyer = Destroyer { report_success };
        let outcomes = execute_with(&plan, &mut destroyer, &TEST_CHECKS).unwrap();
        let results: Vec<_> = outcomes
            .into_iter()
            .map(|o| o.result.unwrap_err())
            .collect();
        let stopped = Refusal::Stopped;
        assert_eq!(results, [Refusal::DeletedForGood, stopped.clone(), stopped]);
        assert!(link.exists() && second.info.path.exists() && keep.info.path.exists());
    }
}

#[test]
fn success_is_not_believed_if_the_file_is_still_there() {
    struct Lazy;
    impl Deleter for Lazy {
        fn recycle(&mut self, _: &VerifiedCopy) -> io::Result<()> {
            Ok(())
        }
    }
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let plan = plan(&keep, &[folder.file("copy", CONTENT)]);
    let outcomes = execute_with(&plan, &mut Lazy, &TEST_CHECKS).unwrap();
    assert!(matches!(outcomes[0].result, Err(Refusal::DeleteFailed(_))));
}

#[test]
fn only_numbers_on_the_list_can_be_selected() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copies = [folder.file("a", CONTENT), folder.file("b", CONTENT)];
    let plan = plan(&keep, &copies);
    assert_eq!(
        paths(&plan.select(&[2, 2]).unwrap().delete),
        [&copies[1].info.path]
    );
    for wrong in [&[][..], &[0], &[3], &[1, 3]] {
        assert_eq!(plan.select(wrong), None);
    }
}

/// Uses the real Recycle Bin of this computer, so it only runs when asked for:
///
///     cargo test -p oopsback-cleanup --features recycle-bin -- --ignored
///
/// It recycles one tiny file that it creates itself, finds it again by its
/// unique path, and restores it. It changes nothing else in the bin.
#[cfg(feature = "recycle-bin")]
#[test]
#[ignore = "uses the real Recycle Bin"]
fn a_tiny_file_goes_to_the_real_recycle_bin_and_comes_back() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("oopsback-test.txt", CONTENT);
    let plan = plan(&keep, std::slice::from_ref(&copy));

    let outcomes = execute_with(&plan, &mut RecycleBin, &TEST_CHECKS).unwrap();
    assert_eq!(outcomes[0].result, Ok(()));
    assert!(!copy.info.path.exists());

    let wanted = PathBuf::from(copy.info.path.to_str().unwrap().replacen(r"\\?\", "", 1));
    let mut found = trash::os_limited::list().unwrap();
    found.retain(|item| item.original_path() == wanted);
    assert_eq!(found.len(), 1, "the file is not in the Recycle Bin");
    trash::os_limited::restore_all(found).unwrap();
    assert_eq!(fs::read(&copy.info.path).unwrap(), CONTENT);
}
