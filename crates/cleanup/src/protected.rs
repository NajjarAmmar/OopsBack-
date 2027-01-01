//! Decides from the path text alone whether a path is off limits for cleanup.
//!
//! IMPORTANT: a text check is NOT enough on its own. Before any real
//! deletion we must also ask Windows for the final, real path, because:
//! - a symbolic link or junction such as `D:\Stuff` can point into `C:\Windows`;
//! - a short 8.3 name such as `C:\PROGRA~1` can mean `C:\Program Files`;
//! - the path could change between this check and the delete.
//!
//! So this check is one layer. It "fails closed": anything it does not fully
//! understand counts as protected. Saying no to a safe path is a small
//! annoyance; saying yes to a system path could break someone's computer.

use std::path::Path;

/// Folders and files directly under a drive root that must never be cleaned.
/// We check every drive letter, because Windows can live on any drive and
/// programs can be installed on any drive.
const PROTECTED_TOP_LEVEL: &[&str] = &[
    "Windows",
    // The previous Windows, which is needed to go back after an upgrade.
    "Windows.old",
    "$Windows.~BT",
    "$Windows.~WS",
    "$SysReset",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "$Recycle.Bin",
    "$WinREAgent",
    "System Volume Information",
    "Recovery",
    "Boot",
    "Config.Msi",
    "bootmgr",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
];

/// Returns `true` if cleanup must never touch `path`.
pub fn is_protected_path(path: &Path) -> bool {
    match components_after_drive(path) {
        Some(components) => is_protected_location(&components),
        // Not a form we understand: fail closed.
        None => true,
    }
}

/// Splits a full path like `C:\Users\x` into `["Users", "x"]`.
///
/// Returns `None` for anything that is not a plain, absolute, drive-letter
/// path: relative paths, network paths, device paths, `..`, and so on.
fn components_after_drive(path: &Path) -> Option<Vec<String>> {
    // Paths that are not valid Unicode cannot be compared reliably.
    let text = path.to_str()?;
    // Windows accepts both separators, so we turn them all into `\`.
    let text = text.replace('/', "\\");

    // `\\?\C:\...` is the same place as `C:\...`, written in the "long path"
    // form. Other `\\?\` forms (UNC, Volume{GUID}) fail the checks below.
    let rest = text.strip_prefix(r"\\?\").unwrap_or(&text);

    // It must be a drive letter, then `:\`. This rejects relative paths
    // (`docs\a.txt`), drive-relative paths (`C:docs`), root-relative paths
    // (`\Windows`), network paths (`\\server\share`) and devices (`\\.\...`).
    let first = rest.chars().next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    // The first character is ASCII, so byte 1 is a safe place to split.
    let after_letter = rest.get(1..)?;
    let tail = after_letter.strip_prefix(":\\")?;

    let mut components = Vec::new();
    for part in tail.split('\\') {
        // `C:\a\\b` means `C:\a\b` to Windows, so empty parts are skipped.
        if part.is_empty() {
            continue;
        }
        if !is_plain_name(part) {
            return None;
        }
        components.push(part.to_owned());
    }
    Some(components)
}

/// `true` if `name` is an ordinary file or folder name that means exactly
/// what it says. Anything Windows might reinterpret is rejected.
fn is_plain_name(name: &str) -> bool {
    // `..` could climb out of a safe folder into a protected one.
    if name == "." || name == ".." {
        return false;
    }
    // Windows silently drops trailing dots and spaces, so `Windows.`
    // and `Windows ` both open `Windows`.
    if name.ends_with('.') || name.ends_with(' ') {
        return false;
    }
    // `:` would mean a drive or an alternate data stream (`file:stream`).
    // The others are not allowed in names and suggest a wildcard or trick.
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    // Looks like an 8.3 short name (`PROGRA~1`). We cannot know what it
    // stands for without asking Windows, so we treat it as unknown.
    if looks_like_short_name(name) {
        return false;
    }
    true
}

/// `true` if `name` contains `~` followed by a digit, as 8.3 names do.
fn looks_like_short_name(name: &str) -> bool {
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '~' && chars.peek().is_some_and(|next| next.is_ascii_digit()) {
            return true;
        }
    }
    false
}

/// Checks the parts of a path (after the drive) against the protected list.
/// Comparing whole parts means `C:\WindowsOld` does not match `C:\Windows`.
fn is_protected_location(components: &[String]) -> bool {
    let Some(top) = components.first() else {
        // The drive root itself, such as `C:\`.
        return true;
    };
    // Windows compares names without regard to case.
    if PROTECTED_TOP_LEVEL
        .iter()
        .any(|protected| top.eq_ignore_ascii_case(protected))
    {
        return true;
    }
    if top.eq_ignore_ascii_case("Users") && is_protected_in_users(components) {
        return true;
    }
    // `C:\Users\<anyone>\AppData` holds per-user installed programs and
    // app settings, so it counts as a program folder.
    if let [users, _name, appdata, ..] = components
        && users.eq_ignore_ascii_case("Users")
        && appdata.eq_ignore_ascii_case("AppData")
    {
        return true;
    }
    false
}

