# Threat model

What could go wrong, and how OopsBack should prevent it. Most features do not
exist yet, so many defences are still plans. Each one says which.

## What we protect

- The user's files, above all from being deleted by mistake
- The data on the drive being scanned, which a single write can destroy
- The user's privacy: file names and contents
- The computer itself: Windows and installed programs

## What we do not trust

- **Every byte read from a disk or disk image.** It may be damaged, or made on
  purpose to attack the program.
- **File names found on a disk**, including names of deleted files.
- **Paths**, even typed ones. A harmless-looking path can lead somewhere else.

## Threats

### T1. Hostile or damaged disk data

A disk can claim any size or offset, including numbers that overflow when added,
or tables that point to themselves in a loop.

- Exists: `checked_range`, a read-only source that refuses reads past the end,
  lints against code that can panic, and no `unsafe` code.
- Planned: each file-system reader must limit loops and memory use. It must not
  reserve memory based only on a size the disk claims.

### T2. Recovered file names that escape the output folder

**Recovered file names are untrusted and must never write outside the chosen
output folder.** A name could be `..\..\Windows\evil.dll`, `C:\evil.exe`, a
device name such as `CON`, or `file.txt:hidden`.

- Exists: `DeletedEntry::name` is documented as untrusted. Nothing is saved yet.
- Planned, required before recovery can save any file:
  - Use the name only as a label, and build a new safe file name from it.
  - Remove separators, drive letters, `:`, control characters, and trailing dots
    and spaces. Replace `.`, `..` and reserved device names.
  - Check that the final path is still inside the output folder, and do not
    follow links placed there.
  - Never overwrite an existing file, and never open a recovered file
    automatically.

### T3. Writing to the drive being scanned

Saving there can overwrite the files we are trying to recover. Drive letters do
not prove safety, because one disk can hold several partitions.

- Exists: no write function for the source, and `check_output_not_on_source`,
  which compares physical disks and refuses if either is unknown.
- Planned: getting the disk identity from Windows, and making recovery call the
  check.

### T4. Deleting the wrong file

- Exists: `is_protected_path`, which refuses system and program folders and any
  path form it does not understand.
- **A text check is not enough.** A link or junction such as `D:\Stuff` can point
  into `C:\Windows`, a short name such as `PROGRA~1` can mean `Program Files`,
  and a path can change between the check and the deletion.
- Planned: resolve the final path through Windows and check it again, compare
  contents again just before deleting, use the Recycle Bin by default, and ask
  before deleting the last copy.
- Two paths can be hard links to the same file. They are not separate copies, and
  must not be counted as a spare. Exists: `dupes` compares file identities, and
  leaves a file out if the drive gives no identity.
- A list of duplicates is out of date as soon as it is printed. `dupes` checks
  every result once more at the end, but cleanup must still compare the contents
  itself. A program can also change a file and put its old time back, which
  `dupes` cannot see.
- `dupes` compares only the main content. Hidden extra data that NTFS can attach
  to a file (alternate data streams) is ignored, so cleanup must decide on it.
- Known gaps in the text check: `C:\Users` itself and `C:\Windows.old` are not on
  the protected list. Decide on these before real deletion is added.

### T5. Deletions that spread through cloud sync

Deleting from a synced folder such as OneDrive can delete the file on every
device.

- Planned: detect these folders and warn first.

Reading can do harm too: opening an online-only file downloads it, which can use
up the disk or a paid connection.

- Exists: `dupes` checks the attributes when listing a file, again before opening
  it, and again before reading it. It skips online-only files and folders.
- Remaining risk: other cloud programs may not set these Windows attributes.

### T6. Misuse of admin rights

Reading a raw drive on Windows needs admin rights, and a bug in an admin program
does more damage.

- Planned: the main app runs without admin rights. A small, separate helper can
  only read, and checks every request it gets.

### T7. Leaking private data

- Exists: no network code and no telemetry. Common disk image types are ignored
  by Git.
- Planned: keep the search index on the device, and let the user delete it.

### T8. Attacks through dependencies or CI

- Exists: few direct dependencies, each with a reason in
  [CLAUDE.md](../CLAUDE.md), exact versions in `Cargo.lock`, CI with read-only
  permission, and `actions/checkout` pinned to a full commit SHA.

### T9. File names that attack the terminal

A file name can contain control characters that the terminal obeys, or direction
marks that make `gpj.exe` look like `exe.jpg`.

- Exists: `dupes` shows these characters as codes such as `\u{202e}`. Normal
  Arabic names are not affected.

## Out of scope

- A computer already controlled by malware or a hostile administrator
- Getting back data that was overwritten or erased by TRIM: no software can
