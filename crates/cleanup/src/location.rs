use std::fs;
use std::path::{Path, PathBuf};

use oopsback_scan::is_in_quarantine;

use crate::{Checks, Refusal, risky};

/// Asks Windows where `path` really is.
///
/// `D:\Stuff\a.txt` looks harmless, but `D:\Stuff` may be a junction into
/// `C:\Windows`, and `C:\PROGRA~1` is `C:\Program Files`.
pub fn real_location(path: &Path) -> Result<PathBuf, Refusal> {
    let unresolvable = |err: std::io::Error| Refusal::Unresolvable(err.to_string());
    // Moving a link is not the same as moving the file it points to.
    if fs::symlink_metadata(path)
        .map_err(unresolvable)?
        .is_symlink()
    {
        return Err(Refusal::Link);
    }
    let real = fs::canonicalize(path).map_err(unresolvable)?;
    if is_in_quarantine(&real) {
        return Err(Refusal::InQuarantine);
    }
    Ok(real)
}

/// The real location, if a file may be moved away from there. The order matters: only
/// the real path can be compared with the folders we must not touch.
pub fn safe_location(path: &Path, checks: &Checks) -> Result<PathBuf, Refusal> {
    let real = real_location(path)?;
    if (checks.is_protected)(&real) {
        return Err(Refusal::Protected);
    }
    if (checks.in_tool_folder)(&real) {
        return Err(Refusal::ToolFolder);
    }
    if risky::is_program_file(&real) {
        return Err(Refusal::ProgramFile);
    }
    let folder = real.parent().ok_or(Refusal::Protected)?;
    // If the folder cannot be listed, we cannot rule out a program.
    if !(checks.is_downloads_or_desktop)(folder)
        && risky::folder_has_program(folder).unwrap_or(true)
    {
        return Err(Refusal::ProgramFolder);
    }
    Ok(real)
}
