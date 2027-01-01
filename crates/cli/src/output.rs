//! Shared by all commands: turning paths, sizes and problems into text or JSON.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use oopsback_core::Error;
use oopsback_scan::{Problem, Reason};
use serde_json::{Value, json};

/// Prints without `println!`, which panics when the reader closes early
/// (`| more`).
pub fn print(text: &str) -> Result<(), Error> {
    let mut out = std::io::stdout();
    out.write_all(text.as_bytes())?;
    // Otherwise a question without a line break appears only after the answer.
    out.flush()?;
    Ok(())
}

/// The exit code of a command that scans folders. The meanings are in `--help`.
pub fn scan_exit_code(folders_scanned: u64, problems: &[Problem]) -> u8 {
    if folders_scanned == 0 {
        1
    } else if problems.is_empty() {
        0
    } else {
        3
    }
}

pub fn write_problems(out: &mut String, problems: &[Problem]) -> std::fmt::Result {
    if problems.is_empty() {
        return Ok(());
    }
    writeln!(out, "Left out because of a problem:")?;
    for problem in problems {
        let path = readable_path(&problem.path);
        writeln!(out, "  {path}: {}", problem.reason)?;
    }
    writeln!(out)
}

pub fn json_problems(problems: &[Problem]) -> Vec<Value> {
    problems
        .iter()
        .map(|problem| {
            let kind = match problem.reason {
                Reason::Unreadable(_) => "unreadable",
                Reason::Vanished => "vanished",
                Reason::Changed => "changed",
            };
            json!({
                "path": json_path(&problem.path),
                "kind": kind,
                "message": problem.reason.to_string(),
            })
        })
        .collect()
}

/// The exact path, because another program may act on it. JSON text must be
/// valid Unicode but Windows names need not be, so such a path becomes a list
/// of its raw UTF-16 numbers instead of a wrong name.
pub fn json_path(path: &Path) -> Value {
    use std::os::windows::ffi::OsStrExt;
    match path.to_str() {
        Some(text) => json!(text),
        None => json!({ "utf16": path.as_os_str().encode_wide().collect::<Vec<u16>>() }),
    }
}

/// A path for people to read.
pub fn readable_path(path: &Path) -> String {
    // Invalid Unicode is shown as the replacement character.
    let text = path.to_string_lossy();
    let mut out = String::new();
    for c in without_long_prefix(&text).chars() {
        // A file name is untrusted. Control characters could send commands to
        // the terminal, and direction overrides can disguise a name such as
        // "exe.jpg". Ordinary Arabic text needs neither, so it is unaffected.
        let direction_control = matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
        if c.is_control() || direction_control {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Removes the `\\?\` that Windows puts before full paths.
fn without_long_prefix(path: &str) -> String {
    // Without the prefix, Windows ignores a final dot or space, so the shorter
    // path would name a different file. Keep the prefix in that case.
    if path.split('\\').any(|name| name.ends_with(['.', ' '])) {
        return path.to_string();
    }
    if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    match path.strip_prefix(r"\\?\") {
        // Only drive paths: others, such as \\?\Volume{...}, need the prefix.
        Some(rest) if rest.get(1..3) == Some(r":\") => rest.to_string(),
        _ => path.to_string(),
    }
}

/// In local time, for example "2026-01-31 14:05".
pub fn readable_time(time: Option<SystemTime>) -> String {
    time.and_then(|time| Timestamp::try_from(time).ok())
        .map(|time| time.to_zoned_datetime(TimeZone::system()))
        .map_or("unknown date".to_string(), |time| {
            time.strftime("%Y-%m-%d %H:%M").to_string()
        })
}

/// For example "1.5 MiB (1572864 bytes)".
pub fn readable_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "";
    for next in ["KiB", "MiB", "GiB", "TiB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if unit.is_empty() {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {unit} ({bytes} bytes)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_send_commands_to_the_terminal() {
        let shown = readable_path(Path::new("C:\\a\u{9b}31m\u{202e}gpj.exe"));
        assert_eq!(shown, r"C:\a\u{9b}31m\u{202e}gpj.exe");
    }

    #[test]
    fn long_path_prefix_is_removed_only_when_safe() {
        assert_eq!(without_long_prefix(r"\\?\C:\a\b"), r"C:\a\b");
        assert_eq!(without_long_prefix(r"\\?\UNC\pc\share"), r"\\pc\share");
        for kept in [r"\\?\C:\a.", r"\\?\C:\a \b", r"\\?\Volume{1}\a"] {
            assert_eq!(without_long_prefix(kept), kept);
        }
    }
}
