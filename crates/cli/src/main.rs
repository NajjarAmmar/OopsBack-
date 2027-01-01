//! The `oopsback` command. It only reads the arguments and calls the
//! feature crates; the real work lives in those crates so that the
//! future desktop app can reuse it.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use oopsback_core::Error;

/// OopsBack: find, clean up and recover files. Everything stays on your computer.
#[derive(Debug, Parser)]
#[command(name = "oopsback", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

// The doc comment on each variant becomes its line in `--help`.
#[derive(Debug, Subcommand)]
enum Command {
    /// Search for files by name, type or size (not implemented yet)
    Search {
        /// Folder to search in
        root: PathBuf,
        /// Part of the file name, ignoring case
        #[arg(long)]
        name: Option<String>,
        /// File extension without the dot, e.g. jpg
        #[arg(long)]
        ext: Option<String>,
        /// Smallest size in bytes
        #[arg(long)]
        min_size: Option<u64>,
        /// Largest size in bytes
        #[arg(long)]
        max_size: Option<u64>,
    },
    /// Find identical files (not implemented yet)
    Dupes {
        /// Folders to look in
        #[arg(required = true)]
        folders: Vec<PathBuf>,
    },
    /// Safely delete a file and its other copies, using the Recycle Bin (not implemented yet)
    Clean {
        /// The file to delete, together with its identical copies
        file: PathBuf,
    },
    /// Recover deleted files from a USB drive or SD card (not implemented yet)
    Recover {
        /// The drive to scan, e.g. E:\ (it is only ever read)
        #[arg(long)]
        source: PathBuf,
        /// Folder to save recovered files in; must be on a different disk
        #[arg(long)]
        output: PathBuf,
    },
}

fn run(command: Command) -> Result<(), Error> {
    match command {
        Command::Search {
            root,
            name,
            ext,
            min_size,
            max_size,
        } => {
            let query = oopsback_search::SearchQuery {
                name_contains: name,
                extension: ext,
                min_size,
                max_size,
                ..Default::default()
            };
            oopsback_search::search(&root, &query).map(|_| ())
        }
        Command::Dupes { folders } => oopsback_dedupe::find_duplicates(&folders).map(|_| ()),
        Command::Clean { file } => oopsback_cleanup::remove_file_and_copies(&file),
        Command::Recover { source, output } => {
            oopsback_recovery::recover_deleted_files(&source, &output)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("oopsback: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    const COMMANDS: [&str; 4] = ["search", "dupes", "clean", "recover"];

    #[test]
    fn help_lists_every_planned_command() {
        let help = Cli::command().render_help().to_string();
        for name in COMMANDS {
            assert!(help.contains(name), "--help is missing `{name}`:\n{help}");
        }
        assert!(help.contains("not implemented yet"));
    }

    #[test]
    fn every_command_reports_not_implemented() {
        // Paths are only parsed, never opened: the stubs do not touch the disk.
        let cases: [&[&str]; 4] = [
            &["oopsback", "search", r"C:\Users\test"],
            &["oopsback", "dupes", r"C:\Users\test"],
            &["oopsback", "clean", r"C:\Users\test\a.txt"],
            &[
                "oopsback",
                "recover",
                "--source",
                r"E:\",
                "--output",
                r"C:\Recovered",
            ],
        ];
        for (args, name) in cases.iter().zip(COMMANDS) {
            let cli = Cli::try_parse_from(*args).unwrap();
            let err = run(cli.command).unwrap_err();
            assert_eq!(err, Error::NotImplemented(name));
            assert_eq!(err.to_string(), format!("{name} is not implemented yet"));
        }
    }
}
