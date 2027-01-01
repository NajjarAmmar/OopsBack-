//! Moves files into a private folder, and back.
//!
//! Every move is one rename. Windows then changes only the file's place, never
//! its content, so hidden data streams, dates and permissions come along.
//! Nothing here can delete, overwrite or copy a file.
//!
//! Each item has its own folder inside the quarantine folder:
//!
//! ```text
//! 3f9a1c07\record.json   where the file came from, written first
//! 3f9a1c07\file          the file itself
//! ```
//!
//! So a crash leaves either the file in its old place, or the file here with a
//! complete record. An item folder without `file` means nothing was moved, or
//! it was restored already. We leave it, because we never delete.

use std::collections::hash_map::RandomState;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, SystemTime};

use oopsback_core::FileInfo;
use oopsback_scan::{
    Hash, QUARANTINE_FOLDER, Sharing, hash_start, is_in_quarantine, open_unchanged_sharing,
};
use renamore::rename_exclusive;
use serde_json::{Value, json};

use crate::execute::{Mover, VerifiedCopy};
use crate::{Checks, Refusal, risky, with_real_checks};

const RECORD: &str = "record.json";
const CONTENT: &str = "file";
/// Enough for the longest Windows path, even if JSON must escape all of it.
const MAX_RECORD_SIZE: u64 = 256 * 1024;

/// The quarantine folders of this computer, one for each drive.
#[derive(Debug, Clone)]
pub struct Quarantine {
    folders: Vec<PathBuf>,
}

/// A file in quarantine. Everything here comes from its record, which another
/// program could have changed, so check it before acting on it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Item {
    pub id: String,
    pub original: PathBuf,
    pub size: u64,
    /// `None` if the record holds an impossible date.
    pub moved_at: Option<SystemTime>,
    hash: Hash,
}

/// What is in quarantine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
    pub items: Vec<Item>,
    /// Places that could not be read, and why.
    pub problems: Vec<(PathBuf, String)>,
}

