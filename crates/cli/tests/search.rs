//! Runs the real `oopsback search` on a temp folder.

// Tests may delete their own files. See clippy.toml.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::process::Command;

#[test]
fn search_filters_prints_json_and_sets_exit_codes() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("صورة.jpg"), "12345").unwrap();
    fs::write(temp.path().join("notes.txt"), "1").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_oopsback"))
            .arg("search")
            .arg(temp.path())
            .args(args)
            .output()
            .unwrap()
    };
    let found = |args: &[&str]| {
        let output = run(&[args, &["--json"]].concat());
        assert_eq!(output.status.code(), Some(0));
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        json["files"].as_array().unwrap().len()
    };

    assert_eq!(found(&[]), 2);
    assert_eq!(found(&["--name", "صور"]), 1);
    assert_eq!(found(&["--type", "jpg,png"]), 1);
    assert_eq!(found(&["--ext", "JPG", "--ext", "txt"]), 2);
    assert_eq!(found(&["--min-size", "2"]), 1);
    assert_eq!(found(&["--max-size", "4"]), 1);
    assert_eq!(found(&["--after", "2000-01-01"]), 2);
    assert_eq!(found(&["--before", "2000-01-01"]), 0);

    let text = String::from_utf8(run(&["--type", "jpg"]).stdout).unwrap();
    assert!(text.contains("صورة.jpg") && text.contains("Files found:         1"));
    assert_eq!(run(&["--after", "soon"]).status.code(), Some(2));
    assert_eq!(run(&["missing-folder"]).status.code(), Some(3));
}
