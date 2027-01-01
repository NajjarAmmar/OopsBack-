//! Runs the real `oopsback quarantine`, with its own quarantine in a temp folder.

// Tests may delete their own files. See clippy.toml.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::Path;
use std::process::Command;

use oopsback_core::FileInfo;
use oopsback_scan::{hash_start, open_unchanged, windows_attributes};

/// The quarantine is written by hand here. So this also fails if the format on
/// disk changes, which would strand files that people already have in there.
#[test]
fn files_are_listed_and_restored() {
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    // Setting LOCALAPPDATA keeps the test away from the user's own quarantine.
    let run = |home: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_oopsback"))
            .env("LOCALAPPDATA", home)
            .arg("quarantine")
            .args(args)
            .output()
            .unwrap()
    };
    // Not the usual temp folder: it is in AppData, where nothing may go back.
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let item = home.join(".oopsback-quarantine").join("3f9a1c07");
    fs::create_dir_all(&item).unwrap();
    let content = item.join("file");
    fs::write(&content, "same content").unwrap();
    let metadata = fs::metadata(&content).unwrap();
    let info = FileInfo {
        path: content.clone(),
        size: metadata.len(),
        modified: metadata.modified().ok(),
    };
    let mut open = open_unchanged(&info, &windows_attributes).unwrap();
    let hash = hash_start(&info, &mut open, info.size).unwrap();
    drop(open);
    let original = home.join("نسخة.txt");
    let record = serde_json::json!({
        "version": 1,
        "original_path": original,
        "size": 12,
        "blake3": hash.to_hex().as_str(),
        "moved_at_unix_seconds": 1_800_000_000,
    });
    fs::write(item.join("record.json"), record.to_string()).unwrap();

    let list = run(&home, &["list"]);
    let shown = text(list.stdout);
    for part in ["3f9a1c07  ", "نسخة.txt", "12 bytes, moved: 2027-01-1"] {
        assert!(shown.contains(part), "missing {part:?} in:\n{shown}");
    }

    // The place is taken: refuse, explain, change nothing.
    fs::write(&original, "newer").unwrap();
    let refused = run(&home, &["restore", "3f9a1c07"]);
    assert_eq!(refused.status.code(), Some(1));
    let message = text(refused.stderr);
    assert!(message.contains("never overwrites"), "{message}");
    assert!(message.contains("نسخة.txt"), "{message}");
    assert_eq!(fs::read(&original).unwrap(), b"newer");
    assert!(content.exists());

    fs::remove_file(&original).unwrap();
    let restored = run(&home, &["restore", "3f9a1c07"]);
    assert_eq!(restored.status.code(), Some(0), "{}", text(restored.stderr));
    assert_eq!(fs::read(&original).unwrap(), b"same content");
    assert!(!content.exists());
    assert!(!text(run(&home, &["list"]).stdout).contains("3f9a1c07"));
    assert_eq!(run(&home, &["restore", "3f9a1c07"]).status.code(), Some(1));
}
