//! The only place that opens user files. Everything that must be true before and
//! after reading a file is checked here.

use std::fs::File;
use std::fs::{self, Metadata, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use oopsback_core::FileInfo;

use crate::Reason;

// Windows file attributes that mean "the content is not on this computer".
// Values from Microsoft's "File Attribute Constants" page.
pub const OFFLINE: u32 = 0x0000_1000;
pub const RECALL_ON_OPEN: u32 = 0x0004_0000;
pub const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
/// "Always keep on this device": the content is here, but a cloud syncs it.
pub const PINNED: u32 = 0x0008_0000;

/// A function that returns a file's Windows attributes. `dyn Fn` means "any
/// function of this shape", which is how tests swap in a fake one.
pub type AttributeReader<'a> = &'a dyn Fn(&Path, &Metadata) -> u32;

/// The real one: what Windows itself reported.
pub fn windows_attributes(_path: &Path, metadata: &Metadata) -> u32 {
    metadata.file_attributes()
}

pub fn is_online_only(attributes: u32) -> bool {
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

/// Why a file could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    OnlineOnly,
    Problem(Reason),
}

// Lets `?` turn an I/O error into `Stopped`.
impl From<io::Error> for Stopped {
    fn from(err: io::Error) -> Self {
        Stopped::Problem(Reason::from_io(&err))
    }
}

/// Which file this really is, whatever name was used to reach it. Two hard
/// links to one file have the same identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId {
    volume: u64,
    index: u64,
}

/// What other programs may do to a file while we have it open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    /// Anything. A scan must not get in the way of other programs.
    Everything,
    /// Read, rename or delete, but not change the content.
    NoWriting,
    /// Only read.
    ReadOnly,
}

impl Sharing {
    /// The flags Windows uses: 1 = read, 2 = write, 4 = delete or rename.
    fn flags(self) -> u32 {
        match self {
            Sharing::Everything => 1 | 2 | 4,
            Sharing::NoWriting => 1 | 4,
            Sharing::ReadOnly => 1,
        }
    }
}

#[derive(Debug)]
pub struct OpenFile {
    pub file: File,
    pub id: FileId,
    /// How many names (hard links) the file has in total.
    pub names: u64,
}

/// Opens a file for reading, but only if its content is on this computer and
/// it is still the file we listed earlier.
pub fn open_unchanged(
    expected: &FileInfo,
    attributes: AttributeReader,
) -> Result<OpenFile, Stopped> {
    open_unchanged_sharing(expected, attributes, Sharing::Everything)
}

/// The same, but also limits what other programs can do while it is open.
pub fn open_unchanged_sharing(
    expected: &FileInfo,
    attributes: AttributeReader,
    sharing: Sharing,
) -> Result<OpenFile, Stopped> {
    let path = &expected.path;
    // `symlink_metadata` reads the attributes without opening the content, and
    // looks at a link itself rather than its target. We ask again here because
    // OneDrive may have moved the file to the cloud since we listed it.
    check(expected, path, &fs::symlink_metadata(path)?, attributes)?;

    let file = OpenOptions::new()
        .read(true)
        .share_mode(sharing.flags())
        .open(path)?;
    // The path could have been swapped between those two calls, so check what
    // we actually opened. Nothing has been read yet.
    check(expected, path, &file.metadata()?, attributes)?;

    let info = winapi_util::file::information(&file)?;
    // Some network drives give no identity. Then we cannot rule out that two
    // paths are one file, and calling them copies could cost the user both.
    if info.file_index() == 0 {
        let message = "this drive does not say which names are hard links";
        return Err(Stopped::Problem(Reason::Unreadable(message.to_string())));
    }
    Ok(OpenFile {
        id: FileId {
            volume: info.volume_serial_number(),
            index: info.file_index(),
        },
        names: info.number_of_links(),
        file,
    })
}

impl OpenFile {
    /// How many names the file has now. Moving it, even to the Recycle Bin,
    /// leaves this number alone. Deleting a name for good lowers it, even
    /// while we still have the file open.
    pub fn names_now(&self) -> io::Result<u64> {
        Ok(winapi_util::file::information(&self.file)?.number_of_links())
    }
}

/// Checks that an open file did not change while we were reading it.
pub fn still_unchanged(expected: &FileInfo, open: &OpenFile) -> Result<(), Stopped> {
    if same_state(expected, &open.file.metadata()?) {
        Ok(())
    } else {
        Err(Stopped::Problem(Reason::Changed))
    }
}

fn check(
    expected: &FileInfo,
    path: &Path,
    metadata: &Metadata,
    attributes: AttributeReader,
) -> Result<(), Stopped> {
    // Cloud check first: such a file must be left alone whatever else is true.
    if is_online_only(attributes(path, metadata)) {
        return Err(Stopped::OnlineOnly);
    }
    if same_state(expected, metadata) {
        Ok(())
    } else {
        Err(Stopped::Problem(Reason::Changed))
    }
}

fn same_state(expected: &FileInfo, metadata: &Metadata) -> bool {
    // An unknown time counts as changed: if we cannot tell, the answer is no.
    metadata.is_file()
        && metadata.len() == expected.size
        && expected.modified.is_some()
        && metadata.modified().ok() == expected.modified
}