/// Why a file was not restored. It is then still in quarantine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    NotFound,
    /// Two drives hold an item with this ID.
    Ambiguous,
    BadRecord(String),
    /// Something else is in the original place. Holds that path.
    Taken(PathBuf),
    /// The original folder is gone, or the path now leads somewhere else.
    FolderMissing(PathBuf),
    /// OopsBack never moves files out of such a place, so the record is wrong.
    NotAllowed(Refusal),
    /// The content is not what the record says. Holds where the file is.
    Changed(PathBuf),
    Failed(String),
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RestoreError::NotFound => write!(f, "there is no file with this ID in quarantine"),
            RestoreError::Ambiguous => write!(f, "two drives have an item with this ID"),
            RestoreError::BadRecord(why) => write!(f, "its record cannot be used: {why}"),
            RestoreError::Taken(_) => write!(
                f,
                "something else is now in its original place, and OopsBack never \
                 overwrites. Move or rename that first, then try again"
            ),
            RestoreError::FolderMissing(_) => write!(
                f,
                "its original folder is missing, or the path now leads somewhere else. \
                 Create the folder again, then try again"
            ),
            RestoreError::NotAllowed(why) => {
                write!(f, "its record names a place OopsBack never uses: {why}")
            }
            RestoreError::Changed(_) => {
                write!(f, "its content is not the same as when it was moved")
            }
            RestoreError::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl Quarantine {
    /// On the drive with the user's profile, the folder is inside the profile,
    /// where other users of the computer cannot look. Other drives have no such
    /// place, so there it is at the top.
    pub fn for_current_user() -> io::Result<Self> {
        let home = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
        let home = fs::canonicalize(home)?;
        let home_drive = drive(&home).ok_or(io::ErrorKind::Unsupported)?;
        let mut folders = vec![home.join(QUARANTINE_FOLDER)];
        folders.extend(
            (b'C'..=b'Z')
                .filter(|letter| *letter != home_drive)
                .map(|letter| {
                    PathBuf::from(format!(r"\\?\{}:\{QUARANTINE_FOLDER}", char::from(letter)))
                }),
        );
        Ok(Quarantine { folders })
    }

    #[cfg(test)]
    pub(crate) fn at(folder: PathBuf) -> Self {
        Quarantine {
            folders: vec![folder],
        }
    }

    /// Everything in quarantine, on every drive that is connected.
    pub fn list(&self) -> Contents {
        let mut contents = Contents::default();
        for folder in &self.folders {
            if let Err(err) = list_folder(folder, &mut contents) {
                contents.problems.push((folder.clone(), err.to_string()));
            }
        }
        contents.items.sort_by_key(|item| item.moved_at);
        contents
    }

    /// Puts a file back where it was, and returns that path.
    pub fn restore(&self, id: &str) -> Result<PathBuf, RestoreError> {
        with_real_checks(|checks| self.restore_with(id, checks))
    }

    pub(crate) fn restore_with(&self, id: &str, checks: &Checks) -> Result<PathBuf, RestoreError> {
        let id = id.to_ascii_lowercase();
        // The ID becomes part of a path, so `..\other` must not get through.
        if !is_id(&id) {
            return Err(RestoreError::NotFound);
        }
        let found: Vec<PathBuf> = self
            .folders
            .iter()
            .map(|folder| folder.join(&id))
            .filter(|item| fs::symlink_metadata(item.join(CONTENT)).is_ok())
            .collect();
        let folder = match found.as_slice() {
            [] => return Err(RestoreError::NotFound),
            [one] => one,
            _ => return Err(RestoreError::Ambiguous),
        };
        let item = read_item(folder, &id).map_err(RestoreError::BadRecord)?;
        check_original(&item.original, folder, checks)?;

        // Keep it open, so that nobody can change it between check and move.
        let content = folder.join(CONTENT);
        let failed = |err: io::Error| RestoreError::Failed(err.to_string());
        let metadata = fs::symlink_metadata(&content).map_err(failed)?;
        if !metadata.is_file() || metadata.len() != item.size {
            return Err(RestoreError::Changed(content));
        }
        let info = FileInfo {
            path: content.clone(),
            size: item.size,
            modified: metadata.modified().ok(),
        };
        let stopped = |why| RestoreError::Failed(Refusal::from(why).to_string());
        let mut open = open_unchanged_sharing(&info, checks.attributes, Sharing::NoWriting)
            .map_err(stopped)?;
        if hash_start(&info, &mut open, item.size).map_err(stopped)? != item.hash {
            return Err(RestoreError::Changed(content));
        }

        // Fails if something appeared there a moment ago. It never overwrites.
        rename_exclusive(&content, &item.original).map_err(|err| match err.kind() {
            io::ErrorKind::AlreadyExists => RestoreError::Taken(item.original.clone()),
            _ => failed(err),
        })?;
        Ok(item.original)
    }

    /// Creates a new folder for one file and saves its record. The file itself
    /// is not touched yet.
    pub(crate) fn prepare(&self, copy: &VerifiedCopy) -> io::Result<(String, PathBuf)> {
        let original = copy.path().to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let same_drive = |folder: &&PathBuf| drive(folder) == drive(copy.path());
        let store = self
            .folders
            .iter()
            .find(same_drive)
            .ok_or_else(|| io::Error::other("there is no quarantine for this drive"))?;
        create_folder(store)?;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(io::Error::other)?;
        let record = json!({
            "version": 1,
            "original_path": original,
            "size": copy.info().size,
            "blake3": copy.hash().to_hex().as_str(),
            "moved_at_unix_seconds": now.as_secs(),
        })
        .to_string();

        // `create_dir` fails if the folder exists, so two moves, or two running
        // OopsBacks, can never share one.
        for _ in 0..20 {
            let id = new_id();
            if self.folders.iter().any(|folder| folder.join(&id).exists()) {
                continue;
            }
            let folder = store.join(&id);
            match fs::create_dir(&folder) {
                Ok(()) => {
                    write_record(&folder.join(RECORD), &record)?;
                    return Ok((id, folder));
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::other("no free ID for the quarantine"))
    }
}

impl Mover for &Quarantine {
    fn quarantine(&mut self, copy: &VerifiedCopy) -> Result<String, String> {
        let (id, folder) = self
            .prepare(copy)
            .map_err(|err| format!("the quarantine could not be prepared: {err}"))?;
        let content = folder.join(CONTENT);
        // Windows refuses this if the drives differ. We never copy instead.
        rename_exclusive(copy.path(), &content)
            .map_err(|err| format!("could not be moved, so it was left alone: {err}"))?;

        // The move used a path, and a path can be redirected at the last moment.
        // So make sure that what arrived is the file we checked.
        if copy.is_now_at(&content) {
            return Ok(id);
        }
        match rename_exclusive(&content, copy.path()) {
            Ok(()) => Err("another file was in its place, so it was put back".to_string()),
            Err(err) => Err(format!(
                "moved to quarantine as {id}, but it could not be confirmed or put back: {err}"
            )),
        }
    }
}

/// The record must be on the disk before the move. Otherwise a power cut could
/// leave a file here that nobody knows the origin of.
fn write_record(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

fn create_folder(folder: &Path) -> io::Result<()> {
    match fs::create_dir(folder) {
        Err(err) if err.kind() != io::ErrorKind::AlreadyExists => return Err(err),
        _ => {}
    }
    check_real_folder(folder)
}

/// On a shared drive, someone could put a junction here that leads elsewhere.
fn check_real_folder(folder: &Path) -> io::Result<()> {
    let is_folder = fs::symlink_metadata(folder)?.is_dir();
    if is_folder && same_path(&fs::canonicalize(folder)?, folder) {
        Ok(())
    } else {
        Err(io::Error::other("not a real folder, but a link or a file"))
    }
}

/// Exact, except for upper and lower case. Comparing with `==` would treat
/// `a\.\b` and `a\b` as equal.
fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn list_folder(folder: &Path, contents: &mut Contents) -> io::Result<()> {
    // No drive with this letter, or an empty card reader.
    let root: PathBuf = folder.components().take(2).collect();
    if fs::metadata(root).is_err() {
        return Ok(());
    }
    match check_real_folder(folder) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    }
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        match fs::symlink_metadata(path.join(CONTENT)) {
            Ok(_) => {}
            // Nothing was moved here, or it was restored.
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => {
                contents.problems.push((path, err.to_string()));
                continue;
            }
        }
        let id = path.file_name().and_then(|name| name.to_str());
        let item = match id.filter(|id| is_id(id)) {
            Some(id) => read_item(&path, id),
            None => Err("OopsBack did not create this folder".to_string()),
        };
        match item {
            Ok(item) => contents.items.push(item),
            // Say where the file is, so that it can still be found by hand.
            Err(why) => contents.problems.push((path.join(CONTENT), why)),
        }
    }
    Ok(())
}

fn read_item(folder: &Path, id: &str) -> Result<Item, String> {
    check_real_folder(folder).map_err(|err| err.to_string())?;
    let path = folder.join(RECORD);
    let text = read_limited(&path).map_err(|err| format!("the record cannot be read: {err}"))?;
    let record: Value =
        serde_json::from_slice(&text).map_err(|_| "the record is damaged".to_string())?;
    if record.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("the record has an unknown version".to_string());
    }
    let read = || {
        Some(Item {
            id: id.to_string(),
            original: PathBuf::from(record.get("original_path")?.as_str()?),
            size: record.get("size")?.as_u64()?,
            moved_at: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(
                record.get("moved_at_unix_seconds")?.as_u64()?,
            )),
            hash: Hash::from_hex(record.get("blake3")?.as_str()?).ok()?,
        })
    };
    read().ok_or_else(|| "the record is incomplete".to_string())
}

