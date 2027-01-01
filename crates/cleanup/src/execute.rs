//! The last checks before a file is moved into quarantine.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use oopsback_core::FileInfo;
use oopsback_scan::{
    Hash, OpenFile, Reason, Sharing, hash_start, open_unchanged_sharing, still_unchanged,
    windows_attributes,
};

use crate::location::safe_location;
use crate::plan::{Plan, PlannedFile};
use crate::quarantine::Quarantine;
use crate::{Checks, Refusal, with_real_checks};

/// Something that can move a file into quarantine. Tests have a fake one.
///
/// It only accepts a `VerifiedCopy`, and only `execute` can make one. So no
/// code can ask for a move that skipped the checks.
pub(crate) trait Mover {
    /// Returns the ID of the quarantined file, or why it was not moved.
    fn quarantine(&mut self, copy: &VerifiedCopy) -> Result<String, String>;
}

/// Proof that a file was checked a moment ago. Both files stay open while this
/// exists. Windows then refuses to let another program change either of them,
/// or delete or rename the one we keep.
#[derive(Debug)]
pub(crate) struct VerifiedCopy<'a> {
    info: &'a FileInfo,
    hash: Hash,
    copy: &'a OpenFile,
    _keep: &'a OpenFile,
}

impl VerifiedCopy<'_> {
    /// Only for tests of the steps inside one move.
    #[cfg(test)]
    pub fn for_test<'a>(info: &'a FileInfo, hash: Hash, copy: &'a OpenFile) -> VerifiedCopy<'a> {
        VerifiedCopy {
            info,
            hash,
            copy,
            _keep: copy,
        }
    }

    pub fn path(&self) -> &Path {
        &self.info.path
    }

    pub fn info(&self) -> &FileInfo {
        self.info
    }

    pub fn hash(&self) -> Hash {
        self.hash
    }

    /// Is `path` the file we have open? If we cannot tell, the answer is no.
    pub fn is_now_at(&self, path: &Path) -> bool {
        let expected = FileInfo {
            path: path.to_path_buf(),
            ..self.info.clone()
        };
        // Both are asked now: on FAT drives a move changes the identity.
        let there = open_unchanged_sharing(&expected, &windows_attributes, Sharing::NoWriting);
        matches!((there, self.copy.id_now()), (Ok(there), Ok(id)) if there.id == id)
    }
}

/// What happened to one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub path: PathBuf,
    /// The ID in quarantine, or why it was left alone.
    pub result: Result<String, Refusal>,
}

/// Carries out a plan, checking every file again just before moving it.
///
/// An error means the file to keep failed its check, so nothing was moved.
pub fn execute(plan: &Plan, mut quarantine: &Quarantine) -> Result<Vec<Outcome>, Refusal> {
    with_real_checks(|checks| execute_with(plan, &mut quarantine, checks))
}

pub(crate) fn execute_with(
    plan: &Plan,
    mover: &mut dyn Mover,
    checks: &Checks,
) -> Result<Vec<Outcome>, Refusal> {
    // Open for the whole run, so the last copy cannot disappear half-way.
    let keep = open_kept(&plan.keep, checks)?;
    let mut outcomes = Vec::new();
    for file in &plan.to_move {
        for name in file.names() {
            let result = move_one(plan, &keep, file, name, mover, checks);
            outcomes.push(Outcome {
                path: name.to_path_buf(),
                result,
            });
        }
    }
    Ok(outcomes)
}

fn open_kept(keep: &PlannedFile, checks: &Checks) -> Result<OpenFile, Refusal> {
    let open = open_unchanged_sharing(&keep.info, checks.attributes, Sharing::ReadOnly)?;
    if open.id == keep.id {
        Ok(open)
    } else {
        Err(Refusal::Moved)
    }
}

fn move_one(
    plan: &Plan,
    keep: &OpenFile,
    file: &PlannedFile,
    name: &Path,
    mover: &mut dyn Mover,
    checks: &Checks,
) -> Result<String, Refusal> {
    // 1. The place: still not protected, and not redirected by a new link.
    if safe_location(name, checks)? != name {
        return Err(Refusal::Moved);
    }
    // 2. The file: same size, time and identity as in the plan.
    let expected = FileInfo {
        path: name.to_path_buf(),
        ..file.info.clone()
    };
    let mut copy = open_unchanged_sharing(&expected, checks.attributes, Sharing::NoWriting)?;
    if copy.id == keep.id {
        return Err(Refusal::SameFileAsKept);
    }
    if copy.id != file.id {
        return Err(Refusal::Moved);
    }
    // For the record, so that a later change in quarantine is noticed.
    let hash = hash_start(&expected, &mut copy, expected.size)?;
    // 3. The content, byte by byte. An earlier hash proves nothing about now:
    // a program can change a file and put its old time back.
    let same = same_bytes(&copy.file, &keep.file)
        .map_err(|err| Refusal::Unverified(Reason::from_io(&err)))?;
    if !same {
        return Err(Refusal::DifferentContent);
    }
    still_unchanged(&expected, &copy)?;
    still_unchanged(&plan.keep.info, keep)?;

    let verified = VerifiedCopy {
        info: &expected,
        hash,
        copy: &copy,
        _keep: keep,
    };
    mover.quarantine(&verified).map_err(Refusal::MoveFailed)
}

fn same_bytes(mut a: &File, mut b: &File) -> io::Result<bool> {
    a.seek(SeekFrom::Start(0))?;
    b.seek(SeekFrom::Start(0))?;
    // Small buffers, so memory use does not depend on the file size.
    let mut a = BufReader::with_capacity(64 * 1024, a);
    let mut b = BufReader::with_capacity(64 * 1024, b);
    loop {
        let (left, right) = (a.fill_buf()?, b.fill_buf()?);
        let len = left.len().min(right.len());
        if len == 0 {
            // At least one file has ended. They are equal only if both have.
            return Ok(left.len() == right.len());
        }
        if left.get(..len) != right.get(..len) {
            return Ok(false);
        }
        a.consume(len);
        b.consume(len);
    }
}
