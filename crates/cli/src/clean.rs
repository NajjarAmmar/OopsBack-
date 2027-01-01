//! `oopsback clean`: shows what a cleanup would do. With `--recycle` it asks
//! which copies to move to the Recycle Bin, if that is switched on in this build.

use std::fmt::Write as _;
use std::io::{BufRead, IsTerminal, stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use oopsback_cleanup::{
    Deleter, FileCopy, Outcome, Plan, PlannedFile, Refusal, Warning, execute, preview,
};
use oopsback_core::Error;
use oopsback_dedupe::{DuplicateFile, Report, find_copies};

use crate::output::{print, readable_path, readable_size, scan_exit_code, write_problems};

pub const EXIT_CODES: &str = "\
The file you name is always kept. Without --recycle this is only a preview.

With --recycle you choose copies from a numbered list and confirm by typing
\"yes\". Files only ever go to the Recycle Bin. Real recycling is switched off in
the normal build: see docs/THREAT_MODEL.md, G6.

Exit codes:
  0  Finished, whether or not there are copies, or you cancelled
  1  The file could not be checked, no folder could be scanned, or --recycle
     is not possible here
  2  The command was typed wrongly
  3  Finished, but some files were refused, skipped, failed or had a problem";

pub fn run(file: &Path, folders: &[PathBuf], recycle: bool) -> Result<ExitCode, Error> {
    // Find out before a long scan, not after it.
    let mut deleter = None;
    if recycle {
        // A script must never be able to answer the questions.
        if !stdin().is_terminal() || !stdout().is_terminal() {
            return Err(Error::Refused(
                "--recycle needs a person at an interactive terminal",
            ));
        }
        deleter = real_deleter();
        if deleter.is_none() {
            return Err(Error::Refused(
                "real recycling is switched off in this build. Run clean without --recycle for a preview",
            ));
        }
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
    let _ = write_text(&mut text, &plan, &found.report, recycle);
    print(&text)?;
    let code = exit_code(&plan, &found.report);

    let Some(mut deleter) = deleter else {
        return Ok(ExitCode::from(code));
    };
    let Some(chosen) = ask(&plan, &mut stdin().lock(), &mut print)? else {
        print("Nothing was recycled.\n")?;
        return Ok(ExitCode::from(code));
    };
    let outcomes = match execute(&chosen, deleter.as_mut()) {
        Ok(outcomes) => outcomes,
        Err(why) => {
            eprintln!("oopsback: nothing was recycled. The file to keep failed its check: {why}");
            return Ok(ExitCode::FAILURE);
        }
    };
    print(&outcome_text(&outcomes))?;
    let all_done = outcomes.iter().all(|outcome| outcome.result.is_ok());
    Ok(ExitCode::from(if all_done { code } else { 3 }))
}

#[cfg(feature = "recycle-bin")]
fn real_deleter() -> Option<Box<dyn Deleter>> {
    Some(Box::new(oopsback_cleanup::RecycleBin))
}

/// Without the feature there is nothing in the program that could delete.
#[cfg(not(feature = "recycle-bin"))]
fn real_deleter() -> Option<Box<dyn Deleter>> {
    None
}

/// Asks which copies to recycle, and then for a "yes". Anything unexpected
/// means no. Returns only what was chosen, or `None`.
fn ask(
    plan: &Plan,
    input: &mut dyn BufRead,
    say: &mut dyn FnMut(&str) -> Result<(), Error>,
) -> Result<Option<Plan>, Error> {
    if plan.delete.is_empty() {
        return Ok(None);
    }
    say("\nWhich copies should go to the Recycle Bin?\n\
         Type their numbers, such as 1,3 - or press Enter to cancel: ")?;
    let Some(chosen) = numbers(&answer(input)?).and_then(|numbers| plan.select(&numbers)) else {
        say("No valid numbers.\n")?;
        return Ok(None);
    };

    let mut text = String::from("\nThese files will go to the Recycle Bin:\n");
    for name in chosen.delete.iter().flat_map(PlannedFile::names) {
        let _ = writeln!(text, "  {}", readable_path(name));
    }
    let _ = writeln!(
        text,
        "This one stays:\n  {}\n\
         If the Recycle Bin is full, Windows permanently removes its oldest files.",
        readable_path(&chosen.keep.info.path)
    );
    text.push_str("Type yes to continue: ");
    say(&text)?;
    if answer(input)? != "yes" {
        return Ok(None);
    }

    let synced: Vec<&PlannedFile> = chosen
        .delete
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
/// because guessing what was meant could delete the wrong file.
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
            Ok(()) => (0, "recycled"),
            // Windows tried and could not, as opposed to a check that said no.
            Err(Refusal::DeleteFailed(_) | Refusal::DeletedForGood) => (2, "FAILED"),
            Err(_) => (1, "skipped"),
        };
        if let Some(count) = counts.get_mut(kind) {
            *count += 1;
        }
        let _ = writeln!(out, "  {label}: {}", readable_path(&outcome.path));
        if let Err(why) = &outcome.result {
            let _ = writeln!(out, "    {why}");
        }
    }
    let [recycled, skipped, failed] = counts;
    let _ = writeln!(
        out,
        "{recycled} recycled, {skipped} skipped, {failed} failed"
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

fn write_text(out: &mut String, plan: &Plan, report: &Report, recycle: bool) -> std::fmt::Result {
    if !recycle {
        writeln!(out, "PREVIEW ONLY: nothing was deleted.\n")?;
    }
    writeln!(out, "Would keep:")?;
    write_file(out, "  ", &plan.keep)?;
    writeln!(out)?;

    if plan.delete.is_empty() {
        writeln!(out, "Would delete: nothing")?;
    } else {
        writeln!(
            out,
            "Would delete {} of {} each, freeing {}:",
            if plan.delete.len() == 1 {
                "1 copy".to_string()
            } else {
                format!("{} copies", plan.delete.len())
            },
            readable_size(plan.keep.info.size),
            readable_size(plan.reclaimable()),
        )?;
        for (index, file) in plan.delete.iter().enumerate() {
            write_file(out, &format!("  {}. ", index + 1), file)?;
            for warning in &file.warnings {
                let text = match warning {
                    Warning::CloudSynced => {
                        "in a cloud-synced folder: deleting it here may delete it on all devices"
                    }
                    Warning::NamesElsewhere => {
                        "has other hard links outside these folders: deleting it frees nothing"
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
        assert_eq!(plan.delete.len(), 2, "{plan:?}");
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
            .map(|plan| plan.delete.iter().map(name).collect());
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
        let failed = Refusal::DeleteFailed("the Recycle Bin is not available".to_string());
        let text = outcome_text(&[
            outcome("a", Ok(())),
            outcome("b", Err(Refusal::DifferentContent)),
            outcome("c", Err(failed)),
        ]);
        for part in [
            "recycled: a\n",
            "skipped: b\n    its content is different",
            "FAILED: c\n    the Recycle Bin is not available",
            "1 recycled, 1 skipped, 1 failed",
        ] {
            assert!(text.contains(part), "missing {part:?} in:\n{text}");
        }
    }

    #[test]
    fn the_normal_build_has_no_real_deleter() {
        assert_eq!(real_deleter().is_some(), cfg!(feature = "recycle-bin"));
    }
}
