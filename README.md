# OopsBack

A free Windows desktop tool, being built to:

1. Search for files
2. Find duplicate files
3. Safely delete a file and its other copies
4. Recover deleted files from USB drives and SD cards

**Status: early skeleton.** None of these features work yet. Every command
only prints "not implemented yet". See the [roadmap](docs/ROADMAP.md).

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
- [Business model](docs/BUSINESS_MODEL.md) (draft)
- [Decision 0001: Rust and Tauri](docs/adr/0001-rust-and-tauri.md)
- [Security policy](SECURITY.md)
- [Rules for working on the code](CLAUDE.md)

## Licence

Not decided yet, so no licence is granted for now. One must be chosen before
the repository becomes public.