/// Checks a path that starts with `C:\Users`.
fn is_protected_in_users(components: &[String]) -> bool {
    match components {
        // `C:\Users` itself, or someone's whole profile folder.
        [_] | [_, _] => true,
        // The template Windows copies for every new user.
        [_, name, ..] if name.eq_ignore_ascii_case("Default") => true,
        // NTUSER.DAT holds the user's settings. Without it they cannot sign in
        // properly. Its log files start the same way.
        [_, _, file] => file.to_ascii_lowercase().starts_with("ntuser."),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protected(p: &str) -> bool {
        is_protected_path(Path::new(p))
    }

    #[test]
    fn system_and_program_folders_are_protected() {
        assert!(protected(r"C:\Windows"));
        assert!(protected(r"C:\Windows\System32\kernel32.dll"));
        assert!(protected(r"C:\Program Files\App\app.exe"));
        assert!(protected(r"C:\Program Files (x86)\App"));
        assert!(protected(r"C:\ProgramData\App\settings.ini"));
        assert!(protected(r"C:\Users\test\AppData\Local\App"));
        assert!(protected(r"C:\pagefile.sys"));
        // Any drive, because Windows and programs can be on any drive.
        assert!(protected(r"D:\Program Files\Game"));
        // The drive root itself.
        assert!(protected(r"C:\"));
    }

    #[test]
    fn user_profiles_and_the_previous_windows_are_protected() {
        assert!(protected(r"C:\Users"));
        assert!(protected(r"C:\Users\test"));
        assert!(protected(r"c:\users\Default\Documents\a.txt"));
        assert!(protected(r"C:\Users\test\NTUSER.DAT"));
        assert!(protected(r"C:\Users\test\ntuser.dat.LOG1"));
        assert!(protected(r"C:\Windows.old\Users\test\a.txt"));
        assert!(protected(r"C:\$Windows.~BT\a.txt"));

        assert!(!protected(r"C:\Users\test\a.txt"));
        assert!(!protected(r"C:\Users\Public\Documents\a.txt"));
        assert!(!protected(r"C:\Users\test\Documents\ntuser.dat"));
    }

    #[test]
    fn case_is_ignored() {
        assert!(protected(r"c:\windows\system32"));
        assert!(protected(r"C:\WINDOWS"));
        assert!(protected(r"C:\pRoGrAm FiLeS\App"));
    }

    #[test]
    fn both_slash_styles_are_accepted() {
        assert!(protected("C:/Windows/System32"));
        assert!(protected(r"C:/Program Files\App"));
        assert!(!protected("C:/Users/test/Documents/report.docx"));
    }

    #[test]
    fn long_path_prefix_is_understood() {
        assert!(protected(r"\\?\C:\Windows\System32"));
        assert!(!protected(r"\\?\D:\Photos\holiday.jpg"));
    }

    #[test]
    fn whole_components_are_compared_not_prefixes() {
        assert!(!protected(r"C:\WindowsOld\file.txt"));
        assert!(!protected(r"C:\Program Files Backup\file.txt"));
        assert!(!protected(r"C:\Users\test\Documents\Windows\notes.txt"));
        assert!(!protected(r"C:\Users\test\Documents\AppData\notes.txt"));
    }

    #[test]
    fn ordinary_user_files_are_not_protected() {
        assert!(!protected(r"C:\Users\test\Documents\report.docx"));
        assert!(!protected(r"D:\Photos\2024\holiday.jpg"));
        assert!(!protected(r"C:\Users\test\Desktop\~$draft.docx"));
    }

    #[test]
    fn relative_paths_are_protected() {
        assert!(protected("report.docx"));
        assert!(protected(r"Documents\report.docx"));
        // Relative to the current folder on drive C:.
        assert!(protected(r"C:Documents\report.docx"));
        // Relative to the root of the current drive.
        assert!(protected(r"\Users\test\report.docx"));
        assert!(protected(""));
    }

    #[test]
    fn dot_dot_and_dot_are_protected() {
        assert!(protected(r"C:\Users\test\..\..\Windows"));
        assert!(protected(r"C:\Users\test\..\other\file.txt"));
        assert!(protected(r"C:\Users\.\test\file.txt"));
        assert!(protected("C:/Users/test/../../Windows"));
    }

    #[test]
    fn forms_we_do_not_understand_are_protected() {
        // Network share.
        assert!(protected(r"\\server\share\file.txt"));
        assert!(protected(r"\\?\UNC\server\share\file.txt"));
        // Device and volume paths.
        assert!(protected(r"\\.\PhysicalDrive0"));
        assert!(protected(
            r"\\?\Volume{12345678-1234-1234-1234-123456789abc}\file.txt"
        ));
        // Trailing dot or space: Windows would open `Windows`.
        assert!(protected(r"C:\Windows.\System32"));
        assert!(protected(r"C:\Windows \System32"));
        // Alternate data stream.
        assert!(protected(r"C:\Users\test\file.txt:hidden"));
        // Wildcards.
        assert!(protected(r"C:\Users\test\*.txt"));
        // 8.3 short name: could be `Program Files`.
        assert!(protected(r"C:\PROGRA~1\App\app.exe"));
        // Just a drive letter, no root.
        assert!(protected("C:"));
    }
}
