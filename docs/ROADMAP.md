# Roadmap

Each step starts only when the owner says so. No dates are promised.

- [x] **0. Skeleton**: workspace, shared types, safety checks, docs and CI.
- [x] **1. Duplicate finder (CLI)**: compare files by content with BLAKE3.
- [ ] **2. Search and safe deletion**: SQLite FTS5 index, Recycle Bin, and the
  deletion rules SR-002 to SR-006 in [REQUIREMENTS.md](REQUIREMENTS.md).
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

- [ ] Compare contents again just before deleting. Never trust an old scan.
- [ ] Decide what to do with files that carry alternate data streams (T4).
- [ ] Resolve links, junctions and short names, then check the path again (SR-005).
- [ ] Decide on the known gaps listed under T4 in
  [THREAT_MODEL.md](THREAT_MODEL.md).

## Required before recovery saves files (step 4)

- [ ] Make recovered file names safe (SR-010).
- [ ] Get physical disk identities from Windows (SR-001).
- [ ] Use the separate read-only admin helper for real drives (SR-007).
