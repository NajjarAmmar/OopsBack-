# OopsBack

By Ammar Najjar.

A free Windows desktop tool, being built to:

1. Search for files
2. Find duplicate files
3. Safely remove the extra copies of a file
4. Recover deleted files from USB drives and SD cards

**Status: early development.** From the command line you can search for files,
find duplicates, and move extra copies into quarantine, where you can get them back.
File recovery does not exist yet.
See the [roadmap](docs/ROADMAP.md).

## Search for files

```powershell
cargo run --release -p oopsback-cli -- search "C:\Users\me\Pictures" --type jpg,png --after 2026-01-31
```

This only reads names, sizes and dates. It never opens a file.

| Option | Meaning |
|---|---|
| `--name <TEXT>` | Part of the file name, ignoring case. |
| `--type <EXT>` | File extension, such as `jpg` or `jpg,png`. `--ext` is the same. |
| `--min-size <BYTES>`, `--max-size <BYTES>` | Size limits. Both are included. |
| `--after <DATE>` | Modified on this day or later, such as `2026-01-31`. |
| `--before <DATE>` | Modified before this day. The day itself is not included. |
| `--json` | Print JSON for other programs. Times are in UTC. |

A file must match every filter you give. Online-only files are found too, and
marked. Each search reads the folders again, so large ones take time.

## Find duplicate files

```powershell
cargo run --release -p oopsback-cli -- dupes "C:\Users\me\Pictures" "D:\Backup"
```

This only reads. It has no option to delete, move or change anything.

| Option | Meaning |
|---|---|
| `--min-size <BYTES>` | Ignore smaller files. The default, 1, skips only empty files. |
| `--json` | Print JSON for other programs. Paths are exact, so they start with `\\?\`. |

| Exit code | Meaning |
|---|---|
| 0 | The scan finished, whether or not it found duplicates. |
| 1 | Nothing was scanned, or the results could not be printed. |
| 2 | The command was typed wrongly. |
| 3 | The scan finished, but left out files or folders that were unreadable, had vanished or had changed. |

`search` and `clean` use the same exit codes. For `clean`, 3 can also mean that
a copy was refused.

Good to know:

- Online-only files (OneDrive and similar) are skipped, never downloaded.
- Links and junctions are not followed. Hard links do not count as copies.
- "Could be freed" is based on file sizes. Compressed files may free less.
- Programs may need their own copy of a file. A duplicate is not always safe to
  delete, above all in system and program folders.
- In JSON, a name that is not valid Unicode appears as `{"utf16": [numbers]}`.

## Preview a cleanup

```powershell
cargo run --release -p oopsback-cli -- clean "C:\Users\me\Pictures\cat.jpg" --in "D:\Backup"
```

This finds identical copies of `cat.jpg` and shows which ones could be moved away.
**It is only a preview, and nothing is moved.**

- The file you name is always kept.
- Files in system, program and settings folders are refused, and so are network
  locations and any path whose real location is unknown.
- Also refused: programs and installers, files in `AppData`, `.git` or
  `node_modules`, and files next to an `.exe` or `.dll`. Files at the top level of Downloads and Desktop may lie next to a program.
- Copies in cloud-synced folders get a warning, because moving them away can
  remove them from your other devices. Not every cloud program can be recognised.

## Move copies into quarantine

```powershell
cargo run --release -p oopsback-cli -- clean "C:\Users\me\Pictures\cat.jpg" --in "D:\Backup" --quarantine
cargo run --release -p oopsback-cli -- quarantine list
cargo run --release -p oopsback-cli -- quarantine restore 3f9a1c07
```

With `--quarantine` you choose copies by number and type "yes". They move to a private
folder on the same drive, called `.oopsback-quarantine`. OopsBack never deletes them.

- **This does not free any space.** The files still exist, in another folder.
- Restoring puts a file back where it was. If something else is there now, OopsBack
  refuses and never overwrites it.
- `search`, `dupes` and `clean` skip the quarantine.
- On the drive with your user profile, the folder is in `%LOCALAPPDATA%`. On other
  drives it is at the top, where other users of the computer may see it.

## Privacy

Everything stays on your computer: no network access, no telemetry, no ads.

## About file recovery

Recovery can never be guaranteed. Data that has been overwritten is gone, and
on SSDs a feature called TRIM may erase deleted data. If you lose a file, stop
using that drive straight away: anything new saved to it can overwrite the file.

## Build and run

You need:

- [rustup](https://rustup.rs). It installs the exact Rust version this project
  uses, from `rust-toolchain.toml`.
- Visual Studio or its Build Tools, with the "Desktop development with C++"
  workload and a Windows SDK. Rust uses the linker from there.

```powershell
cargo build --workspace
cargo run -p oopsback-cli -- --help
cargo test --workspace
```

## Documents

- [Requirements](docs/REQUIREMENTS.md)
- [Threat model](docs/THREAT_MODEL.md)
- [Roadmap](docs/ROADMAP.md)
- [Manual tests](docs/MANUAL_TESTS.md)
- [Business model](docs/BUSINESS_MODEL.md) (draft)
- [Decision 0001: Rust and Tauri](docs/adr/0001-rust-and-tauri.md)
- [Decision 0002: Quarantine](docs/adr/0002-quarantine.md)
- [Security policy](SECURITY.md)
- [Rules for working on the code](CLAUDE.md)

## Licence

Not decided yet, so no licence is granted for now. One must be chosen before
the repository becomes public.
