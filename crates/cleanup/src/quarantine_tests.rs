//! Tests of the real quarantine. Each one has its own, inside a temp folder.

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use oopsback_scan::{QUARANTINE_FOLDER, Sharing, hash_start, open_unchanged_sharing};
use serde_json::{Value, json};

use crate::execute::{Mover, VerifiedCopy, execute_with};
use crate::plan::preview_with;
use crate::tests::{CONTENT, Folder, TEST_CHECKS, change_secretly, copy_at, junction, plan};
use crate::*;

fn quarantine(folder: &Folder) -> Quarantine {
    Quarantine::at(folder.path(QUARANTINE_FOLDER))
}

fn restore(quarantine: &Quarantine, id: &str) -> Result<PathBuf, RestoreError> {
    quarantine.restore_with(id, &TEST_CHECKS)
}

/// Runs a plan for these copies, and returns the result of each.
fn move_all(folder: &Folder, copies: &[FileCopy]) -> Vec<Result<String, Refusal>> {
    let keep = folder.file("keep", CONTENT);
    let plan = plan(&keep, copies);
    assert_eq!(plan.refused, []);
    let outcomes = execute_with(&plan, &mut &quarantine(folder), &TEST_CHECKS).unwrap();
    assert_eq!(fs::read(&keep.info.path).unwrap(), CONTENT);
    outcomes.into_iter().map(|outcome| outcome.result).collect()
}

/// Moves one copy called "copy", and returns its path and ID.
fn move_one(folder: &Folder) -> (PathBuf, String) {
    let copy = folder.file("copy", CONTENT);
    let id = move_all(folder, std::slice::from_ref(&copy))
        .remove(0)
        .unwrap();
    (copy.info.path, id)
}

fn item(folder: &Folder, id: &str) -> PathBuf {
    folder.path(QUARANTINE_FOLDER).join(id)
}

/// Changes one field of a record, as another program might.
fn tamper(item: &Path, field: &str, value: Value) {
    let path = item.join("record.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record[field] = value;
    fs::write(&path, record.to_string()).unwrap();
}

#[test]
fn a_copy_moves_into_quarantine_and_back() {
    let folder = Folder::new();
    let copy = folder.file("copy", CONTENT);
    let (path, id) = move_one(&folder);
    assert!(!path.exists());
    assert_eq!(fs::read(item(&folder, &id).join("file")).unwrap(), CONTENT);

    let contents = quarantine(&folder).list();
    assert_eq!(contents.problems, []);
    assert_eq!(contents.items.len(), 1);
    let listed = &contents.items[0];
    assert_eq!((&listed.id, &listed.original), (&id, &path));
    assert_eq!(listed.size, CONTENT.len() as u64);
    assert!(listed.moved_at.unwrap().elapsed().unwrap().as_secs() < 60);

    // Typed in capitals it is still the same ID.
    assert_eq!(
        restore(&quarantine(&folder), &id.to_uppercase()),
        Ok(path.clone())
    );
    assert_eq!(fs::read(&path).unwrap(), CONTENT);
    assert_eq!(fs::metadata(&path).unwrap().len(), copy.info.size);
    assert_eq!(quarantine(&folder).list(), Contents::default());
    assert_eq!(
        restore(&quarantine(&folder), &id),
        Err(RestoreError::NotFound)
    );
}

#[test]
fn hidden_streams_and_the_date_survive_the_move_and_the_restore() {
    let folder = Folder::new();
    let copy = folder.file("copy", CONTENT);
    let stream = |path: &Path, name: &str| {
        let mut text = path.as_os_str().to_owned();
        text.push(format!(":{name}"));
        PathBuf::from(text)
    };
    let streams = [
        ("hidden", "private notes"),
        ("Zone.Identifier", "[ZoneTransfer]"),
    ];
    for (name, text) in streams {
        fs::write(stream(&copy.info.path, name), text).unwrap();
    }
    let copy = copy_at(&copy.info.path);
    let check = |path: &Path| {
        for (name, text) in streams {
            assert_eq!(fs::read_to_string(stream(path, name)).unwrap(), text);
        }
        assert_eq!(
            fs::metadata(path).unwrap().modified().ok(),
            copy.info.modified
        );
    };

    let id = move_all(&folder, std::slice::from_ref(&copy))
        .remove(0)
        .unwrap();
    check(&item(&folder, &id).join("file"));
    restore(&quarantine(&folder), &id).unwrap();
    check(&copy.info.path);
}

#[test]
fn files_with_the_same_name_never_share_a_folder() {
    let folder = Folder::new();
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(move_one(&folder).1);
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 5);
    for id in &ids {
        assert_eq!(fs::read(item(&folder, id).join("file")).unwrap(), CONTENT);
    }
    // All five came from one place, so only one can go back.
    restore(&quarantine(&folder), &ids[0]).unwrap();
    assert!(matches!(
        restore(&quarantine(&folder), &ids[1]),
        Err(RestoreError::Taken(_))
    ));
    assert_eq!(quarantine(&folder).list().items.len(), 4);
}

