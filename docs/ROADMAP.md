# Roadmap

Each step starts only when the owner says so. No dates are promised.

- [x] **0. Skeleton**: workspace, shared types, safety checks, docs and CI.
- [x] **1. Duplicate finder (CLI)**: compare files by content with BLAKE3.
- [ ] **2. Search and safe deletion**
  - [x] Search by name, type, size and date, reading the disk each time.
  - [x] Cleanup preview: `oopsback clean`.
  - [x] The checks that run just before a deletion, tested with a fake.
  - [x] `clean --recycle`: questions, checks and report. Built, but switched off.
  - [ ] Switch on real recycling. See the list below.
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

## Required before real deletion (step 2)

- [x] Compare contents again just before deleting. Never trust an old scan.
- [x] Resolve links, junctions and short names, then check the path again (SR-005).
- [x] Protect `C:\Users`, user profiles and `C:\Windows.old`.
- [x] Show what will happen and ask before deleting anything.
- [x] Refuse hidden extra data, program files and files that belong to programs.
- [ ] Prove that Windows never deletes for good instead of recycling: G6 in
  [THREAT_MODEL.md](THREAT_MODEL.md).
- [ ] The owner decides on G1, G7 and G8, and switches on the `recycle-bin` feature.

## Required before recovery saves files (step 4)

- [ ] Make recovered file names safe (SR-010).
- [ ] Get physical disk identities from Windows (SR-001).
- [ ] Use the separate read-only admin helper for real drives (SR-007).
