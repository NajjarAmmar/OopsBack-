//! Runs the real `oopsback clean`.

// Tests may delete their own files. See clippy.toml.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::path::Path;
use std::process::Command;

fn clean(file: &Path, folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_oopsback"));
    command.arg("clean").arg(file).arg("--in").arg(folder);
    command
}

#[test]
fn clean_shows_a_preview_and_moves_nothing() {
    // The usual temp folder is inside AppData, which is protected. Cargo gives
    // tests this other temp folder, inside `target`.
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    fs::create_dir(temp.path().join("OneDrive")).unwrap();
    let names = ["keep.txt", "copy.txt", r"OneDrive\synced.txt"];
    for name in names {
        fs::write(temp.path().join(name), "same content").unwrap();
    }
    fs::write(temp.path().join("other.txt"), "other things").unwrap();

    let output = clean(&temp.path().join("keep.txt"), temp.path())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text.starts_with("PREVIEW ONLY: nothing was moved."));
    assert!(text.contains("Could move 2 copies"), "{text}");
    assert_eq!(text.matches("WARNING: in a cloud-synced").count(), 1);
    assert!(!text.contains("other.txt"));
    for name in names {
        assert_eq!(fs::read(temp.path().join(name)).unwrap(), b"same content");
    }

    let output = clean(&temp.path().join("missing"), temp.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn clean_has_only_the_known_options() {
    let output = Command::new(env!("CARGO_BIN_EXE_oopsback"))
        .args(["clean", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    // Nothing may skip the questions. A new option must be added here on purpose.
    let options: Vec<_> = help
        .split_whitespace()
        .filter(|w| w.starts_with("--"))
        .map(|w| w.trim_end_matches('.'))
        .collect();
    assert!(
        options
            .iter()
            .all(|o| ["--in", "--quarantine", "--help"].contains(o)),
        "{help}"
    );
}

#[test]
fn quarantine_is_refused_without_a_person_at_a_terminal() {
    use std::io::Write;
    use std::process::Stdio;
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    for name in ["keep.txt", "copy.txt"] {
        fs::write(temp.path().join(name), "same content").unwrap();
    }
    // A script that tries to answer all the questions.
    let mut child = clean(&temp.path().join("keep.txt"), temp.path())
        .arg("--quarantine")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The program may already have ended, so a failed write is fine.
    let _ = child.stdin.take().unwrap().write_all(b"1\nyes\nyes\n");
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.contains("interactive terminal"), "{message}");
    assert!(temp.path().join("copy.txt").exists());
}
