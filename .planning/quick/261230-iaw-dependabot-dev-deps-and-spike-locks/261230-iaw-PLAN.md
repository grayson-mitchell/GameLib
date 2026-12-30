---
phase: quick-261230-iaw
plan: 01
type: execute
files_modified:
  - package.json
  - pnpm-lock.yaml
  - meta/knip-baseline.txt
  - .planning/spikes/**/Cargo.lock
---

# Clear the build-tool, sanitize-html and spike Dependabot alerts

149 open alerts on 2026-12-30: 90 in npm development packages, 47 in spike lock files, 12 in what ships.

## Tasks

1. Delete the 27 tracked `Cargo.lock` files under `.planning/spikes`. Decided by the user: the exact versions an experiment ran with
   are given up (git history keeps them).
2. Raise the npm development packages and `sanitize-html` past their first patched version: direct ones in `package.json`, transitive
   ones in `pnpm.overrides`, as the repo does already. Remove the unused `node-gyp`, the only source of `tar`.

Out of scope: i18next, uuid, zip, rsa, protobuf, glib.

## Verify

- Every npm alert outside the scope list is answered by the versions in `pnpm-lock.yaml`, checked against the alerts' own ranges
- `pnpm codecheck`, `pnpm lint`, `pnpm test`, `pnpm exec vite build`, `pnpm find-deadcode`, `pnpm i18n` without a catalog change
- `npx prettier --check` on the changed files