#[test]
fn all_hard_links_of_a_copy_move_and_come_back() {
    let folder = Folder::new();
    let mut copy = folder.file("copy", CONTENT);
    let link = folder.path("link");
    fs::hard_link(&copy.info.path, &link).unwrap();
    copy.other_names.push(link.clone());
    for id in move_all(&folder, std::slice::from_ref(&copy)) {
        restore(&quarantine(&folder), &id.unwrap()).unwrap();
    }
    change_secretly(&link, b"changed through one name");
    assert_eq!(
        fs::read(&copy.info.path).unwrap(),
        b"changed through one name"
    );
}

#[test]
fn restore_never_overwrites() {
    let folder = Folder::new();
    let (path, id) = move_one(&folder);
    fs::write(&path, "something new").unwrap();
    let result = restore(&quarantine(&folder), &id);
    assert_eq!(result, Err(RestoreError::Taken(path.clone())));
    assert_eq!(fs::read(&path).unwrap(), b"something new");
    assert_eq!(quarantine(&folder).list().items.len(), 1);

    // Also when it is a folder.
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let result = restore(&quarantine(&folder), &id);
    assert_eq!(result, Err(RestoreError::Taken(path.clone())));
    fs::remove_dir(&path).unwrap();
    assert_eq!(restore(&quarantine(&folder), &id), Ok(path));
}

#[test]
fn restore_needs_the_original_folder() {
    let folder = Folder::new();
    fs::create_dir(folder.path("sub")).unwrap();
    let copy = folder.file(r"sub\copy", CONTENT);
    let id = move_all(&folder, &[copy]).remove(0).unwrap();
    let missing = Err(RestoreError::FolderMissing(folder.path("sub")));

    fs::rename(folder.path("sub"), folder.path("renamed")).unwrap();
    assert_eq!(restore(&quarantine(&folder), &id), missing);
    // A junction could lead anywhere.
    junction(&folder.path("sub"), &folder.path("protected"));
    assert_eq!(restore(&quarantine(&folder), &id), missing);
    assert!(!folder.path(r"protected\copy").exists());

    fs::remove_dir(folder.path("sub")).unwrap();
    fs::create_dir(folder.path("sub")).unwrap();
    assert!(restore(&quarantine(&folder), &id).is_ok());
}

