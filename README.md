# OopsBack

A free Windows desktop tool, being built to:

1. Search for files
2. Find duplicate files
3. Safely delete a file and its other copies
4. Recover deleted files from USB drives and SD cards

**Status: early development.** Finding duplicate files works, from the command
line. The other commands only print "not implemented yet". See the
[roadmap](docs/ROADMAP.md).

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

Good to know:

- Online-only files (OneDrive and similar) are skipped, never downloaded.
- Links and junctions are not followed. Hard links do not count as copies.
- "Could be freed" is based on file sizes. Compressed files may free less.
- Programs may need their own copy of a file. A duplicate is not always safe to
  delete, above all in system and program folders.
- In JSON, a name that is not valid Unicode appears as `{"utf16": [numbers]}`.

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
- [Security policy](SECURITY.md)
- [Rules for working on the code](CLAUDE.md)

## Licence

Not decided yet, so no licence is granted for now. One must be chosen before
the repository becomes public.
