//! `oopsback clean`: shows what a cleanup would do. With `--quarantine` it asks
//! which copies to move into quarantine.

use std::fmt::Write as _;
use std::io::{BufRead, IsTerminal, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use oopsback_cleanup::{
    FileCopy, Outcome, Plan, PlannedFile, Quarantine, Refusal, Warning, execute, preview,
};
use oopsback_core::Error;
use oopsback_dedupe::{DuplicateFile, Report, find_copies};

use crate::output::{print, readable_path, readable_size, scan_exit_code, write_problems};

pub const EXIT_CODES: &str = "\
The file you name is always kept. Without --quarantine this is only a preview.

With --quarantine you choose copies from a numbered list and confirm by typing
\"yes\". The files move to a private folder on the same drive, and nothing is
deleted. \"oopsback quarantine restore <ID>\" puts one back.

Exit codes:
  0  Finished, whether or not there are copies, or you cancelled
  1  The file could not be checked, no folder could be scanned, or --quarantine
     is not possible here
  2  The command was typed wrongly
  3  Finished, but some files were refused, skipped, failed or had a problem";

pub fn run(file: &Path, folders: &[PathBuf], quarantine: bool) -> Result<ExitCode, Error> {
    // Find out before a long scan, not after it.
    let mut store = None;
    if quarantine {
        // A script must never be able to answer the questions.
        if !stdin().is_terminal() || !stdout().is_terminal() {
            return Err(Error::Refused(
                "--quarantine needs a person at an interactive terminal",
            ));
        }
        store = Some(Quarantine::for_current_user()?);
    }

    let found = find_copies(file, folders)?;
    let copies: Vec<FileCopy> = found.copies.into_iter().map(as_copy).collect();
    let plan = match preview(&as_copy(found.file), &copies) {
        Ok(plan) => plan,
        Err(why) => {
            eprintln!("oopsback: the file to keep could not be checked: {why}");
            return Ok(ExitCode::FAILURE);
        }
    };

    let mut text = String::new();
    // Writing into a String cannot fail, so the result can be ignored.
    let _ = write_text(&mut text, &plan, &found.report, quarantine);
    print(&text)?;
    let code = exit_code(&plan, &found.report);

    let Some(store) = store else {
        return Ok(ExitCode::from(code));
    };
    let Some(chosen) = ask(&plan, &mut stdin().lock(), &mut print)? else {
        print("Nothing was moved.\n")?;
        return Ok(ExitCode::from(code));
    };
    let outcomes = match execute(&chosen, &store) {
        Ok(outcomes) => outcomes,
        Err(why) => {
            eprintln!("oopsback: nothing was moved. The file to keep failed its check: {why}");
            return Ok(ExitCode::FAILURE);
        }
    };
    print(&outcome_text(&outcomes))?;
    let all_done = outcomes.iter().all(|outcome| outcome.result.is_ok());
    Ok(ExitCode::from(if all_done { code } else { 3 }))
}

/// Asks which copies to move, and then for a "yes". Anything unexpected
/// means no. Returns only what was chosen, or `None`.
fn ask(
    plan: &Plan,
    input: &mut dyn BufRead,
    say: &mut dyn FnMut(&str) -> Result<(), Error>,
) -> Result<Option<Plan>, Error> {
    if plan.to_move.is_empty() {
        return Ok(None);
    }
    say("\nWhich copies should go into quarantine?\n\
         Type their numbers, such as 1,3 - or press Enter to cancel: ")?;
    let Some(chosen) = numbers(&answer(input)?).and_then(|numbers| plan.select(&numbers)) else {
        say("No valid numbers.\n")?;
        return Ok(None);
    };

    let mut text = String::from("\nThese files will move into quarantine:\n");
    for name in chosen.to_move.iter().flat_map(PlannedFile::names) {
        let _ = writeln!(text, "  {}", readable_path(name));
    }
    let _ = writeln!(
        text,
        "This one stays:\n  {}\n\
         Nothing is deleted, so this does not free any space.",
        readable_path(&chosen.keep.info.path)
    );
    text.push_str("Type yes to continue: ");
    say(&text)?;
    if answer(input)? != "yes" {
        return Ok(None);
    }

    let synced: Vec<&PlannedFile> = chosen
        .to_move
        .iter()
        .filter(|file| file.warnings.contains(&Warning::CloudSynced))
        .collect();
    if !synced.is_empty() {
        let mut text = String::from("\nWARNING: these files are in a cloud-synced folder:\n");
        for file in synced {
            let _ = writeln!(text, "  {}", readable_path(&file.info.path));
        }
        text.push_str(
            "They may also disappear from your other devices.\nType yes again to continue: ",
        );
        say(&text)?;
        if answer(input)? != "yes" {
            return Ok(None);
        }
    }
    Ok(Some(chosen))
}

/// One line. At the end of the input it is empty, which means no.
fn answer(input: &mut dyn BufRead) -> Result<String, Error> {
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(line.trim().to_string())
}

/// Reads "1,3" or "1 3". One wrong part makes the whole answer invalid,
/// because guessing what was meant could move the wrong file.
fn numbers(text: &str) -> Option<Vec<usize>> {
    text.split([',', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect()
}

fn outcome_text(outcomes: &[Outcome]) -> String {
    let mut out = String::from("\nResult\n");
    let mut counts = [0; 3];
    for outcome in outcomes {
        let (kind, label) = match &outcome.result {
            Ok(_) => (0, "quarantined"),
            // Windows tried and could not, as opposed to a check that said no.
            Err(Refusal::MoveFailed(_)) => (2, "FAILED"),
            Err(_) => (1, "skipped"),
        };
        if let Some(count) = counts.get_mut(kind) {
            *count += 1;
        }
        let _ = writeln!(out, "  {label}: {}", readable_path(&outcome.path));
        let _ = match &outcome.result {
            Ok(id) => writeln!(out, "    to undo: oopsback quarantine restore {id}"),
            Err(why) => writeln!(out, "    {why}"),
        };
    }
    let [moved, skipped, failed] = counts;
    let _ = writeln!(
        out,
        "{moved} quarantined, {skipped} skipped, {failed} failed"
    );
    out
}

/// `dedupe` and `cleanup` do not know each other, so we translate between them.
fn as_copy(file: DuplicateFile) -> FileCopy {
    FileCopy {
        info: file.info,
        other_names: file.other_names,
    }
}

fn exit_code(plan: &Plan, report: &Report) -> u8 {
    match scan_exit_code(report.folders_scanned, &report.problems) {
        0 if !plan.refused.is_empty() => 3,
        code => code,
    }
}

fn write_text(
    out: &mut String,
    plan: &Plan,
    report: &Report,
    quarantine: bool,
) -> std::fmt::Result {
    if !quarantine {
        writeln!(out, "PREVIEW ONLY: nothing was moved.\n")?;
    }
    writeln!(out, "Would keep:")?;
    write_file(out, "  ", &plan.keep)?;
    writeln!(out)?;

    if plan.to_move.is_empty() {
        writeln!(out, "Could move into quarantine: nothing")?;
    } else {
        writeln!(
            out,
            "Could move {} of {} each into quarantine. They use {}:",
            if plan.to_move.len() == 1 {
                "1 copy".to_string()
            } else {
                format!("{} copies", plan.to_move.len())
            },
            readable_size(plan.keep.info.size),
            readable_size(plan.extra_space()),
        )?;
        for (index, file) in plan.to_move.iter().enumerate() {
            write_file(out, &format!("  {}. ", index + 1), file)?;
            for warning in &file.warnings {
                let text = match warning {
                    Warning::CloudSynced => {
                        "in a cloud-synced folder: it may disappear from your other devices"
                    }
                    Warning::NamesElsewhere => {
                        "has other hard links outside these folders, which stay"
                    }
                };
                writeln!(out, "    WARNING: {text}")?;
            }
        }
    }
    writeln!(out)?;

    if !plan.refused.is_empty() {
        writeln!(out, "Identical, but would not be touched:")?;
        for (path, why) in &plan.refused {
            writeln!(out, "  {}\n    {why}", readable_path(path))?;
        }
        writeln!(out)?;
    }
    write_problems(out, &report.problems)?;

    writeln!(out, "Summary")?;
    writeln!(out, "  Files scanned:       {}", report.files_scanned)?;
    writeln!(out, "  Folders scanned:     {}", report.folders_scanned)?;
    writeln!(
        out,
        "  Online-only files:   {} (not compared)",
        report.online_only_files
    )?;
    writeln!(out, "  Online-only folders: {}", report.online_only_folders)?;
    writeln!(out, "  Links not followed:  {}", report.links)?;
    writeln!(out, "\nCloud-synced folders cannot always be recognised.")
}

fn write_file(out: &mut String, start: &str, file: &PlannedFile) -> std::fmt::Result {
    writeln!(out, "{start}{}", readable_path(&file.info.path))?;
    for name in &file.other_names {
        writeln!(out, "    same file (hard link): {}", readable_path(name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A plan with two copies, the second one in a folder called OneDrive.
    fn sample(folder: &Path) -> Plan {
        fs::create_dir(folder.join("OneDrive")).unwrap();
        let file = |name: &str| {
            let path = folder.join(name);
            fs::write(&path, "same").unwrap();
            path
        };
        let keep = file("keep.txt");
        file("copy.txt");
        file(r"OneDrive\synced.txt");
        let found = find_copies(&keep, &[folder.to_path_buf()]).unwrap();
        let mut copies: Vec<_> = found.copies.into_iter().map(as_copy).collect();
        copies.sort_by_key(|copy| copy.info.path.components().count());
        preview(&as_copy(found.file), &copies).unwrap()
    }

    /// Answers with `typed`. Returns the chosen names and everything shown.
    fn answers(typed: &str) -> (Option<Vec<String>>, String) {
        // Not the usual temp folder: it is in AppData, where all is refused.
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\target");
        let temp = tempfile::tempdir_in(target).unwrap();
        let plan = sample(temp.path());
        assert_eq!(plan.to_move.len(), 2, "{plan:?}");
        let mut shown = String::new();
        let chosen = ask(&plan, &mut typed.as_bytes(), &mut |text| {
            shown.push_str(text);
            Ok(())
        });
        let name = |f: &PlannedFile| {
            f.info
                .path
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_string()
        };
        let names = chosen
            .unwrap()
            .map(|plan| plan.to_move.iter().map(name).collect());
        (names, shown)
    }

    #[test]
    fn only_numbers_and_yes_choose_a_file() {
        let (chosen, shown) = answers("1\nyes\n");
        assert_eq!(chosen, Some(vec!["copy.txt".to_string()]));
        // No synced file was chosen, so there is no second question.
        assert!(!shown.contains("other devices"));
    }

    #[test]
    fn every_other_answer_means_no() {
        for typed in [
            "",
            "\n",
            "0\nyes\n",
            "3\nyes\n",
            "1,x\nyes\n",
            "all\nyes\n",
            "1-2\nyes\n",
            "-1\nyes\n",
            "yes\nyes\n",
            "1",
            "1\n",
            "1\nno\n",
            "1\ny\n",
            "1\nYES\n",
            "1\n\nyes\n",
        ] {
            assert_eq!(answers(typed).0, None, "{typed:?}");
        }
    }

    #[test]
    fn synced_files_need_a_second_yes() {
        let (chosen, shown) = answers("1, 2\nyes\nyes\n");
        assert_eq!(chosen.map(|names| names.len()), Some(2));
        assert!(shown.contains("may also disappear from your other devices"));
        assert_eq!(answers("2\nyes\n").0, None);
        assert_eq!(answers("2\nyes\nno\n").0, None);
    }

    #[test]
    fn every_result_is_reported_with_its_reason() {
        let outcome = |path: &str, result| Outcome {
            path: PathBuf::from(path),
            result,
        };
        let failed = Refusal::MoveFailed("the drive is full".to_string());
        let text = outcome_text(&[
            outcome("a", Ok("3f9a1c07".to_string())),
            outcome("b", Err(Refusal::DifferentContent)),
            outcome("c", Err(failed)),
        ]);
        for part in [
            "quarantined: a\n    to undo: oopsback quarantine restore 3f9a1c07",
            "skipped: b\n    its content is different",
            "FAILED: c\n    the drive is full",
            "1 quarantined, 1 skipped, 1 failed",
        ] {
            assert!(text.contains(part), "missing {part:?} in:\n{text}");
        }
    }
}
