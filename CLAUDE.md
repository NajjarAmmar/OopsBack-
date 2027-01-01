# OopsBack: rules for working on this code

OopsBack is a Windows tool to search for files, find duplicates, delete copies
safely, and recover deleted files from USB drives and SD cards. Only the
duplicate finder works today: see `docs/ROADMAP.md` for what comes next.

## Git: only the owner commits and pushes

- NEVER run `git push`, in any form. Only the owner pushes, using GitHub Desktop.
- NEVER commit, merge, rebase, reset, tag, or create, switch or delete branches.
- NEVER run `gh`, and never open or merge a pull request.
- Reading is allowed: `git status`, `git diff`, `git log`,
  `git branch --show-current`.
- If a task seems to need one of these forbidden actions, do not do it. Tell the
  owner what to do in GitHub Desktop.
- At the end of the work, suggest the commits with file lists and messages. Then
  stop.

`.claude/settings.json` also blocks the usual forms of these commands. It cannot
catch every form, so these rules apply even when a command is not blocked.

## Rules

- The owner is new to Rust. Keep code simple, and comment on why, not what.
- The app has no network access and no telemetry. All data stays on the device.
- Never open a real disk or delete a real user file. Tests use memory or temp
  folders only.
- `unsafe` code is forbidden in every crate.
- Add a dependency only when it is needed now, and list it below with the reason.
- Do not weaken or delete a test to make it pass.
- If something is unclear or risky, ask. Do not guess.
- Work on one roadmap step at a time, and only when the owner says to start it.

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
| `search` | Find files by name, type, size and date. Read-only. |
| `dedupe` | Find identical files. Read-only. |
| `cleanup` | Safe deletion. The only crate that may ever delete. |
| `recovery` | Read-only recovery, behind the `FileSystemReader` trait. |
| `cli` | The `oopsback` command. |

- Feature crates depend on `core`, never on each other. Only `cli` connects them.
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
| `blake3` | `dedupe` only | Fast, collision-resistant hash for comparing file contents. |
| `winapi-util` | `dedupe` only | Gives a file's identity, to recognise hard links. Doing it ourselves needs `unsafe`. |
| `serde_json` | `cli` only | Writes `--json`. Escaping file names by hand is easy to get wrong. |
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
