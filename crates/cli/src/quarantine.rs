//! `oopsback quarantine`: lists the files in quarantine and puts them back.

use std::fmt::Write as _;
use std::process::ExitCode;

use clap::Subcommand;
use oopsback_cleanup::{Contents, Quarantine, RestoreError};
use oopsback_core::Error;

use crate::output::{print, readable_path, readable_size, readable_time};

pub const EXIT_CODES: &str = "\
Exit codes:
  0  Finished
  1  The file was not restored. It is still in quarantine
  2  The command was typed wrongly
  3  The list is shown, but some items could not be read";

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Show every file in quarantine, on all connected drives
    List,
    /// Put one file back in its original place. Never overwrites anything
    Restore {
        /// The ID that "quarantine list" shows, such as 3f9a1c07
        id: String,
    },
}

pub fn run(action: &Action) -> Result<ExitCode, Error> {
    let quarantine = Quarantine::for_current_user()?;
    match action {
        Action::List => {
            let contents = quarantine.list();
            print(&list_text(&contents))?;
            let code = if contents.problems.is_empty() { 0 } else { 3 };
            Ok(ExitCode::from(code))
        }
        Action::Restore { id } => match quarantine.restore(id) {
            Ok(path) => {
                print(&format!("Restored: {}\n", readable_path(&path)))?;
                Ok(ExitCode::SUCCESS)
            }
            Err(why) => {
                eprintln!("{}", error_text(&why));
                Ok(ExitCode::FAILURE)
            }
        },
    }
}

fn error_text(why: &RestoreError) -> String {
    let mut text = format!("oopsback: not restored: {why}");
    if let RestoreError::Taken(path)
    | RestoreError::FolderMissing(path)
    | RestoreError::Changed(path) = why
    {
        let _ = write!(text, "\n  {}", readable_path(path));
    }
    text
}

fn list_text(contents: &Contents) -> String {
    let mut out = String::new();
    for item in &contents.items {
        // Writing into a String cannot fail, so the result can be ignored.
        let _ = writeln!(
            out,
            "{}  {}\n          {}, moved: {}",
            item.id,
            readable_path(&item.original),
            readable_size(item.size),
            readable_time(item.moved_at),
        );
    }
    if !contents.problems.is_empty() {
        let _ = writeln!(out, "\nCould not be read:");
        for (path, why) in &contents.problems {
            let _ = writeln!(out, "  {}\n    {why}", readable_path(path));
        }
    }
    let _ = match contents.items.len() {
        0 => writeln!(out, "No files to restore."),
        count => writeln!(
            out,
            "\nFiles in quarantine: {count}\nTo put one back: oopsback quarantine restore <ID>"
        ),
    };
    out
}
