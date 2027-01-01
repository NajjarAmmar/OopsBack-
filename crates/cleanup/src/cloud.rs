//! Recognises cloud-synced folders, so that we can warn about them.
//!
//! This can miss a folder: a cloud program may use any name. So it is only
//! good enough for a warning, never for deciding that a deletion is safe.

use std::path::{Path, PathBuf};

/// Windows sets these to the OneDrive folders of the current user.
const ONEDRIVE_VARIABLES: [&str; 3] = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"];

/// Folder names used by common cloud programs, in lower case.
const CLOUD_NAMES: &[&str] = &[
    "onedrive",
    "dropbox",
    "google drive",
    "googledrive",
    "my drive",
    "iclouddrive",
    "icloud drive",
    "icloudphotos",
    "icloud photos",
    "box",
    "box sync",
    "mega",
    "nextcloud",
    "owncloud",
    "pclouddrive",
    "syncthing",
];

/// The OneDrive folders of this user, as real paths.
pub fn known_roots() -> Vec<PathBuf> {
    ONEDRIVE_VARIABLES
        .iter()
        .filter_map(std::env::var_os)
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .collect()
}

pub fn is_cloud_path(path: &Path, roots: &[PathBuf]) -> bool {
    if roots.iter().any(|root| path.starts_with(root)) {
        return true;
    }
    // Only folders: a file called "Dropbox.pdf" says nothing.
    let Some(folder) = path.parent() else {
        return false;
    };
    folder.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_lowercase();
        // Work accounts use names such as "OneDrive - Company", and a second
        // Dropbox account "Dropbox (Personal)".
        CLOUD_NAMES.contains(&name.as_str())
            || name.starts_with("onedrive - ")
            || name.starts_with("dropbox (")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_folders_are_recognised_by_root_or_name() {
        let roots = [PathBuf::from(r"\\?\D:\Synced")];
        let cloud = |p: &str| is_cloud_path(Path::new(p), &roots);
        assert!(cloud(r"\\?\D:\Synced\a.txt"));
        assert!(cloud(r"C:\Users\me\OneDrive\a.txt"));
        assert!(cloud(r"C:\Users\me\OneDrive - Company\sub\a.txt"));
        assert!(cloud(r"D:\DROPBOX\a.txt"));
        assert!(cloud(r"G:\My Drive\a.txt"));

        assert!(!cloud(r"\\?\D:\Synced2\a.txt"));
        assert!(!cloud(r"C:\Users\me\Documents\Dropbox"));
        assert!(!cloud(r"C:\Users\me\Inbox\a.txt"));
    }
}
