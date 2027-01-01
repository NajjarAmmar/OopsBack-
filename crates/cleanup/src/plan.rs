//! Decides what would be deleted. Only reads.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use oopsback_core::FileInfo;
use oopsback_scan::{FileId, PINNED, Reason, open_unchanged};

use crate::location::{real_location, safe_location};
use crate::{Checks, Refusal, Streams, with_real_checks};

/// One real file, as the caller found it. All its hard links belong together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCopy {
    pub info: FileInfo,
    pub other_names: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// Deleting it here may delete it on every device.
    CloudSynced,
    /// It has hard links we did not find, so deleting it frees no space.
    NamesElsewhere,
}

/// A file the plan has checked.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlannedFile {
    /// The path is the real one, with links and short names resolved.
    pub info: FileInfo,
    pub other_names: Vec<PathBuf>,
    pub warnings: Vec<Warning>,
    /// Lets `execute` notice if another file has taken its place.
    pub(crate) id: FileId,
}

impl PlannedFile {
    /// Every path that leads to this file, as far as we know.
    pub fn names(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(&self.info.path)
            .chain(&self.other_names)
            .map(PathBuf::as_path)
    }
}

/// What a cleanup would do. Only `preview` can create one (`non_exhaustive`
/// stops other crates), so there is always a checked file to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Plan {
    pub keep: PlannedFile,
    pub delete: Vec<PlannedFile>,
    /// Copies we would not touch, and why.
    pub refused: Vec<(PathBuf, Refusal)>,
}

impl Plan {
    /// Bytes that deleting everything in `delete` would free.
    pub fn reclaimable(&self) -> u64 {
        self.delete
            .iter()
            .filter(|file| !file.warnings.contains(&Warning::NamesElsewhere))
            .fold(0, |sum, file| sum.saturating_add(file.info.size))
    }

    /// The same plan with only the chosen copies. The first one is number 1.
    /// `None` if a number is not on the list, or nothing is chosen.
    pub fn select(&self, numbers: &[usize]) -> Option<Plan> {
        let mut numbers = numbers.to_vec();
        numbers.sort_unstable();
        numbers.dedup();
        let delete: Option<Vec<PlannedFile>> = numbers
            .iter()
            .map(|number| self.delete.get(number.checked_sub(1)?).cloned())
            .collect();
        let delete = delete.filter(|files| !files.is_empty())?;
        Some(Plan {
            keep: self.keep.clone(),
            delete,
            refused: self.refused.clone(),
        })
    }
}

/// Plans to keep `keep` and delete `copies`. Nothing is deleted.
///
/// An error means the file to keep could not be checked. Without a copy that
/// is certain to stay, nothing may be deleted, so there is no plan at all.
pub fn preview(keep: &FileCopy, copies: &[FileCopy]) -> Result<Plan, Refusal> {
    with_real_checks(|checks| preview_with(keep, copies, checks))
}

pub(crate) fn preview_with(
    keep: &FileCopy,
    copies: &[FileCopy],
    checks: &Checks,
) -> Result<Plan, Refusal> {
    // The kept file may be anywhere, because we never touch it.
    let keep = planned_file(keep, checks, &real_location)?;
    let mut plan = Plan {
        keep,
        delete: Vec::new(),
        refused: Vec::new(),
    };
    // We do not rely on the caller having sorted out the hard links.
    let mut seen = HashSet::from([plan.keep.id]);
    for copy in copies {
        let path = copy.info.path.clone();
        match planned_file(copy, checks, &|name| safe_location(name, checks)) {
            Ok(file) if file.id == plan.keep.id => {
                plan.refused.push((path, Refusal::SameFileAsKept));
            }
            Ok(file) if file.info.size != plan.keep.info.size => {
                plan.refused.push((path, Refusal::DifferentContent));
            }
            // The same file listed twice is still only one file to delete.
            Ok(file) if seen.insert(file.id) => plan.delete.push(file),
            Ok(_) => {}
            Err(why) => plan.refused.push((path, why)),
        }
    }
    refuse_extra_data(&mut plan, checks);
    Ok(plan)
}

/// All files in one go, because each question to Windows takes a while.
fn refuse_extra_data(plan: &mut Plan, checks: &Checks) {
    let files = std::mem::take(&mut plan.delete);
    let paths: Vec<PathBuf> = files.iter().map(|file| file.info.path.clone()).collect();
    let answers = (checks.streams)(&paths);
    for (index, file) in files.into_iter().enumerate() {
        match answers.get(index) {
            Some(Streams::Clean) => plan.delete.push(file),
            Some(Streams::Extra) => plan.refused.push((file.info.path, Refusal::ExtraData)),
            _ => plan
                .refused
                .push((file.info.path, Refusal::ExtraDataUnknown)),
        }
    }
}

/// Answers where a path really is, or why it is refused.
type Locate<'a> = &'a dyn Fn(&Path) -> Result<PathBuf, Refusal>;

fn planned_file(copy: &FileCopy, checks: &Checks, locate: Locate) -> Result<PlannedFile, Refusal> {
    let (path, id, known_to_windows) = check_name(&copy.info, &copy.info.path, checks, locate)?;
    let mut other_names = Vec::new();
    for name in &copy.other_names {
        // One refused name protects the whole file: deleting only some of its
        // names would free nothing, and may break whatever uses the other.
        let (real, other_id, _) = check_name(&copy.info, name, checks, locate)
            .map_err(|_| Refusal::OtherNameRefused(name.clone()))?;
        if other_id != id {
            return Err(Refusal::Unverified(Reason::Changed));
        }
        other_names.push(real);
    }

    let info = FileInfo {
        path,
        ..copy.info.clone()
    };
    let mut file = PlannedFile {
        info,
        other_names,
        warnings: Vec::new(),
        id,
    };
    if file.names().any(|name| is_synced(name, checks)) {
        file.warnings.push(Warning::CloudSynced);
    }
    if known_to_windows > file.names().count() as u64 {
        file.warnings.push(Warning::NamesElsewhere);
    }
    Ok(file)
}

/// Checks one name, and returns its real path, the file's identity and how
/// many names the file has in total.
fn check_name(
    info: &FileInfo,
    name: &Path,
    checks: &Checks,
    locate: Locate,
) -> Result<(PathBuf, FileId, u64), Refusal> {
    let path = locate(name)?;
    let expected = FileInfo {
        path: path.clone(),
        ..info.clone()
    };
    let open = open_unchanged(&expected, checks.attributes)?;
    Ok((path, open.id, open.names))
}

fn is_synced(path: &Path, checks: &Checks) -> bool {
    if (checks.is_cloud)(path) {
        return true;
    }
    // Only cloud programs mark files as "always keep on this device".
    std::fs::symlink_metadata(path)
        .is_ok_and(|metadata| (checks.attributes)(path, &metadata) & PINNED != 0)
}
