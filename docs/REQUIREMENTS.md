# Requirements

IDs never change and are never reused, so code and tests can refer to them.

Status:

- **Planned**: no code yet.
- **Partial**: a building block exists and is tested, but no feature uses it yet.
- **In place**: true of the code today.

## Functional requirements

| ID | Requirement | Status |
|---|---|---|
| FR-001 | Search for files by name, type, size and date. | In place: `oopsback search`, without an index |
| FR-002 | Find files with identical content. | In place: `oopsback dupes` |
| FR-003 | Remove the extra copies of a file, in a way that can be undone. | In place: `oopsback clean --quarantine`. Nothing is deleted |
| FR-004 | List deleted files on a USB drive or SD card. | Planned |
| FR-005 | Save recovered files to a folder the user chooses. | Planned |
| FR-006 | Recover from FAT32 first, then exFAT and NTFS. | Planned |
| FR-007 | Preview images before recovering them. | Planned |
| FR-008 | Offer a desktop interface in Arabic (right to left) and English. | Planned |
| FR-009 | Offer the features through the `oopsback` command. | Partial: all but `recover` work, which says "not implemented yet" |

## Safety requirements

| ID | Requirement | Status |
|---|---|---|
| SR-001 | Never save recovered files to the drive being scanned. Compare physical disks, not drive letters, and refuse if either disk is unknown. | Partial: `check_output_not_on_source` |
| SR-002 | Deletion uses the Recycle Bin by default. | Replaced by SR-023: see [ADR 0002](adr/0002-quarantine.md) |
| SR-003 | Deleting the last copy of a file needs explicit confirmation. | Stricter today: `clean` always keeps the named file, see SR-015 |
| SR-004 | System and program folders are excluded from cleanup. Paths we do not understand count as protected. | In place: `is_protected_path` |
| SR-005 | Before a real deletion, ask Windows for the final path, resolving links, junctions and short names such as `PROGRA~1`, then check it again. | In place: checked for the preview and again before each move |
| SR-006 | Warn before deleting from cloud-synced folders, because the deletion can spread to other devices. | In place, with a second confirmation. Some cloud programs cannot be recognised |
| SR-007 | Only a small, separate, read-only helper gets admin rights. | Planned |
| SR-008 | Never promise recovery. Tell the user that overwritten data is lost and that SSD TRIM may erase deleted data. | Planned in the app; stated in the README |
| SR-009 | The recovery crate has no function that writes to the source drive. | In place |
| SR-010 | Recovered file names are untrusted and never write outside the chosen output folder. | Planned |
| SR-011 | Searching and finding duplicates only read. They have no option to delete, move or write. | In place |
| SR-012 | A scan never downloads online-only files. Check the Windows attributes before opening a file. | In place: tested with fake attributes; real OneDrive needs the [manual test](MANUAL_TESTS.md) |
| SR-013 | A scan does not follow symbolic links or junctions, and does not count hard links as copies. | In place |
| SR-014 | A file that changes during a scan is left out of the results and reported. | In place: compares size, modified time and identity |
| SR-015 | A cleanup always keeps at least one copy. Hard links to one file count as one copy. | In place |
| SR-016 | Just before each deletion, check the place, identity and content of both files again, and hold both open. | In place: `execute` |
| SR-017 | No code can delete, move or recycle a real file until the owner approves it. | In place: the owner approved moving into quarantine. No code deletes or recycles |
| SR-018 | Never delete a file for good, not even as a fallback. If that happens anyway, notice it and stop. | In place: no code deletes user files, and `clippy.toml` bans it |
| SR-019 | Moving copies away needs an interactive terminal, chosen numbers and a typed "yes". No option skips this. | In place |
| SR-020 | Refuse files with alternate data streams, except `Zone.Identifier`. | Replaced by SR-025 |
| SR-021 | Refuse program files, files in `AppData`, `.git` and `node_modules`, and files next to a program, except at the top of Downloads and Desktop. | In place |
| SR-022 | Report every file as quarantined, skipped or failed, with the reason. | In place |
| SR-023 | Move copies only by renaming, within one drive. Never copy and then delete. Never overwrite, in quarantine or on restore. | In place |
| SR-024 | Save a record before each move, so that a crash at any moment leaves the file findable and restorable. Treat records as untrusted. | In place |
| SR-025 | Alternate data streams survive the move and the restore. | In place |
| SR-026 | `search`, `dupes` and `clean` skip quarantine folders. | In place |

SR-004 and SR-005 belong together: a check on the path text alone is not enough.

## Non-functional requirements

| ID | Requirement | Status |
|---|---|---|
| NFR-001 | No network access and no telemetry. All data stays on the device. | In place |
| NFR-002 | No `unsafe` code in our crates. | In place: compiler lint |
| NFR-003 | Bad disk data causes an error, never a panic. Every size and offset is checked. | Partial: `checked_range` and lints |
| NFR-004 | Feature crates depend only on `core` and `scan`. | In place |
| NFR-005 | Tests never open a real disk or touch real user files. | In place |
| NFR-006 | Every push and pull request is checked on Windows for formatting, lints and tests. | In place |
| NFR-007 | Builds are repeatable: the Rust version and all dependencies are pinned. | In place |
| NFR-008 | One locked, unreadable or vanished file does not stop a scan. It is reported at the end. | In place |
