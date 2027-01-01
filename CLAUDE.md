# OopsBack: rules for working on this code

OopsBack is a Windows tool to search for files, find duplicates, remove copies
safely, and recover deleted files from USB drives and SD cards. Search
and the duplicate finder work. Cleanup moves copies into
quarantine and never deletes. See
`docs/ROADMAP.md` for what comes next.

Owner and author: Ammar Najjar.

## Git: only the owner commits and pushes

- All work happens on `main`. Do not ask the owner to create branches or pull
  requests.
- Before starting, check that the branch is `main`. If it is not, stop.
- NEVER run `git push`, in any form. Only the owner pushes, using GitHub Desktop.
- NEVER commit, merge, rebase, reset, tag, or create, switch or delete branches.
- NEVER run `gh`, and never open or merge a pull request.
- Read-only commands are allowed, such as `git status`, `git diff`, `git log` and
  `git branch --show-current`.
- If a task seems to need one of these forbidden actions, do not do it. Tell the
  owner what to do in GitHub Desktop.
- Leave `main` working, with all checks passing: the owner commits straight to it.
- Suggested commits have no `Co-Authored-By` lines.

`.claude/settings.json` also blocks the usual forms of these commands. It cannot
catch every form, so these rules apply even when a command is not blocked.

## How to work

- Work until everything is finished. If a detail is unclear, take the safest
  simple option, write it down and continue.
- If one part is blocked, finish the rest first.
- Stop early only if the branch is wrong, the owner's personal files could be
  changed or deleted, or nothing more can be done without the owner.
- Work on one roadmap step at a time, and only when the owner says to start it.
- End every task with a report:
  1. Done
  2. Check results (real output)
  3. Decisions made without the owner
  4. Not tested or blocked
  5. What is left in the roadmap
  6. What the owner must do
  7. Suggested commits, with files and messages

## Rules

- The owner is new to Rust. Keep code simple, and comment on why, not what.
- The app has no network access and no telemetry. All data stays on the device.
- Never open a real disk or delete a real user file. Tests use memory or temp
  folders only.
- `unsafe` code is forbidden in every crate.
- Add a dependency only when it is needed now, and list it below with the reason.
- Never weaken, skip or delete a test to make it pass. A test that cannot run on
  this computer prints SKIPPED, and fails when `CI` is set.
- No code may permanently delete, overwrite or copy a user's file. `clippy.toml` bans
  the functions that do. Only tests may allow them, for files they made themselves.
- Files only move by `renamore::rename_exclusive`, in `crates/cleanup/src/quarantine.rs`:
  see `docs/adr/0002-quarantine.md`. Never change the `renamore` version without
  reading its new source.
- People will have files in quarantine. Never change the format of `record.json` or
  the folder layout in a way that old items cannot be restored.

## Commands

CI runs the last three, so run them before saying a change is done.

```powershell
cargo build --workspace
cargo run -p oopsback-cli -- --help
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

`cargo fmt --all` (without `--check`) fixes the formatting.

## Architecture

| Crate | Job |
|---|---|
| `core` | Shared types and errors. Never touches the disk. |
| `scan` | Lists, opens and hashes user files safely. Read-only. Used by the next three. |
| `search` | Find files by name, type, size and date. Read-only. |
| `dedupe` | Find identical files. Read-only. |
| `cleanup` | Moves copies into quarantine and back. The only crate that may move user files. |
| `recovery` | Read-only recovery, behind the `FileSystemReader` trait. |
| `cli` | The `oopsback` command. |

- Feature crates depend on `core` and `scan`, never on each other. Only `cli`
  connects them.
- User files are listed and opened through `scan`, so its safety rules always
  apply.
- `recovery` must not expose any function that writes to the source drive.
- `FileSystemReader` is a stable interface. FAT32, exFAT and NTFS go behind it.
- Treat all disk data as untrusted. Pass every size and offset through
  `oopsback_core::checked_range`, and return an error instead of panicking.
- Safety checks fail closed: if we cannot tell, the answer is no.
- Packages are called `oopsback-core` and so on, because a crate named `core`
  would clash with Rust's own `core` library.

Safety rules have IDs in `docs/REQUIREMENTS.md`. Threats are in
`docs/THREAT_MODEL.md`.

## Dependencies

| Crate | Used in | Why |
|---|---|---|
| `clap` | `cli` only | Parses arguments and writes `--help`. Parsing by hand is easy to get wrong. |
| `blake3` | `scan` only | Fast, collision-resistant hash for comparing file contents. |
| `winapi-util` | `scan` only | Gives a file's identity, to recognise hard links. Doing it ourselves needs `unsafe`. |
| `serde_json` | `cli`, `cleanup` | Writes `--json`, and the quarantine records. Escaping file names by hand is easy to get wrong. |
| `jiff` | `cli` only | Reads and shows dates in the user's time zone. The standard library cannot. |
| `renamore` | `cleanup` only | Renames without ever overwriting, without our own `unsafe`. Pinned exactly: see ADR 0002. |
| `tempfile` | tests only | Temp folders that are removed even when a test fails. |

`Cargo.lock` is committed, so every machine builds the same versions.

## Upgrading Rust

The compiler is pinned to an exact version, so a new Rust release can never
break the build by surprise. To upgrade:

1. Read the release notes at <https://blog.rust-lang.org>.
2. Change `channel` in `rust-toolchain.toml`.
3. Change `rust-version` in the root `Cargo.toml` to the same version.
4. Run `rustc -vV` in the project. rustup downloads the new version. Check that
   the host is still `x86_64-pc-windows-msvc`.
5. Run the three CI checks above and fix any new warnings.
6. Commit the upgrade on its own, apart from other changes.

CI reads `rust-toolchain.toml`, so it needs no change.
