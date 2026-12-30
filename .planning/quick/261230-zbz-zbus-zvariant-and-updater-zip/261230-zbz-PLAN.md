---
phase: quick-261230-zbz
plan: 01
type: execute
files_modified:
  - src-tauri/Cargo.toml
  - src-tauri/Cargo.lock
  - src-tauri/deny.toml
  - meta/__tests__/cargoFeatures.test.ts
---

# Clear the zbus, zvariant and zip advisories

The supply-chain audit fails on `main` over new `zbus` and `zvariant` advisories, and `zip` holds the last critical Dependabot alert.

## Tasks

1. Update `zbus` and `zvariant` in the lock file past their fixed versions.
2. Drop `zip`: turn off the default `zip` feature of `tauri-plugin-updater`, after checking that no published update needs it.
3. Remove the `deny.toml` exceptions that no longer match anything, and update the pinned crate names.

## Verify

- `cargo deny check advisories`, `cargo test --workspace`, `pnpm test`, `pnpm lint`, `pnpm codecheck`, `pnpm planning-gates`
- `cargo check` of `notify-rust` for Linux and of the updater plugin for Windows
- `npx prettier --check` on the changed test file and these records
