# Requirements

IDs never change and are never reused, so code and tests can refer to them.

Status:

- **Planned**: no code yet.
- **Partial**: a building block exists and is tested, but no feature uses it yet.
- **In place**: true of the code today.

## Functional requirements

| ID | Requirement | Status |
|---|---|---|
| FR-001 | Search for files by name, type, size and date. | Planned |
| FR-002 | Find files with identical content. | Planned |
| FR-003 | Delete a file and its identical copies. | Planned |
| FR-004 | List deleted files on a USB drive or SD card. | Planned |
| FR-005 | Save recovered files to a folder the user chooses. | Planned |
| FR-006 | Recover from FAT32 first, then exFAT and NTFS. | Planned |
| FR-007 | Preview images before recovering them. | Planned |
| FR-008 | Offer a desktop interface in Arabic (right to left) and English. | Planned |
| FR-009 | Offer the features through the `oopsback` command. | Partial: commands exist but say "not implemented yet" |

## Safety requirements

| ID | Requirement | Status |
|---|---|---|
| SR-001 | Never save recovered files to the drive being scanned. Compare physical disks, not drive letters, and refuse if either disk is unknown. | Partial: `check_output_not_on_source` |
| SR-002 | Deletion uses the Recycle Bin by default. | Planned |
| SR-003 | Deleting the last copy of a file needs explicit confirmation. | Planned |
| SR-004 | System and program folders are excluded from cleanup. Paths we do not understand count as protected. | Partial: `is_protected_path` |
| SR-005 | Before a real deletion, ask Windows for the final path, resolving links, junctions and short names such as `PROGRA~1`, then check it again. | Planned |
| SR-006 | Warn before deleting from cloud-synced folders, because the deletion can spread to other devices. | Planned |
| SR-007 | Only a small, separate, read-only helper gets admin rights. | Planned |
| SR-008 | Never promise recovery. Tell the user that overwritten data is lost and that SSD TRIM may erase deleted data. | Planned in the app; stated in the README |
| SR-009 | The recovery crate has no function that writes to the source drive. | In place |
| SR-010 | Recovered file names are untrusted and never write outside the chosen output folder. | Planned |

SR-004 and SR-005 belong together: a check on the path text alone is not enough.

## Non-functional requirements

| ID | Requirement | Status |
|---|---|---|
| NFR-001 | No network access and no telemetry. All data stays on the device. | In place |
| NFR-002 | No `unsafe` code in our crates. | In place: compiler lint |
| NFR-003 | Bad disk data causes an error, never a panic. Every size and offset is checked. | Partial: `checked_range` and lints |
| NFR-004 | Feature crates depend only on `core`. | In place |
| NFR-005 | Tests never open a real disk or touch real user files. | In place |
| NFR-006 | Every push and pull request is checked on Windows for formatting, lints and tests. | In place once the CI workflow is pushed |
| NFR-007 | Builds are repeatable: the Rust version and all dependencies are pinned. | In place |
