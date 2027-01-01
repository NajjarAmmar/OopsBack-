//! Files that are often needed exactly where they are, even if an identical
//! copy exists: programs, and the folders that programs manage themselves.

use std::fs;
use std::io;
use std::path::Path;

/// Programs, and files that run or install something.
const PROGRAM_EXTENSIONS: &[&str] = &[
    "exe",
    "dll",
    "sys",
    "msi",
    "msp",
    "msu",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "com",
    "scr",
    "cpl",
    "ocx",
    "drv",
    "efi",
    "mui",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "vbs",
    "jar",
];

/// Folders that belong to a program. Removing one file can break the rest.
const TOOL_FOLDERS: &[&str] = &["AppData", ".git", "node_modules"];

pub fn is_program_file(path: &Path) -> bool {
    has_extension(path, PROGRAM_EXTENSIONS)
}

/// `true` if any folder in the path is one of `TOOL_FOLDERS`.
pub fn in_tool_folder(path: &Path) -> bool {
    path.components().any(|part| {
        TOOL_FOLDERS
            .iter()
            .any(|name| part.as_os_str().eq_ignore_ascii_case(name))
    })
}

/// `true` if the folder holds a program directly, not in a folder below it.
/// Files next to a program usually belong to it.
pub fn folder_has_program(folder: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(folder)? {
        if has_extension(&entry?.path(), &["exe", "dll"]) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The top level of Downloads or Desktop, where installers lie next to
/// ordinary files that have nothing to do with them. Expects a real path.
pub fn is_downloads_or_desktop(folder: &Path) -> bool {
    let text = folder.to_string_lossy().to_lowercase();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let parts: Vec<&str> = text.split('\\').collect();
    match parts.as_slice() {
        [_drive, "users", _name, "downloads" | "desktop"] => true,
        // OneDrive can move the Desktop into its own folder.
        [_drive, "users", _name, cloud, "desktop"] => {
            *cloud == "onedrive" || cloud.starts_with("onedrive - ")
        }
        _ => false,
    }
}

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .is_some_and(|ext| list.iter().any(|wanted| ext.eq_ignore_ascii_case(wanted)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_files_are_recognised() {
        for name in ["a.exe", "a.DLL", "a.sys", "a.msi", "a.tar.ps1"] {
            assert!(is_program_file(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "exe", "a.exe.txt", "a.jpg"] {
            assert!(!is_program_file(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn tool_folders_are_recognised_at_any_depth() {
        for path in [
            r"C:\Users\me\AppData\Local\a.txt",
            r"\\?\D:\old\appdata\a.txt",
            r"D:\code\app\.git\objects\a",
            r"D:\code\app\Node_Modules\x\a.js",
        ] {
            assert!(in_tool_folder(Path::new(path)), "{path}");
        }
        assert!(!in_tool_folder(Path::new(r"D:\code\.github\a.yml")));
        assert!(!in_tool_folder(Path::new(r"D:\code\my.git\a.txt")));
    }

    #[test]
    fn only_the_top_level_of_downloads_and_desktop_counts() {
        let open = |p: &str| is_downloads_or_desktop(Path::new(p));
        assert!(open(r"\\?\C:\Users\me\Downloads"));
        assert!(open(r"C:\Users\me\Desktop"));
        assert!(open(r"C:\Users\me\OneDrive - Company\Desktop"));
        assert!(!open(r"C:\Users\me\Downloads\app"));
        assert!(!open(r"C:\Users\me\Documents\Downloads"));
        assert!(!open(r"D:\Downloads"));
    }
}
