//! The last checks before a deletion, and one right after it.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use oopsback_core::FileInfo;
use oopsback_scan::{OpenFile, Reason, Sharing, open_unchanged_sharing, still_unchanged};

use crate::location::safe_location;
use crate::plan::{Plan, PlannedFile};
use crate::{Checks, Refusal, Streams, with_real_checks};

/// Something that can delete a file.
///
/// It only accepts a `VerifiedCopy`, and only `execute` can make one. So no
/// code can ask for a deletion that skipped the checks.
pub trait Deleter {
    /// Must move the file to the Recycle Bin, or fail. It must never fall back
    /// to deleting for good.
    fn recycle(&mut self, copy: &VerifiedCopy) -> io::Result<()>;
}

/// Proof that a file was checked a moment ago. Both files stay open while this
/// exists. Windows then refuses to let another program change either of them,
/// or delete or rename the one we keep.
#[derive(Debug)]
pub struct VerifiedCopy<'a> {
    path: &'a Path,
    _copy: &'a OpenFile,
    _keep: &'a OpenFile,
}

impl VerifiedCopy<'_> {
    pub fn path(&self) -> &Path {
        self.path
    }
}

/// What happened to one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub path: PathBuf,
    pub result: Result<(), Refusal>,
}

/// Carries out a plan, checking every file again just before deleting it.
///
/// An error means the file to keep failed its check, so nothing was deleted.
pub fn execute(plan: &Plan, deleter: &mut dyn Deleter) -> Result<Vec<Outcome>, Refusal> {
    with_real_checks(|checks| execute_with(plan, deleter, checks))
}

pub(crate) fn execute_with(
    plan: &Plan,
    deleter: &mut dyn Deleter,
    checks: &Checks,
) -> Result<Vec<Outcome>, Refusal> {
    // Open for the whole run, so the last copy cannot disappear half-way.
    let keep = open_kept(&plan.keep, checks)?;
    let mut outcomes = Vec::new();
    let mut stopped = false;
    for file in &plan.delete {
        for name in file.names() {
            let result = if stopped {
                Err(Refusal::Stopped)
            } else {
                delete_one(plan, &keep, file, name, deleter, checks)
            };
            // This must never happen. If it does, we do not try our luck again.
            stopped |= result == Err(Refusal::DeletedForGood);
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

fn delete_one(
    plan: &Plan,
    keep: &OpenFile,
    file: &PlannedFile,
    name: &Path,
    deleter: &mut dyn Deleter,
    checks: &Checks,
) -> Result<(), Refusal> {
    // 1. The place: still not protected, and not redirected by a new link.
    if safe_location(name, checks)? != name {
        return Err(Refusal::Moved);
    }
    // 2. The file: same size, time and identity as in the plan.
    let expected = FileInfo {
        path: name.to_path_buf(),
        ..file.info.clone()
    };
    let copy = open_unchanged_sharing(&expected, checks.attributes, Sharing::NoWriting)?;
    if copy.id == keep.id {
        return Err(Refusal::SameFileAsKept);
    }
    if copy.id != file.id {
        return Err(Refusal::Moved);
    }
    // 3. The content, byte by byte. An earlier hash proves nothing about now:
    // a program can change a file and put its old time back.
    let same = same_bytes(&copy.file, &keep.file)
        .map_err(|err| Refusal::Unverified(Reason::from_io(&err)))?;
    if !same {
        return Err(Refusal::DifferentContent);
    }
    // 4. Hidden extra data, which step 3 does not see.
    match (checks.streams)(&[name.to_path_buf()]).as_slice() {
        [Streams::Clean] => {}
        [Streams::Extra] => return Err(Refusal::ExtraData),
        _ => return Err(Refusal::ExtraDataUnknown),
    }
    still_unchanged(&expected, &copy)?;
    still_unchanged(&plan.keep.info, keep)?;

    let names_before = copy
        .names_now()
        .map_err(|err| Refusal::Unverified(Reason::from_io(&err)))?;

    let verified = VerifiedCopy {
        path: name,
        _copy: &copy,
        _keep: keep,
    };
    let answer = deleter.recycle(&verified);

    // We do not take Windows' word for it. A recycled file was only moved, so
    // it still has as many names as before. If not, a name is gone for good.
    // If we cannot tell, assume the worst.
    if !copy.names_now().is_ok_and(|names| names >= names_before) {
        return Err(Refusal::DeletedForGood);
    }
    answer.map_err(|err| Refusal::DeleteFailed(err.to_string()))?;
    match std::fs::symlink_metadata(name) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(Refusal::DeleteFailed(
            "Windows reported success, but the file is still there".to_string(),
        )),
    }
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
