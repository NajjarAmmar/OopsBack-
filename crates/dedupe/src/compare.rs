//! Finds identical content among the listed files.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::io::{self, Read};

use blake3::{Hash, Hasher};
use oopsback_core::FileInfo;

use crate::file_check::{self, AttributeReader, FileId, OpenFile, Stopped};
use crate::{DuplicateFile, DuplicateGroup, Reason, Report};

/// How much of each file to read before deciding whether to read all of it.
pub const PREFIX_LEN: u64 = 16 * 1024;

/// One real file, plus the hard links to it that we met.
#[derive(Debug)]
pub struct Candidate {
    pub file: DuplicateFile,
    id: FileId,
}

/// Groups files with identical content. The result may still contain files
/// that changed after they were read: see `confirm_unchanged`.
pub fn group_identical(
    files: Vec<FileInfo>,
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<Vec<Candidate>> {
    let mut by_size: BTreeMap<u64, Vec<FileInfo>> = BTreeMap::new();
    for file in files {
        by_size.entry(file.size).or_default().push(file);
    }

    let mut groups = Vec::new();
    for (size, mut same_size) in by_size {
        // No other file has this size, so it cannot have a copy. Never read it.
        if same_size.len() < 2 {
            continue;
        }
        // A fixed order, so the same files always give the same report.
        same_size.sort_by(|a, b| a.path.cmp(&b.path));

        for same_start in group_by_prefix(same_size, attributes, report) {
            if size <= PREFIX_LEN {
                // The "prefix" was already the whole file.
                groups.push(same_start);
            } else {
                groups.extend(group_by_full_hash(same_start, attributes, report));
            }
        }
    }
    groups
}

fn group_by_prefix(
    files: Vec<FileInfo>,
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<Vec<Candidate>> {
    let mut by_id: HashMap<FileId, (Hash, Candidate)> = HashMap::new();
    for info in files {
        let mut open = match file_check::open_unchanged(&info, attributes) {
            Ok(open) => open,
            Err(why) => {
                report.stopped(&info.path, why);
                continue;
            }
        };
        // Already met under another name, so this is a hard link, not a copy.
        if let Some((_, first)) = by_id.get_mut(&open.id) {
            first.file.other_names.push(info.path);
            report.hard_links += 1;
            continue;
        }
        match hash_start(&info, &mut open, PREFIX_LEN) {
            Ok(hash) => {
                let candidate = Candidate {
                    id: open.id,
                    file: DuplicateFile {
                        info,
                        other_names: Vec::new(),
                        // Filled in by `confirm_unchanged`, when all names are known.
                        has_names_elsewhere: false,
                    },
                };
                by_id.insert(candidate.id, (hash, candidate));
            }
            Err(why) => report.stopped(&info.path, why),
        }
    }
    groups_of_two_or_more(by_id.into_values())
}

fn group_by_full_hash(
    candidates: Vec<Candidate>,
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<Vec<Candidate>> {
    let mut hashed = Vec::new();
    for candidate in candidates {
        let info = &candidate.file.info;
        let result = open_same(info, candidate.id, attributes)
            .and_then(|mut open| hash_start(info, &mut open, info.size));
        match result {
            Ok(hash) => hashed.push((hash, candidate)),
            Err(why) => report.stopped(&info.path, why),
        }
    }
    groups_of_two_or_more(hashed)
}

/// Collects candidates with the same hash, and drops those that are alone.
fn groups_of_two_or_more(
    hashed: impl IntoIterator<Item = (Hash, Candidate)>,
) -> Vec<Vec<Candidate>> {
    let mut by_hash: HashMap<Hash, Vec<Candidate>> = HashMap::new();
    for (hash, candidate) in hashed {
        by_hash.entry(hash).or_default().push(candidate);
    }
    by_hash.into_values().filter(|g| g.len() >= 2).collect()
}

/// Hashes the first `len` bytes, or the whole file if it is shorter.
fn hash_start(expected: &FileInfo, open: &mut OpenFile, len: u64) -> Result<Hash, Stopped> {
    let wanted = len.min(expected.size);
    let hash = hash_exactly(&mut open.file, wanted)?;
    file_check::still_unchanged(expected, open)?;
    // Too few bytes means the file was cut short while we were reading it.
    hash.ok_or(Stopped::Problem(Reason::Changed))
}

/// Hashes exactly `len` bytes, or returns `None` if there are fewer.
fn hash_exactly(source: impl Read, len: u64) -> io::Result<Option<Hash>> {
    let mut hasher = Hasher::new();
    // `update_reader` reads in small chunks, so memory use stays the same for
    // any file size. `take` stops us chasing a file that keeps growing.
    hasher.update_reader(source.take(len))?;
    Ok((hasher.count() == len).then(|| hasher.finalize()))
}

/// Like `open_unchanged`, and also checks that the path still leads to the
/// same file, not to a new one with an equal size and time.
fn open_same(
    info: &FileInfo,
    id: FileId,
    attributes: AttributeReader,
) -> Result<OpenFile, Stopped> {
    let open = file_check::open_unchanged(info, attributes)?;
    if open.id == id {
        Ok(open)
    } else {
        Err(Stopped::Problem(Reason::Changed))
    }
}

/// Checks every result once more. A long scan may have hashed a file an hour
/// ago, and reporting a copy that no longer exists would be dangerous.
pub fn confirm_unchanged(
    groups: Vec<Vec<Candidate>>,
    attributes: AttributeReader,
    report: &mut Report,
) -> Vec<DuplicateGroup> {
    let mut confirmed = Vec::new();
    for group in groups {
        let mut files = Vec::new();
        for Candidate { mut file, id } in group {
            file.other_names.retain(|name| {
                let same_file = FileInfo {
                    path: name.clone(),
                    ..file.info.clone()
                };
                match open_same(&same_file, id, attributes) {
                    Ok(_) => true,
                    Err(why) => {
                        report.stopped(name, why);
                        false
                    }
                }
            });
            match open_same(&file.info, id, attributes) {
                Ok(open) => {
                    let known_names = 1 + file.other_names.len() as u64;
                    file.has_names_elsewhere = open.names > known_names;
                    files.push(file);
                }
                Err(why) => report.stopped(&file.info.path, why),
            }
        }
        if let [first, _, ..] = files.as_slice() {
            let size = first.info.size;
            files.sort_by(|a, b| a.info.path.cmp(&b.info.path));
            confirmed.push(DuplicateGroup { size, files });
        }
    }
    confirmed
}

/// Most space to free first. Equal groups are ordered by path.
pub fn sort_groups(groups: &mut [DuplicateGroup]) {
    groups.sort_by_cached_key(|group| {
        let first_path = group.files.first().map(|f| f.info.path.clone());
        (Reverse(group.reclaimable()), first_path)
    });
}
