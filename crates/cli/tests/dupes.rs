//! Runs the real `oopsback` program on a temp folder.

// Tests may delete their own files. See clippy.toml.
#![allow(clippy::disallowed_methods)]

use std::fs;
use std::process::Command;

#[test]
fn dupes_prints_json_sets_exit_codes_and_changes_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let names = ["a.txt", "نسخة.txt"];
    for name in names {
        fs::write(temp.path().join(name), "same content").unwrap();
    }
    let times = || {
        names.map(|n| {
            fs::metadata(temp.path().join(n))
                .unwrap()
                .modified()
                .unwrap()
        })
    };
    let before = times();
    // Cargo sets this variable to the path of the program it just built.
    let oopsback = || Command::new(env!("CARGO_BIN_EXE_oopsback"));

    let output = oopsback()
        .args(["dupes", "--json"])
        .arg(temp.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["summary"]["groups"], 1);
    assert_eq!(json["summary"]["reclaimable"], 12);

    // Larger than both files, so nothing is left to compare.
    let output = oopsback()
        .args(["dupes", "--json", "--min-size", "13"])
        .arg(temp.path())
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["summary"]["groups"], 0);
    assert_eq!(json["summary"]["skipped"]["below_min_size"], 2);

    let missing = temp.path().join("missing");
    let code = |args: &[&std::ffi::OsStr]| {
        let output = oopsback().arg("dupes").args(args).output().unwrap();
        output.status.code()
    };
    assert_eq!(code(&[missing.as_ref()]), Some(1));
    assert_eq!(code(&[]), Some(2));
    assert_eq!(code(&[temp.path().as_ref(), missing.as_ref()]), Some(3));

    // Read-only: same files, same content, same times.
    assert_eq!(times(), before);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
    for name in names {
        assert_eq!(fs::read(temp.path().join(name)).unwrap(), b"same content");
    }
}
