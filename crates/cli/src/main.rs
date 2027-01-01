//! The `oopsback` command. It only reads the arguments and calls the
//! feature crates; the real work lives in those crates so that the
//! future desktop app can reuse it.

#![forbid(unsafe_code)]

mod dupes;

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
    /// Find identical files. Only reads: never deletes, moves or changes anything
    #[command(after_help = dupes::EXIT_CODES)]
    Dupes {
        /// Folders to look in, including everything below them
        #[arg(required = true)]
        folders: Vec<PathBuf>,
        /// Ignore files smaller than this; 0 includes empty files
        #[arg(long, value_name = "BYTES", default_value_t = 1)]
        min_size: u64,
        /// Print JSON for other programs instead of text
        #[arg(long)]
        json: bool,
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

fn run(command: Command) -> Result<ExitCode, Error> {
    match command {
        Command::Dupes {
            folders,
            min_size,
            json,
        } => return dupes::run(&folders, min_size, json),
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
        Command::Clean { file } => oopsback_cleanup::remove_file_and_copies(&file),
        Command::Recover { source, output } => {
            oopsback_recovery::recover_deleted_files(&source, &output)
        }
    }
    .map(|()| ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(code) => code,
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

    const UNFINISHED: [&str; 3] = ["search", "clean", "recover"];

    #[test]
    fn help_lists_every_planned_command() {
        let help = Cli::command().render_help().to_string();
        for name in UNFINISHED.iter().chain(&["dupes"]) {
            assert!(help.contains(name), "--help is missing `{name}`:\n{help}");
        }
        assert!(help.contains("not implemented yet"));
    }

    #[test]
    fn every_unfinished_command_reports_not_implemented() {
        // Paths are only parsed, never opened: the stubs do not touch the disk.
        let cases: [&[&str]; 3] = [
            &["oopsback", "search", r"C:\Users\test"],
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
        for (args, name) in cases.iter().zip(UNFINISHED) {
            let cli = Cli::try_parse_from(*args).unwrap();
            let err = run(cli.command).unwrap_err();
            assert_eq!(err, Error::NotImplemented(name));
            assert_eq!(err.to_string(), format!("{name} is not implemented yet"));
        }
    }
}
