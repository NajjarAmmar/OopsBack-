//! `oopsback search`: reads the filters and shows the files found.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::SystemTime;

use clap::Args;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use oopsback_core::Error;
use oopsback_search::{SearchQuery, SearchReport, search};
use serde_json::{Value, json};

use crate::output::{
    json_path, json_problems, print, readable_path, readable_size, scan_exit_code, write_problems,
};

pub const EXIT_CODES: &str = "\
Filters can be combined. A file must match all of them.

Exit codes:
  0  The search finished, whether or not it found files
  1  Nothing was searched, or the results could not be printed
  2  The command was typed wrongly
  3  The search finished, but some files or folders could not be read";

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Folders to search in, including everything below them
    #[arg(required = true)]
    folders: Vec<PathBuf>,
    /// Part of the file name, ignoring case
    #[arg(long, value_name = "TEXT")]
    name: Option<String>,
    /// File types by extension, e.g. jpg or jpg,png
    #[arg(
        long = "type",
        visible_alias = "ext",
        value_name = "EXT",
        value_delimiter = ','
    )]
    extensions: Vec<String>,
    /// Smallest size in bytes
    #[arg(long, value_name = "BYTES")]
    min_size: Option<u64>,
    /// Largest size in bytes
    #[arg(long, value_name = "BYTES")]
    max_size: Option<u64>,
    /// Modified on this day or later, e.g. 2026-01-31
    #[arg(long, value_name = "DATE", value_parser = start_of_day)]
    after: Option<SystemTime>,
    /// Modified before this day (the day itself is not included)
    #[arg(long, value_name = "DATE", value_parser = start_of_day)]
    before: Option<SystemTime>,
    /// Print JSON for other programs instead of text
    #[arg(long)]
    json: bool,
}

pub fn run(args: &SearchArgs) -> Result<ExitCode, Error> {
    let query = SearchQuery {
        name_contains: args.name.clone(),
        extensions: args.extensions.clone(),
        min_size: args.min_size,
        max_size: args.max_size,
        modified_from: args.after,
        modified_before: args.before,
    };
    let report = search(&args.folders, &query);
    let output = if args.json {
        format!("{:#}\n", to_json(&report))
    } else {
        let mut text = String::new();
        // Writing into a String cannot fail, so the result can be ignored.
        let _ = write_text(&mut text, &report);
        text
    };
    print(&output)?;
    Ok(ExitCode::from(scan_exit_code(
        report.folders_scanned,
        &report.problems,
    )))
}

/// The moment a day begins on this computer's clock.
fn start_of_day(text: &str) -> Result<SystemTime, String> {
    let date: Date = text
        .parse()
        .map_err(|_| "write the date as year-month-day, e.g. 2026-01-31".to_string())?;
    let start = date
        .to_zoned_datetime(TimeZone::system())
        .map_err(|err| err.to_string())?;
    SystemTime::try_from(start).map_err(|err| err.to_string())
}

/// In local time, for example "2026-01-31 14:05".
fn readable_time(time: Option<SystemTime>) -> String {
    time.and_then(|time| Timestamp::try_from(time).ok())
        .map(|time| time.to_zoned_datetime(TimeZone::system()))
        .map_or("unknown date".to_string(), |time| {
            time.strftime("%Y-%m-%d %H:%M").to_string()
        })
}

fn write_text(out: &mut String, report: &SearchReport) -> std::fmt::Result {
    for file in &report.files {
        let mark = if file.online_only {
            ", online-only"
        } else {
            ""
        };
        writeln!(out, "{}", readable_path(&file.info.path))?;
        writeln!(
            out,
            "    {}, {}{mark}",
            readable_size(file.info.size),
            readable_time(file.info.modified)
        )?;
    }
    writeln!(out)?;
    write_problems(out, &report.problems)?;
    writeln!(out, "Summary")?;
    writeln!(out, "  Files found:         {}", report.files.len())?;
    writeln!(out, "  Files scanned:       {}", report.files_scanned)?;
    writeln!(out, "  Folders scanned:     {}", report.folders_scanned)?;
    writeln!(
        out,
        "  Online-only folders: {} (not searched)",
        report.online_only_folders
    )?;
    writeln!(out, "  Links not followed:  {}", report.links)?;
    writeln!(out, "  Problems:            {}", report.problems.len())
}

fn to_json(report: &SearchReport) -> Value {
    let files: Vec<Value> = report
        .files
        .iter()
        .map(|file| {
            // In UTC, so that the result means the same on every computer.
            let modified = file
                .info
                .modified
                .and_then(|time| Timestamp::try_from(time).ok())
                .map(|time| time.to_string());
            json!({
                "path": json_path(&file.info.path),
                "size": file.info.size,
                "modified": modified,
                "online_only": file.online_only,
            })
        })
        .collect();
    json!({
        // Raised if the layout ever changes, so other programs can notice.
        "format": 1,
        "files": files,
        "problems": json_problems(&report.problems),
        "summary": {
            "files_found": report.files.len(),
            "files_scanned": report.files_scanned,
            "folders_scanned": report.folders_scanned,
            "online_only_folders": report.online_only_folders,
            "links": report.links,
            "problems": report.problems.len(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_begins_at_midnight_on_this_computer() {
        let time = start_of_day("2026-01-31").unwrap();
        assert_eq!(readable_time(Some(time)), "2026-01-31 00:00");
    }

    #[test]
    fn wrong_dates_are_rejected_with_an_example() {
        for wrong in ["31/01/2026", "2026-02-30", "yesterday", ""] {
            let message = start_of_day(wrong).unwrap_err();
            assert!(message.contains("2026-01-31"), "{wrong}: {message}");
        }
    }
}
