//! `oopsback dupes`: turns the report from the `dedupe` crate into text or JSON.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use oopsback_core::Error;
use oopsback_dedupe::{Options, Report, find_duplicates};
use serde_json::{Value, json};

use crate::output::{
    json_path, json_problems, print, readable_path, readable_size, scan_exit_code, write_problems,
};

pub const EXIT_CODES: &str = "\
Exit codes:
  0  The scan finished, whether or not it found duplicates
  1  Nothing was scanned, or the results could not be printed
  2  The command was typed wrongly
  3  The scan finished, but some files or folders had to be left out because
     they were unreadable, had vanished or had changed

Online-only files, links and files below --min-size are skipped on purpose,
so they do not cause exit code 3.";

pub fn run(folders: &[PathBuf], min_size: u64, as_json: bool) -> Result<ExitCode, Error> {
    let report = find_duplicates(folders, &Options { min_size });
    let output = if as_json {
        format!("{:#}\n", to_json(&report))
    } else {
        to_text(&report)
    };
    print(&output)?;
    Ok(ExitCode::from(exit_code(&report)))
}

fn exit_code(report: &Report) -> u8 {
    scan_exit_code(report.folders_scanned, &report.problems)
}

fn to_text(report: &Report) -> String {
    let mut out = String::new();
    // Writing into a String cannot fail, so the result can be ignored.
    let _ = write_text(&mut out, report);
    out
}

fn write_text(out: &mut String, report: &Report) -> std::fmt::Result {
    for (index, group) in report.groups.iter().enumerate() {
        writeln!(
            out,
            "Group {}: {} identical files of {}, could free {}",
            index + 1,
            group.files.len(),
            readable_size(group.size),
            readable_size(group.reclaimable()),
        )?;
        for file in &group.files {
            writeln!(out, "  {}", readable_path(&file.info.path))?;
            for name in &file.other_names {
                writeln!(out, "    same file (hard link): {}", readable_path(name))?;
            }
            if file.has_names_elsewhere {
                writeln!(
                    out,
                    "    has hard links outside these folders, so deleting it frees nothing"
                )?;
            }
        }
        writeln!(out)?;
    }

    write_problems(out, &report.problems)?;
    writeln!(out, "Summary")?;
    writeln!(out, "  Folders scanned:     {}", report.folders_scanned)?;
    writeln!(out, "  Files scanned:       {}", report.files_scanned)?;
    writeln!(out, "  Duplicate groups:    {}", report.groups.len())?;
    writeln!(
        out,
        "  Could be freed:      {}",
        readable_size(report.reclaimable())
    )?;
    writeln!(out, "  Skipped:")?;
    writeln!(out, "    Empty files:         {}", report.empty_files)?;
    writeln!(out, "    Below --min-size:    {}", report.small_files)?;
    writeln!(
        out,
        "    Online-only files:   {} (not downloaded)",
        report.online_only_files
    )?;
    writeln!(
        out,
        "    Online-only folders: {}",
        report.online_only_folders
    )?;
    writeln!(out, "    Links not followed:  {}", report.links)?;
    writeln!(
        out,
        "    Extra hard links:    {} (same file, not a copy)",
        report.hard_links
    )?;
    writeln!(out, "    Problems:            {}", report.problems.len())
}

fn to_json(report: &Report) -> Value {
    let groups: Vec<Value> = report
        .groups
        .iter()
        .map(|group| {
            let files: Vec<Value> = group
                .files
                .iter()
                .map(|file| {
                    let links: Vec<Value> = file.other_names.iter().map(|p| json_path(p)).collect();
                    json!({
                        "path": json_path(&file.info.path),
                        "hard_links": links,
                        "has_names_elsewhere": file.has_names_elsewhere,
                    })
                })
                .collect();
            json!({
                "size": group.size,
                "reclaimable": group.reclaimable(),
                "files": files,
            })
        })
        .collect();
    json!({
        // Raised if the layout ever changes, so other programs can notice.
        "format": 1,
        "groups": groups,
        "problems": json_problems(&report.problems),
        "summary": {
            "folders_scanned": report.folders_scanned,
            "files_scanned": report.files_scanned,
            "groups": report.groups.len(),
            "reclaimable": report.reclaimable(),
            "skipped": {
                "empty_files": report.empty_files,
                "below_min_size": report.small_files,
                "online_only_files": report.online_only_files,
                "online_only_folders": report.online_only_folders,
                "links": report.links,
                "hard_links": report.hard_links,
                "problems": report.problems.len(),
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use oopsback_core::FileInfo;
    use oopsback_dedupe::{DuplicateFile, DuplicateGroup, Problem, Reason};
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    fn sample() -> Report {
        let file = |path: &str| DuplicateFile {
            info: FileInfo {
                path: PathBuf::from(path),
                size: 2048,
                modified: None,
            },
            other_names: Vec::new(),
            has_names_elsewhere: false,
        };
        Report {
            groups: vec![DuplicateGroup {
                size: 2048,
                files: vec![file(r"\\?\C:\a\صورة.jpg"), file(r"\\?\C:\b\copy.jpg")],
            }],
            folders_scanned: 1,
            files_scanned: 7,
            online_only_files: 4,
            ..Report::default()
        }
    }

    #[test]
    fn text_shows_paths_sizes_and_what_was_skipped() {
        let text = to_text(&sample());
        for part in [
            "2 identical files of 2.0 KiB (2048 bytes)",
            r"  C:\a\صورة.jpg",
            "Files scanned:       7",
            "Online-only files:   4",
        ] {
            assert!(text.contains(part), "missing {part:?} in:\n{text}");
        }
    }

    #[test]
    fn json_keeps_exact_paths_even_when_they_are_not_valid_unicode() {
        let json = to_json(&sample());
        assert_eq!(json["format"], 1);
        assert_eq!(json["groups"][0]["reclaimable"], 2048);
        assert_eq!(json["groups"][0]["files"][0]["path"], r"\\?\C:\a\صورة.jpg");
        assert_eq!(json["summary"]["skipped"]["online_only_files"], 4);

        let broken = PathBuf::from(OsString::from_wide(&[0x61, 0xD800]));
        assert_eq!(json_path(&broken), json!({ "utf16": [0x61, 0xD800] }));
    }

    #[test]
    fn exit_codes_match_the_documented_ones() {
        let mut report = sample();
        assert_eq!(exit_code(&report), 0);
        report.problems.push(Problem {
            path: PathBuf::from("x"),
            reason: Reason::Vanished,
        });
        assert_eq!(exit_code(&report), 3);
        report.folders_scanned = 0;
        assert_eq!(exit_code(&report), 1);
    }
}
