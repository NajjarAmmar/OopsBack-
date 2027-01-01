//! The `oopsback` command. It only reads the arguments and calls the
//! feature crates; the real work lives in those crates so that the
//! future desktop app can reuse it.

#![forbid(unsafe_code)]

mod clean;
mod dupes;
mod output;
mod search;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use oopsback_core::Error;

/// OopsBack: find, clean up and recover files. Everything stays on your computer.
#[derive(Debug, Parser)]
#[command(name = "oopsback", version, author)]
// clap does not show the author by itself. Cargo takes it from Cargo.toml.
#[command(after_help = concat!("Author: ", env!("CARGO_PKG_AUTHORS")))]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

// The doc comment on each variant becomes its line in `--help`.
#[derive(Debug, Subcommand)]
enum Command {
    /// Search for files by name, type, size and date. Only reads
    #[command(after_help = search::EXIT_CODES)]
    Search(search::SearchArgs),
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
    /// Show which copies of a file could be deleted. A preview, unless you add --recycle
    #[command(after_help = clean::EXIT_CODES)]
    Clean {
        /// The file to keep
        file: PathBuf,
        /// Folders to look for copies in, including everything below them
        #[arg(long = "in", value_name = "FOLDER", required = true, num_args = 1..)]
        folders: Vec<PathBuf>,
        /// Choose copies to move to the Recycle Bin. Always asks first
        #[arg(long)]
        recycle: bool,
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
        Command::Search(args) => search::run(&args),
        Command::Dupes {
            folders,
            min_size,
            json,
        } => dupes::run(&folders, min_size, json),
        Command::Clean {
            file,
            folders,
            recycle,
        } => clean::run(&file, &folders, recycle),
        Command::Recover { source, output } => {
            oopsback_recovery::recover_deleted_files(&source, &output).map(|()| ExitCode::SUCCESS)
        }
    }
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

    #[test]
    fn help_lists_every_planned_command() {
        let help = Cli::command().render_help().to_string();
        for name in ["search", "dupes", "clean", "recover"] {
            assert!(help.contains(name), "--help is missing `{name}`:\n{help}");
        }
        assert!(help.contains("not implemented yet"));
    }

    #[test]
    fn help_names_the_author() {
        let help = Cli::command().render_help().to_string();
        assert!(help.contains("Author: Ammar Najjar"), "{help}");
    }

    #[test]
    fn every_unfinished_command_reports_not_implemented() {
        // Paths are only parsed, never opened: the stub does not touch the disk.
        let args = [
            "oopsback",
            "recover",
            "--source",
            r"E:\",
            "--output",
            r"C:\Recovered",
        ];
        let cli = Cli::try_parse_from(args).unwrap();
        let err = run(cli.command).unwrap_err();
        assert_eq!(err, Error::NotImplemented("recover"));
        assert_eq!(err.to_string(), "recover is not implemented yet");
    }
}