fn read_limited(path: &Path) -> io::Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other("it is not a file"));
    }
    let mut text = Vec::new();
    File::open(path)?
        .take(MAX_RECORD_SIZE + 1)
        .read_to_end(&mut text)?;
    if text.len() as u64 > MAX_RECORD_SIZE {
        return Err(io::Error::other("it is too large"));
    }
    Ok(text)
}

/// A changed record could ask us to put a file into the Startup folder, for
/// example. So only places that `clean` could have taken it from are allowed.
fn check_original(original: &Path, item: &Path, checks: &Checks) -> Result<(), RestoreError> {
    let bad = |why: &str| RestoreError::BadRecord(why.to_string());
    let (Some(parent), Some(name)) = (original.parent(), original.file_name()) else {
        return Err(bad("the original path is not a file path"));
    };
    // `a.txt:b` would hide the file inside another one, as a data stream.
    if name.to_string_lossy().contains([':', '/']) {
        return Err(bad("the original name is not a normal file name"));
    }
    if drive(original).is_none() || drive(original) != drive(item) {
        return Err(bad("the original place is not on the same drive"));
    }
    let refusal = if (checks.is_protected)(original) {
        Some(Refusal::Protected)
    } else if (checks.in_tool_folder)(original) {
        Some(Refusal::ToolFolder)
    } else if risky::is_program_file(original) {
        Some(Refusal::ProgramFile)
    } else if is_in_quarantine(original) {
        Some(Refusal::InQuarantine)
    } else {
        None
    };
    if let Some(why) = refusal {
        return Err(RestoreError::NotAllowed(why));
    }
    // The real path of the folder, so `..` and junctions cannot lead elsewhere.
    match fs::canonicalize(parent) {
        Ok(real) if same_path(&real, parent) => {}
        _ => return Err(RestoreError::FolderMissing(parent.to_path_buf())),
    }
    if fs::symlink_metadata(original).is_ok() {
        return Err(RestoreError::Taken(original.to_path_buf()));
    }
    Ok(())
}

/// The drive letter of a real path such as `\\?\C:\folder`.
fn drive(path: &Path) -> Option<u8> {
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) => Some(letter.to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    }
}

fn is_id(text: &str) -> bool {
    text.len() == 8 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Short enough to type. The standard library has no random numbers, but it
/// gives every `RandomState` a random seed.
fn new_id() -> String {
    format!("{:08x}", RandomState::new().build_hasher().finish() >> 32)
}
