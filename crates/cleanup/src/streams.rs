//! Finds alternate data streams: hidden extra data that NTFS can attach to a
//! file. Our comparison does not see it, so such a file is no exact copy.
//!
//! Rust's standard library cannot list streams, and calling Windows directly
//! needs `unsafe`. So we ask the PowerShell that is part of Windows.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Streams {
    /// Only the main content, and perhaps the "downloaded from the internet"
    /// mark (Zone.Identifier), which holds nothing of the user's.
    Clean,
    Extra,
    /// We could not tell, for example because the drive has no streams.
    Unknown,
}

// Paths arrive as input, one per line, and never as part of the script. So a
// strange file name cannot become a command.
const SCRIPT: &str = r"$ErrorActionPreference = 'Stop'
$in = New-Object IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
while ($null -ne ($path = $in.ReadLine())) {
  try {
    $all = @(Get-Item -LiteralPath $path -Stream * -Force)
    $extra = @($all | Where-Object { $_.Stream -cne ':$DATA' -and $_.Stream -ine 'Zone.Identifier' })
    if ($all.Count -eq 0) { 'unknown' } elseif ($extra.Count -eq 0) { 'clean' } else { 'extra' }
  } catch { 'unknown' }
}";

/// Checks several files in one go, because starting PowerShell is slow.
/// Returns one answer for each path, in the same order.
pub fn check(paths: &[PathBuf]) -> Vec<Streams> {
    let unknown = vec![Streams::Unknown; paths.len()];
    if paths.is_empty() {
        return unknown;
    }
    match ask_powershell(paths) {
        // A missing or extra line means we cannot know which answer is whose.
        Ok(answers) if answers.len() == paths.len() => answers,
        _ => unknown,
    }
}

fn ask_powershell(paths: &[PathBuf]) -> io::Result<Vec<Streams>> {
    let mut input = String::new();
    for path in paths {
        input.push_str(&line_for(path).ok_or(io::ErrorKind::InvalidInput)?);
        input.push('\n');
    }
    // The full path, so that no other "powershell.exe" can be started instead.
    let windows = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
    let program = Path::new(&windows).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child = Command::new(program)
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // Written by a second thread: if both programs waited for each other to
    // read first, they would wait for ever.
    let stdin = child.stdin.take();
    let writer = std::thread::spawn(move || stdin.map(|mut pipe| pipe.write_all(input.as_bytes())));
    let output = child.wait_with_output()?;
    if !matches!(writer.join(), Ok(Some(Ok(())))) || !output.status.success() {
        return Err(io::ErrorKind::Other.into());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| match line {
            "clean" => Streams::Clean,
            "extra" => Streams::Extra,
            _ => Streams::Unknown,
        })
        .collect())
}

/// PowerShell does not accept every `\\?\` path, so we pass the plain one.
/// `None` if that could mean another file, or cannot be written as one line.
fn line_for(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    let plain = text.strip_prefix(r"\\?\").unwrap_or(text);
    let safe =
        !plain.contains(['\r', '\n']) && !plain.split('\\').any(|name| name.ends_with(['.', ' ']));
    safe.then(|| plain.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn hidden_streams_are_found_in_real_files() {
        let temp = tempfile::tempdir().unwrap();
        let file = |name: &str, stream: Option<&str>| {
            let path = temp.path().join(name);
            fs::write(&path, "content").unwrap();
            if let Some(stream) = stream {
                fs::write(temp.path().join(format!("{name}:{stream}")), "more").unwrap();
            }
            path
        };
        // Names with characters that PowerShell would treat as special.
        let paths = [
            file("plain $(1) ملف.txt", None),
            file("web.txt", Some("Zone.Identifier")),
            file("extra [1].txt", Some("hidden")),
            temp.path().join("missing"),
        ];
        use Streams::{Clean, Extra, Unknown};
        assert_eq!(check(&paths), [Clean, Clean, Extra, Unknown]);
        assert_eq!(check(&[]), []);
    }

    #[test]
    fn paths_that_could_be_misread_are_not_asked_about() {
        for path in ["C:\\a\nb", r"C:\a.", r"\\?\C:\a \b"] {
            assert_eq!(line_for(Path::new(path)), None);
        }
        let plain = line_for(Path::new(r"\\?\C:\a\b.txt"));
        assert_eq!(plain.as_deref(), Some(r"C:\a\b.txt"));
    }
}
