---
phase: quick-261230-iaw
plan: 01
status: complete
---

# Clear the build-tool, sanitize-html and spike Dependabot alerts: summary

Of 149 open alerts, 139 are answered here: 90 in development packages, 2 in `sanitize-html` and 47 in spike lock files. GitHub closes
them once this is on `main`.

- The 27 `Cargo.lock` files under `.planning/spikes` are deleted.
- `vite` 6.4.6, `cross-spawn` 7.1.2, `undici` 7.30.5, `js-yaml` 4.3.3 and 3.15.3, `sanitize-html` 2.19.0, and the rest of the list in
  `pnpm.overrides`.
- `node-gyp` is removed from `package.json`; nothing used it. The global install in `.github/actions/install-deps` is untouched.
- `vite` is a declared development dependency now. It came in as a peer of its plugins before, so an override did not move it.
- `eslint-plugin-import-x` 4.20 loads `minimatch` 11. `typescript-eslint` is held at `~8.56.0`: 8.79 reports 207
  `no-unnecessary-type-assertion` errors in existing code. 8.56 found one real nit, fixed in `meta/downloadHelperBinaries.ts`.

## Left open

i18next (22 to 26), uuid, zip (Tauri updater plugin), rsa, protobuf and glib.

## Checks

On macOS: codecheck, lint, dead code, renderer build, `pnpm audit --prod --audit-level high`, the i18n extractor without a catalog
change, and Vite's dev server answering. Jest passes except `genI18nGateScope` A-17, which also fails without this change:
`8f84b6b666` added `ScriptsCard.tsx` and did not refresh `meta/i18nForkTouchedFiles.json`. CI covers Windows and Linux. The app was not started.