#[test]
fn a_crash_at_any_moment_loses_nothing() {
    let folder = Folder::new();
    let copy = folder.file("copy", CONTENT);
    let path = &copy.info.path;
    let quarantine = quarantine(&folder);
    let open = |path: &Path| {
        let info = copy_at(path).info;
        open_unchanged_sharing(&info, TEST_CHECKS.attributes, Sharing::NoWriting).unwrap()
    };
    let mut file = open(path);
    let hash = hash_start(&copy.info, &mut file, copy.info.size).unwrap();
    let verified = VerifiedCopy::for_test(&copy.info, hash, &file);

    // 1. Crash before the record: an empty item folder.
    fs::create_dir(folder.path(QUARANTINE_FOLDER)).unwrap();
    fs::create_dir(item(&folder, "00000001")).unwrap();
    // 2. Crash while writing the record.
    fs::create_dir(item(&folder, "00000002")).unwrap();
    fs::write(item(&folder, "00000002").join("record.json"), r#"{"vers"#).unwrap();
    // 3. Crash after the record, before the move. This is the real code, which
    // shows that the whole record is there while the file has not moved yet.
    let (id, place) = quarantine.prepare(&verified).unwrap();
    assert_eq!(quarantine.list(), Contents::default());
    assert_eq!(fs::read(path).unwrap(), CONTENT);

    // 4. Crash right after the move.
    fs::rename(path, place.join("file")).unwrap();
    drop(file);
    let contents = quarantine.list();
    assert_eq!(contents.problems, []);
    assert_eq!(contents.items[0].original, *path);
    assert_eq!(restore(&quarantine, &id), Ok(path.clone()));
    assert_eq!(fs::read(path).unwrap(), CONTENT);
}

#[test]
fn a_file_that_cannot_be_moved_stays_where_it_is() {
    let folder = Folder::new();
    let keep = folder.file("keep", CONTENT);
    let copy = folder.file("copy", CONTENT);
    let plan = plan(&keep, std::slice::from_ref(&copy));

    // Another program has it open and does not allow moving it.
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&copy.info.path)
        .unwrap();
    let outcomes = execute_with(&plan, &mut &quarantine(&folder), &TEST_CHECKS).unwrap();
    assert!(matches!(outcomes[0].result, Err(Refusal::MoveFailed(_))));
    drop(lock);

    // No quarantine for that drive. Nothing is copied to another one instead.
    let elsewhere = Quarantine::at(PathBuf::from(r"\\?\1:\x"));
    let outcomes = execute_with(&plan, &mut &elsewhere, &TEST_CHECKS).unwrap();
    assert!(matches!(outcomes[0].result, Err(Refusal::MoveFailed(_))));
    assert_eq!(fs::read(&copy.info.path).unwrap(), CONTENT);
    assert_eq!(quarantine(&folder).list(), Contents::default());
}

#[test]
fn a_quarantine_folder_that_is_a_junction_is_not_used() {
    let folder = Folder::new();
    junction(&folder.path(QUARANTINE_FOLDER), &folder.path("cloud"));
    let copy = folder.file("copy", CONTENT);
    let result = move_all(&folder, std::slice::from_ref(&copy)).remove(0);
    assert!(matches!(result, Err(Refusal::MoveFailed(_))));
    assert!(copy.info.path.exists());
    assert_eq!(fs::read_dir(folder.path("cloud")).unwrap().count(), 0);
    assert_eq!(quarantine(&folder).list().problems.len(), 1);
}

#[test]
fn quarantined_files_are_neither_copies_nor_the_file_to_keep() {
    let folder = Folder::new();
    let (_, id) = move_one(&folder);
    let inside = copy_at(&item(&folder, &id).join("file"));
    let normal = folder.file("normal", CONTENT);

    let plan = plan(&normal, std::slice::from_ref(&inside));
    assert_eq!(plan.to_move, []);
    assert_eq!(plan.refused[0].1, Refusal::InQuarantine);
    let result = preview_with(&inside, &[normal], &TEST_CHECKS);
    assert_eq!(result, Err(Refusal::InQuarantine));
}

