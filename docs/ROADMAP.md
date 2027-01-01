# Roadmap

Each step starts only when the owner says so. No dates are promised.

- [x] **0. Skeleton**: workspace, shared types, safety checks, docs and CI.
- [x] **1. Duplicate finder (CLI)**: compare files by content with BLAKE3.
- [ ] **2. Search and safe cleanup**
  - [x] Search by name, type, size and date, reading the disk each time.
  - [x] Cleanup preview: `oopsback clean`.
  - [x] The checks that run just before a move.
  - [x] `clean --quarantine`, `quarantine list` and `quarantine restore`.
  - [ ] The owner does the [manual tests](MANUAL_TESTS.md) for quarantine.
  - [ ] Decide how users free the space that quarantine uses.
  - [ ] Search index with SQLite FTS5, if live search proves too slow.
- [ ] **3. Desktop interface**: Tauri 2, in Arabic (right to left) and English.
- [ ] **4. FAT32 recovery**: from disk images first, then real USB drives.
- [ ] **5. More recovery**: exFAT, NTFS and image preview.

## Required before the repository becomes public

- [ ] **Choose a licence.** Then add a `LICENSE` file and the `license` field in
  `Cargo.toml`. Until then no one has permission to reuse the code, so it is not
  open source yet.
- [ ] Turn on private vulnerability reporting on GitHub, which
  [SECURITY.md](../SECURITY.md) relies on.

## Required before recovery saves files (step 4)

- [ ] Make recovered file names safe (SR-010).
- [ ] Get physical disk identities from Windows (SR-001).
- [ ] Use the separate read-only admin helper for real drives (SR-007).
