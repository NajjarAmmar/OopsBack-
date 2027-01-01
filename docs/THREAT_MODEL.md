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

OopsBack has no code that permanently deletes a user's file, and `clippy.toml` bans
the usual functions for it. `clean --quarantine` only moves files, and the move can be undone. See
[ADR 0002](adr/0002-quarantine.md). Fixed gaps, all with tests:

- **Links, junctions and short names.** Windows gives the real path first, and
  only that is compared with the protected folders. If it cannot, we refuse.
- **Protected list.** It now has `C:\Users` itself, whole profile folders,
  `NTUSER.DAT`, the `Default` profile, `C:\Windows.old` and the folders Windows
  uses for upgrades. Forms we do not understand, network paths included, count
  as protected.
- **The last copy.** The named file is always kept. If it cannot be checked,
  there is no plan. Hard links to it are recognised by identity and refused.
- **Hidden extra data.** Alternate data streams are not compared, so a copy can hold
  some that the kept file lacks. They move with the file and come back with it.
- **Files that programs need.** Refused: programs and installers, anything in a
  folder called `AppData`, `.git` or `node_modules`, and files directly next to an
  `.exe` or `.dll`. Only the top level of Downloads and Desktop is exempt from that
  last rule.
- **Moving without a person.** `--quarantine` needs an interactive terminal, numbers
  from the list, and a typed "yes". Synced files need a second "yes". No option
  skips this.
- **Old results, and changes that hide behind an old modified time.** Just before
  each move, `execute` compares both files byte by byte.

How `execute` checks each file:

1. Open the kept file, and keep it open to the end. Nobody can change, rename or
   delete it meanwhile.
2. Resolve the copy's path again. Refuse if it is protected or has moved.
3. Open the copy so that nobody can change it. Check its size, time and identity.
4. Compare both files byte by byte.
5. Only then hand over a `VerifiedCopy`, which nothing else can create.
6. Save the record, and flush it to the disk.
7. Move the file with one rename, which cannot overwrite or copy.
8. Check that the file which arrived is the one we had open. If not, put it back.

Records in quarantine are untrusted: another program could change one to send a file
to the Startup folder, for example. Before a restore:

- The ID must be 8 hexadecimal digits, so it cannot lead out of the quarantine.
- The record may be at most 256 KiB, and every field is checked.
- The original place must be one `clean` may use: on the same drive, not protected,
  and not a program file. The folder must exist, and its real path must be exactly
  the one in the record.
- The size and hash must match. Nothing is ever overwritten.

Open gaps:

- **G1. The moment between the check and the move.** Mostly closed: if the path was
  redirected in between, step 8 notices and puts the file back. A restore has a
  similar moment, without that last check.
- **G2, G3, G6, G7, G8.** Closed or no longer relevant, because the Recycle Bin is not
  used.
- **G4. Programs that need their own copy.** The rules above catch the common
  cases, not all. The user always chooses each file, and can put it back.
- **G5. Programs installed in unusual folders.** Data in a subfolder without a program
  is not caught. Recommendation: later, let the user add protected folders.
- **G9. Other users of the computer.** On drives without the user's profile, they may
  be able to see, change or delete quarantined files, as with other files there.
- **G10. Quarantine is not a backup.** Other programs, or formatting the drive, can
  still remove it.

### T5. Deletions that spread through cloud sync

Deleting from a synced folder such as OneDrive can delete the file on every
device.

- Exists: `clean` warns about OneDrive folders, folders with the usual names of
  other cloud programs, and files marked "Always keep on this device".
- Remaining risk: a cloud folder with another name is missed, so the absence of a
  warning proves nothing. The preview says so.

Reading can do harm too: opening an online-only file downloads it, which can use
up the disk or a paid connection.

- Exists: the shared `scan` crate checks the attributes when listing a file, again
  before opening it, and again before reading it. `search` never opens files.
- Remaining risk: other cloud programs may not set these Windows attributes.

Moving a synced copy into quarantine takes it out of the synced folder, so it needs a
second confirmation that names this risk.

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

- Exists: every command shows these characters as codes such as `\u{202e}`. Normal
  Arabic names are not affected.

## Out of scope

- A computer already controlled by malware or a hostile administrator
- Getting back data that was overwritten or erased by TRIM: no software can