#[test]
fn a_record_cannot_send_a_file_to_a_forbidden_place() {
    let folder = Folder::new();
    for name in ["node_modules", "other"] {
        fs::create_dir(folder.path(name)).unwrap();
    }
    let (_, id) = move_one(&folder);
    let base = folder
        .path("x")
        .parent()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let plain = base.replacen(r"\\?\", "", 1);
    for place in [
        format!(r"{base}\protected\a.txt"),
        format!(r"{base}\node_modules\a.txt"),
        format!(r"{base}\start.exe"),
        format!(r"{base}\{QUARANTINE_FOLDER}\a.txt"),
        // Would become a hidden stream of the kept file.
        format!(r"{base}\keep:a.txt"),
        // Spellings that do not say plainly where they lead.
        format!(r"{base}\other\..\protected\a.txt"),
        format!(r"{base}\other\..\a.txt"),
        format!(r"{base}\other\.\a.txt"),
        format!(r"{base}/other/a.txt"),
        format!(r"{plain}\a.txt"),
        r"..\a.txt".to_string(),
        "a.txt".to_string(),
        String::new(),
        r"\\?\1:\a.txt".to_string(),
        r"\\server\share\a.txt".to_string(),
    ] {
        tamper(&item(&folder, &id), "original_path", json!(place));
        let result = restore(&quarantine(&folder), &id);
        assert!(result.is_err(), "{place:?} gave {result:?}");
        assert!(item(&folder, &id).join("file").exists());
    }
}

#[test]
fn damaged_records_are_reported_with_the_place_of_the_file() {
    let folder = Folder::new();
    let (_, id) = move_one(&folder);
    let record = item(&folder, &id).join("record.json");
    let good = fs::read_to_string(&record).unwrap();
    let huge = format!("{good}{}", " ".repeat(300 * 1024));
    let without_hash = good.replace("blake3", "other");
    let wrong_version = good.replace("\"version\":1", "\"version\":2");
    let negative = good.replace("\"size\":", "\"size\":-");
    let nested = "[".repeat(100_000);
    for bad in [
        "",
        "{}",
        "[]",
        &good[..20],
        &huge,
        &without_hash,
        &wrong_version,
        &negative,
        &nested,
    ] {
        fs::write(&record, bad).unwrap();
        let contents = quarantine(&folder).list();
        assert_eq!(contents.items, []);
        assert_eq!(contents.problems[0].0, item(&folder, &id).join("file"));
        let result = restore(&quarantine(&folder), &id);
        assert!(matches!(result, Err(RestoreError::BadRecord(_))));
    }
    fs::remove_file(&record).unwrap();
    assert_eq!(quarantine(&folder).list().problems.len(), 1);

    // An impossible date must not stop the file from coming back.
    fs::write(&record, &good).unwrap();
    tamper(
        &item(&folder, &id),
        "moved_at_unix_seconds",
        json!(u64::MAX),
    );
    assert_eq!(quarantine(&folder).list().items[0].moved_at, None);
    assert!(restore(&quarantine(&folder), &id).is_ok());
}

#[test]
fn a_changed_file_is_not_restored() {
    let folder = Folder::new();
    let (path, id) = move_one(&folder);
    let content = item(&folder, &id).join("file");
    for other in ["the SAME content", "longer than it was before"] {
        change_secretly(&content, other.as_bytes());
        let result = restore(&quarantine(&folder), &id);
        assert_eq!(result, Err(RestoreError::Changed(content.clone())));
        assert!(!path.exists());
    }
}

#[test]
fn only_real_ids_are_accepted() {
    let folder = Folder::new();
    let (_, id) = move_one(&folder);
    for wrong in [
        "",
        "..",
        r"..\copy",
        "0000000g",
        &id[..7],
        &format!("{id}0"),
        "00000000",
    ] {
        let result = restore(&quarantine(&folder), wrong);
        assert_eq!(result, Err(RestoreError::NotFound), "{wrong:?}");
    }
    // A folder that we did not make is reported, not followed.
    fs::create_dir(item(&folder, "strange")).unwrap();
    fs::write(item(&folder, "strange").join("file"), "x").unwrap();
    assert_eq!(quarantine(&folder).list().problems.len(), 1);
}

#[test]
fn if_the_wrong_file_was_moved_it_is_put_back() {
    let folder = Folder::new();
    let checked = folder.file("checked", CONTENT);
    let other = folder.file("other", CONTENT);
    let file =
        open_unchanged_sharing(&checked.info, TEST_CHECKS.attributes, Sharing::NoWriting).unwrap();
    // As if the path had been redirected to `other` after the check.
    let hash = oopsback_scan::Hash::from_bytes([0; 32]);
    let verified = VerifiedCopy::for_test(&other.info, hash, &file);
    let result = Mover::quarantine(&mut &quarantine(&folder), &verified);
    assert!(result.unwrap_err().contains("put back"));
    assert!(other.info.path.exists() && checked.info.path.exists());
    assert_eq!(quarantine(&folder).list(), Contents::default());
}

/// Restoring looks first whether the place is free. This proves that Windows
/// also refuses by itself, if a file appears in between.
#[test]
fn the_rename_itself_never_overwrites() {
    let folder = Folder::new();
    let from = folder.file("from", b"from").info.path;
    let to = folder.file("to", b"to").info.path;
    let err = renamore::rename_exclusive(&from, &to).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&from).unwrap(), b"from");
    assert_eq!(fs::read(&to).unwrap(), b"to");
}
