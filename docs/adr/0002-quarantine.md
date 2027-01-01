# 0002. Move copies into our own quarantine, not the Recycle Bin

- Status: accepted by the owner
- Date: 2027-01-01

## Context

`clean` needs a way to remove extra copies that can be undone. The first version
used the Windows Recycle Bin through the `trash` crate. It was built, but never
switched on, for these reasons:

- **No proof.** The rule is to never delete for good. Microsoft's documentation does
  not say what `ITransferSource::RecycleItem` does when it cannot recycle a file,
  for example on a USB drive or with the bin disabled.
- **An abandoned crate.** `trash` was archived in December 2026. Older versions could
  delete for good, and its "successor" was days old.
- **A full bin.** Windows makes room by permanently removing the oldest files.
- **Hidden data.** Files with alternate data streams had to be refused, and finding
  them meant running PowerShell.

## Decision

- Copies move into a private folder on the same drive, by a single rename.
  OopsBack never copies a file and then deletes the original.
- OopsBack has no code that permanently deletes a user's file.
- The rename is `renamore::rename_exclusive`, pinned to 0.3.2. On Windows it is one
  call to `MoveFileExW` with no flags.
  [Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)
  says that moving to another drive needs a flag, and so does replacing a file. It does
  not spell out what happens to an existing file without that flag, so a test proves
  that Windows refuses. Rust's own `std::fs::rename` does replace files.
- Each move gets a new folder with a random ID. It holds `file` and `record.json`:
  original path, size, BLAKE3 hash and date.
- The record is written and flushed to the disk **before** the move.
- Records are untrusted. A restore checks the place, the size and the hash, and only
  accepts places that `clean` could have taken the file from.

| Drive | Quarantine folder |
|---|---|
| The one with the user's profile | `%LOCALAPPDATA%\.oopsback-quarantine` |
| Any other | `.oopsback-quarantine` at the top of the drive |

## Why this is safer

- A rename changes only the place of a file. Its content, hidden streams and dates
  stay as they are, which a test proves.
- After a crash, the file is either in its old place, or in quarantine with a
  complete record.
- `clippy.toml` bans the usual standard functions that delete, overwrite or copy files, so
  CI fails if someone adds one outside the tests.

## Consequences

- **Moving a file to quarantine frees no space.** To free it, the user must delete
  the quarantine folder's items by hand. OopsBack does not do this.
- Small leftovers stay: after a restore, the item folder and its record remain,
  because OopsBack deletes nothing. They contain the original path.
- On drives other than the one with the profile, other users of the same computer
  may be able to see the quarantine folder.
- If the top of a drive is not writable, its files cannot be quarantined.
- FAT32 and exFAT have no journal. Pulling out a USB stick during a move can damage
  its folders, as with any other program.
- `renamore` is small and had no release since 2023. We read its Windows code, about
  40 lines. Never change the version without reading it again.

## Other options

- **Recycle Bin**: see above.
- **Copy, check, then delete**: works between drives, but needs code that deletes.
- **`std::fs::rename` after checking that the place is free**: another program could
  create a file in between, and it would be overwritten.
