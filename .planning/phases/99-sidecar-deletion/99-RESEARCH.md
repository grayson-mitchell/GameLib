# Phase 99: Sidecar deletion - Research

**Researched:** 2026-12-23
**Domain:** Removing the Node sidecar and `src/backend` from a Tauri v2 app, proving packages are Node-free, updater test
**Confidence:** HIGH for the inventory and the updater finding; MEDIUM for per-format package inspection on Windows and Linux (not run)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Update test
- **D-01 (from build):** The update-from-previous-release test starts from the **v0.15.6 draft** (the last build
  with the sidecar), installed by hand from the draft's assets. It does not start from the published v0.8.0.
- **D-02 (real feed):** The new release is **published for real**, so the `updater` release's `latest.json` moves
  to it through `promote-updater-feed.yml`. That workflow has never run against a real publish, so this also
  proves it. No separate test feed and no special "previous" build. — **Reversibility:** costly — a published
  release and a moved feed are public; undoing means unpublishing and re-uploading the old manifest.
- **D-03 (all three OSes):** The operator runs the live update by hand on macOS (signed and notarized), Windows
  (installer updater) and Linux (AppImage). The finished-download-list check (98 D-12) runs on the same builds.

#### Windows and Linux live checks
- **D-04 (pass bar, triage like 98.5):** The update test and the packaging criteria must pass. Any other failed
  live check becomes a todo accepted as an open gap, unless it loses data or blocks launching.
- **D-05 (cannot be run):** A check that needs something not to hand (for example gamescope or umu-run, a GOG
  version 1 title, an EA or Ubisoft installer title) is recorded as not run, keeps a todo saying what it needs,
  and does not block the phase.

#### Test gates
- **D-06 (move live gates):** Tests under `src/backend` that guard something that still exists (for example the
  release workflow, fake-HOME isolation, the IPC contract) move to `meta/` or the frontend project.
  Port-tracking tests are deleted. The plan lists every one, with its fate and why.
- **D-07 (return gate covers packages):** `nodeRetired.test.ts` checks the source tree and config, **and** each
  release job inspects its built package and fails on a Node runtime or sidecar binary.

#### Extra debt
- **D-08:** Only the EA/Ubisoft installer signature check is folded in (below). The Windows move progress and
  GOG version 1 `/ProductId` bugs stay as todos.

#### Folded Todos
- `.planning/todos/completed/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md`
  (filed under completed, but 91.2 D-54 scheduled the work here and it is not done; confirm against the code):
  check the Authenticode signature of the downloaded EA or Ubisoft installer before running it on Windows, and
  delete a stale installer left on disk.
- `.planning/todos/pending/2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md` and
  `...-on-linux.md`: real-title launches.
- `.planning/todos/pending/2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` and
  `.planning/todos/pending/2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md`.
- `.planning/todos/pending/2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md`.
- `.planning/todos/pending/2026-12-17-phase-99-finished-list-survives-an-upgrade.md`: runs inside the update test.

The live checks in this list follow D-04 and D-05.

### Claude's Discretion
- Plan split and deletion order; where each surviving gate lands; how the release jobs inspect each package
  format; how the package size delta is measured and recorded.
- The new release's version number and release branch mechanics (it must be higher than 0.15.6, see code
  context).
- The wording that replaces the CLAUDE.md sidecar convention with the Rust shutdown contract (SC5), including
  the `gamelib-conventions` skill text.

### Deferred Ideas (OUT OF SCOPE)
#### Reviewed Todos (not folded)
- `2026-12-12-windows-move-progress-bytes-and-eta-follow-one-file.md`: not chosen (D-08).
- `2026-12-12-gog-v1-setup-passes-the-language-as-productid.md`: not chosen (D-08).
- The other `todo.match-phase` hits matched on generic words and are unrelated to sidecar deletion.

Also out of scope per the Phase Boundary: new features, Phase 100 (game page) and Phase 101 (Steam Verify & Move).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description (verbatim, `.planning/REQUIREMENTS-v0.11.md:49-50`) | Research Support |
|----|-------------|------------------|
| RET-02 | "The macOS, Windows and Linux packages contain no Node runtime or sidecar binary; the signed and notarized macOS build passes `codesign --verify --deep`; auto-update from the previous release works" | Package inspection (Pattern 2), codesign commands, **updater blocker (Open Question 1)**, carry-over facts |
| RET-03 | "`src/backend`, the SEA build, the backend jest project and the sidecar CI steps are deleted, and a gate fails if any of them returns" | Inventory, deletion order, test fate table, `nodeRetired.test.ts` design |
</phase_requirements>

## Summary

The deletion itself is well bounded. `src/sidecar/index.ts` is already a stub, the shell no longer spawns it, and only two type-only imports in `src/common/types.ts` reach `src/backend` from production code. The work is mostly moving shared test helpers and about 70 live tests out of `src/backend`, then removing the sidecar packaging and CI steps in one consistent cut.

**The update test cannot pass as specified.** Neither v0.15.6 nor `main` contains any code that checks for or installs an update. The updater plugin is registered and nothing calls it; the renderer has no `updater:` permission. SC2 and D-01/D-02 need an operator decision before planning (Open Question 1). Three other statements in CONTEXT.md are also out of date: `promote-updater-feed.yml` has run once successfully (for v0.8.0), the EA/Ubisoft signature check is implemented, and 91-UAT test 5 already passed.

SC4 has a second precondition: local `main` is 953 commits ahead of `origin/main`, the last pushed Rust CI run was red on all three OS legs, and `cargo-deny` is red.

**Primary recommendation:** settle Open Question 1 first; then plan in this order: relocate helpers, move tests, delete `src/backend`, remove the sidecar, add the return gates, fix CI after a push, release and live-test.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Update check, download, install | Rust shell | GitHub `updater` release (static feed) | Renderer has no updater permission; install must run the Rust shutdown path |
| Package-content inspection | CI (release job) | `meta/` script | Only the job holds the built package |
| Source/config return gate | jest `meta` project | none | Node stays a developer tool |
| Credentials and settings | OS keychain + Rust store | none | Unchanged by this phase; only verified |
| Installer signature check | `gamelib-legendary` crate | none | Already implemented |

## Project Constraints (from CLAUDE.md)

- Stack is React + TypeScript on Rust/Tauri. Do not raise deviation from upstream Heroic.
- Targets Linux, macOS, Windows.
- New todos in `.planning/todos/pending/` carry `severity:`, `platform:`, `ready:` bare, lowercase, in that order (`pnpm planning-gates`).
- Child processes spawned from `src/` or `meta/` use `createFakeHomeProfile()`. Moving the helper must keep this rule enforceable.
- Rust spawns go through `gamelib-proc`; in-flight work holds a `gamelib_core::shutdown::global()` Registrant; exit work fits `ExitBudget::DEFAULT` (5 s); bound boot work. Applies to any updater trigger.
- UAT items: `### N.` at column 0, inline `expected:`, `result:` opening with a status word.
- Every task `<verify>` runs `npx prettier --check` over the exact paths written (check `--file-info` first).
- Executor dispatch names only the SUMMARY files a plan needs; test/build output is filtered to failures and summary lines.
- After code changes run `graphify update .`.
- Operator rules from memory: no users yet, so no back-compat or migration code; dev launch is `pnpm tauri:dev`; UAT checkpoints in plain language.
- Auto-mode rule: no `gh secret` use; no writes to the two `secretStore.ts` paths (already gone with the backend).

## Standard Stack

No new dependencies. [VERIFIED: codebase]

| Tool | Version | Purpose |
|------|---------|---------|
| `tauri-plugin-updater` | 2.10.1 (cargo registry source read) | Updater, already registered |
| `tauri-apps/tauri-action` | `@v1` | Build, bundle, sign, draft release |
| `meta/releaseNeedles.cjs` pattern | in repo | Model for package inspection |
| jest + ts-jest | root `jest.config.js` multi-project | Gates |
| `codesign`, `spctl`, `xcrun stapler`, `hdiutil` | macOS system | Signature and dmg checks |

Removed by this phase: devDependency `"postject": "1.0.0-alpha.6"` (`package.json:180`).

## Package Legitimacy Audit

Not applicable: the phase installs no packages. Removed: none. Flagged: none.

## Architecture Patterns

### System flow (release and update)

```
push tag vX (or dispatch) --> release-tauri.yml (3 legs)
   vite build --> tauri-action: cargo build + bundle + sign/notarize
        --> [NEW] inspect built package: Node needles / forbidden names --fail--> job red
        --> draft + prerelease release (assets, .sig, latest.json)
operator publishes draft --> promote-updater-feed.yml --> `updater` release latest.json
installed app --> [MISSING TODAY] Rust update check --> download --> minisign verify
   --> run shutdown/quit path --> install --> relaunch --> same keychain + store files
```

### Inventory of what is still sidecar / Node backend (question 1)

| Area | Items | Action |
|------|-------|--------|
| Source | `src/sidecar/index.ts` (stub: writes `__GAMELIB_SIDECAR_READY__`, resumes stdin); `src/backend/**` (27 non-test files, 125 test files, fixtures) | delete after moves |
| Type imports into backend | `src/common/types.ts:10-20`: `export { Path }`, `import type LogWriter from 'backend/logger/targetWriter'` (used at `:549` `logWriters?: LogWriter[]`); `backend/schemas` `Path` zod brand | move `schemas.ts` to `src/common`; replace or move the `LogWriter` type |
| `package.json` | `build:sidecar`, `build:sidecar-sea`, `smoke:sidecar`, `smoke:exit-check`, `postject`, `backend-di-ceilings`, `boundaries`, `steam-line-ceiling`; `tauri:dev:packaged` is `"pnpm exec vite build && pnpm build:sidecar-sea && tauri build --debug"` | delete; keep `tauri:dev:packaged` without the SEA step. `"main": "build/main/main.js"` is a stale Electron field |
| Tauri config | `src-tauri/tauri.conf.json:55` `"externalBin": ["binaries/gamelib-sidecar"]`; `src-tauri/binaries/` and its `.gitignore` | remove |
| Resources | `build/locales`, `public/fixes`, `changelog.json`, `webviewPreload.js` (renderer injection script), `icon.png` | keep; none is Node |
| Entitlements | `src-tauri/entitlements.plist`: `com.apple.security.cs.allow-jit` only | it served the SEA sidecar [ASSUMED]; keep unless a signed build proves removal safe (helpers are signed by "Sign every Mach-O") |
| Rust | `src-tauri/src/sidecar_absent_proof.rs` (test-only source pins), comments in `main.rs`/`native_router.rs`, `Cargo.toml` description, `capabilities/default.json` description | keep the proof, review its pins; wording only elsewhere |
| Wire names | `sidecar_invoke`, `sidecar_send`, `sidecar_store_snapshot` (`src/common/types/sidecarTransport.ts`, `main.rs`) | live relay commands, not Node. Renaming is not required by any success criterion; leave. The return gate must not match these |
| `meta/` | `buildSidecar.ts`, `buildSidecarSea.ts`, `sidecarStartupSmoke.cjs`, `sidecarExitCheck.ts`, `coldBootTiming.ts` (times `build/main/sidecar.js`), `probeSeaInWorker.ts`, `esbuildWorkerBundleShared.ts`; tests `buildSidecarSea`, `sidecarExitCheck`, `itadKeyDefine` (uses the shared bundle file), `sidecarBackendAbsent`, `backendDiCeilings`, `boundaryGates` | delete or retarget; check `electronAbsence` and `releaseItadKey` assertions |
| Ratchets / lint / config | `meta/backendDiCeilings.cjs` + `meta/backendDiCeilings/*.json`; `meta/steamLineCeiling.cjs` (scope is backend steam, one file left); `meta/gameInfoNarrowingCeiling.cjs` `SCAN_DIRS = ['src/frontend', 'src/backend', 'src/common']`, floor `DEFAULT_MIN_FILES = 525`, baseline lists a backend fixture; `meta/logSecretGate.ts:426` `DEFAULT_SCOPE_ROOT = 'src/backend'`; `.dependency-cruiser.cjs`; `.unimportedrc.json`; `eslint.config.mjs` `src/backend/**` blocks; `knip.jsonc` entries `src/sidecar/index.ts`, `meta/buildSidecarSea.ts`; `.gitignore`, `.prettierignore` backend lines; `vite.config.ts:69` `['backend', 'frontend', 'common']`; root `jest.config.js` projects; `tsconfig.json` | edit |
| Hooks | `.husky/pre-push` runs `pnpm boundaries`, `pnpm steam-line-ceiling`, `pnpm backend-di-ceilings` | remove the lines in the same commit; `meta/__tests__/tsconfigMeta.test.ts` cites `.husky/pre-push:2`, so keep line 2 |
| Scripts / docs | `meta/genStoreTable.ts:35` and `meta/bridgeCensus.ts:1497` hard-code backend paths; `scripts/verify-branding.cjs` reads backend files (no caller found in `package.json`, workflows or `meta/`; delete); `README.md` sidecar build section (about lines 165-276); `.github/copilot-instructions.md`; `src-tauri/crates/README.md` points at backend gates | edit or delete |
| Rust paths INTO `src/backend` | `gamelib-steamlaunch/src/route.rs:329` and `gamelib-steamsvc/src/refresh_inputs.rs:43`: `"/../../../src/backend/storeManagers/steam/bridge/bridge-allowlist.json"`; `gamelib-steaminstall/tests/golden_redist.rs:47`: `"../../../src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists"` | move the JSON and fixtures, update Rust in the same commit (the two `include`s break the build otherwise). `gamelib-shortcuts/tests/golden_add.rs:2634` tolerates an absent TS file |
| CI `release-tauri.yml` | matrix `sidecar_triple`; "Build self-contained sidecar (Node SEA)" with `GAMELIB_SIDECAR_TARGET_TRIPLE`; "Prune non-frontend build intermediates" removes `build/node-dist`, `sea-config.json`, `sidecar-prep.blob` | delete the SEA parts; keep the prune step's guards |
| CI `rust-test.yml` | "Build self-contained sidecar (Node SEA)..." and "Placeholder for externalBin"; the latter throws `tauri.conf.json declares no bundle.externalBin -- this step is stale; delete it` | delete both **in the same commit** as `externalBin` |
| CI `test.yml` / `lint.yml` | `test.yml:57` `pnpm smoke:sidecar`; `lint.yml` `boundaries`, `steam-line-ceiling`, `backend-di-ceilings` | delete |

39 files in `meta/__tests__` mention `src/backend`; sweep every one. [VERIFIED: grep]

### Safe deletion order (each step leaves the tree green)

1. **Relocate shared helpers and data**: `testUtils/*` (43 test imports of `censusFloor`, 22 `portSliceGate`, 20 `infoPortGate`, 16+11 `stripSourceComments`, 14 `fakeHomeProfile`, 13 `tauriShellSource`), to `meta/testUtils/`; `schemas.ts`, `scanTypes.ts`, `steamFilesTypes.ts` to `src/common`; `bridge-allowlist.json` (with the three Rust paths) and `registeredStores.json`. Importers: 29 `meta/__tests__` files use `homedir`/fake-home helpers, `meta/*Cli.ts` scripts, and frontend tests importing `backend/testUtils/stripSourceComments`.
2. **Move surviving tests** (table below), fixing relative depth.
3. **Delete** port and dead tests, the rest of `src/backend`, the backend jest project, backend ratchets and configs, the three lint/hook steps.
4. **Remove the sidecar**: `src/sidecar`, `externalBin`, build/smoke scripts and tests, `package.json`, all CI sidecar steps, README; turn `sidecarBackendAbsent.test.ts` into `nodeRetired.test.ts`.
5. **Add package inspection** to the release job.
6. **SC5 docs.**
7. **Push and get CI green.**
8. **Version bump, release, updater test, live checklist.**

Steps 1-3 can be one wave of several plans; `meta/__tests__/sidecarBackendAbsent.test.ts` holds a `SURVIVORS` list that fails both on a new backend file and on a listed file that disappears, so every move edits it. Its comment already says: "Phase 99 relocates the helpers the Meta project still imports ... and empties this list when it deletes src/backend."

### Test fate table (question 2, D-06): all 125 files under `src/backend`

**Delete: port-tracking (24)**, `__tests__/`: depot, download, engineWine, gog, humble, info, launch, legendary, logger, nativeSeam, nile, scanner, shortcuts, sideload, signIn, steamBridgeInstall, steamCm, steamFiles, steamInstall, steamLaunch, steamLib, steamPolls, steamServices, storeHost (each `*PortComplete.test.ts`). Why: they assert that deleted TypeScript stays deleted, which `nodeRetired` covers by forbidding the whole tree.
Before deleting, lift the live Rust or renderer rules into a new `meta/__tests__/rustSourceRules.test.ts`: `steamBridgeInstall` (no bare spawn, hand-rolled kill, `PR_SET_PDEATHSIG`, `remove_dir_all`; `allow_logon` once; `src/bottle` rules), `steamInstall` (crate source rules), `steamPolls` (no hold/re-arm symbol in Rust), `logger` and `storeHost` (retired identifiers and flags absent from `src-tauri`), `info` (no `__ITAD_API_KEY__` define), `scanner` (keeps Rust regression fixtures). Each executor must read the file's test titles before deleting; this list came from titles only. [ASSUMED complete]

**Delete: other (15)**

| File(s) | Why |
|---------|-----|
| `__tests__/gogGateLiterals`, `nileGateLiterals` | pin literals for finished 92.x live gates |
| `__tests__/moduleStateCensus`, `jestGlobalSetup` | backend module state and backend jest setup |
| `__tests__/plainTextInterpolationCensus` | its `CENSUS` array is empty and the scanned steam TS is gone |
| `__tests__/runnerCallSites` | one remaining case pins a type literal in `common/types.ts` |
| `logger/__tests__/` forwarder, forwarderCalibration, forwarderGolden, logPrefixParity, loggerWriters, targetWriter | test the dead TS logger; Rust goldens live in `gamelib-log/tests/fixtures` (check `logPrefixParity` first if any TS prefix type survives in `common`) |
| `sidecar/__tests__/` seamBranchParity, structuralContainment, testContainment | empty census, and guards of the backend jest containment |

That is 15 files here. **`sidecar/__tests__/phase70PassthroughCensus`** (1) is also a delete: a tombstone for one removed identifier.

**Move to `meta/__tests__/` (guards something that exists)**

| Guarded thing | Files (`__tests__/` unless prefixed) | Edit needed |
|---------------|-------|------|
| Release and packaging | releaseWorkflow, runnersOnedirWorkflow, tauriConf, packagingConfig, signMachOResources, trayIconAssets, tauriWindowConfig | `tauriConf` ("bundle.externalBin includes binaries/gamelib-sidecar") and `packagingConfig` ("exactly [...]") must invert; `releaseWorkflow` loses sidecar steps |
| Capabilities and Cargo | capabilities, capabilitiesDefault, cargoFeatures | if an updater trigger is added, check capability assertions |
| Shell source gates | tauriShellSource, longRunningChannels, quitTeardownWiring, loginChromeCssInjection, macosEpicEmbedSource, macosEpicEmbedDiagPersistence, keyringDiagPersistence, shellDiagPersistence, shellLogCategoryOnly, windowsDeepLinkSuppression, dialogOptionForwarding, dummyStoreHarnessContainment | paths only; check `quitTeardownWiring` for sidecar-era assertions |
| Rust/TS wire parity | depotChannelParity, safetyChannelParity, safetyWireParity, shortcutsChannelParity, steamPollChannelParity, settingsBaseOptionalKeys, i18nGolden, steamAuthSessionPolicy, scanners/scanChannelParity, stores/schemaDescriptor, stores/storePolicyVectors, stores/storeTable | `steamAuthSessionPolicy` imports `backend/schemas`-era paths |
| Absence gates | discordPresenceAbsent, launchHookChannelRetired, sharedBridgeBottleRetired, e2eSurfaceGone, phase983RowCensus, phase984RowCensus | keep the Rust and renderer halves; drop backend roots |
| Committed fixtures (redaction) | engineWine, gog, humble, legendary, nile, shortcuts, steamBridge `*FixtureRedaction`; info/fixtureRedaction | paths |
| Repo rules | fakeHomeIsolation, stripSourceComments, testUtils/censusFloor, testUtils/steamBridgeHelperWire | see Pitfall 2 |
| IPC schemas (`src/common/types/ipc`) | sidecar/: ipcDomainCensus, nativeChannelOwnership, rendererAllowList, gameDetailsImportGate, installFlows, gamelibNamespaceLoad; sidecar/ipcSchemas/: appShell, gameInfoParity, humble, logger, mainWindowTestStubs, queueStorePush, runnerMiscEngine, sidecarInternal, wineTools | type-level assertions must stay inside a `tsc` program (`tsconfig.meta.json`) |
| Native C helpers | storeManagers/steam/: installAppHarness, steamAppStateHelper, steamInstallAppHelper, steamPlayingSessionHelper; bridge/: cbqueue, helperIntegration (3255 lines), helperNetHarness; with their C/TS/JSON fixtures | these spawn compiled binaries: keep `createFakeHomeProfile()` |
| Steam contracts | storeManagers/steam/: metadataCapture, removeCopies, steamDepotSkipCopyCensus; bridge/allowlist; localFiles/shortcutsFixtures (with `buildShortcutsFixtures.ts`) | allowlist path |

**Move to `src/common`** (pure unit tests of common code): `__tests__/storeMapping`, `titleMatch`, `discounts/badges`, `discounts/storeSearchBadges`, `launchrust/knownFixes.shims`, `storeManagers/steam/steamInstallFormContracts`. **Move to `src/frontend`**: `__tests__/storeKinds` (renderer mirror of the store table).

Helpers `__tests__/helpers/{defined,workflowSteps}.ts` and `skip.ts` move with their importers. `test_data/` and `wine/runtimes/.../ArchiveWithSubfolder.tar.xz` are unused unless a moved test names them (grep, then delete).

### Pattern 1: `nodeRetired.test.ts` (D-07, source half)

Evolve `meta/__tests__/sidecarBackendAbsent.test.ts`. Assert, each with a planted self-test:
- no tracked file under `src/backend/` or `src/sidecar/`;
- `tauri*.conf.json` has no `externalBin` and no resource ending `.node` or naming `node`;
- no jest project named `Backend` / rooted at `src/backend`;
- `package.json` has none of `build:sidecar`, `build:sidecar-sea`, `smoke:sidecar`, `postject`;
- no workflow step runs those scripts or names `GAMELIB_SIDECAR_TARGET_TRIPLE` / `binaries/gamelib-sidecar`;
- the deleted `meta/` build and smoke files do not exist;
- every release matrix leg runs the package inspection step (parse YAML as `meta/__tests__/releaseNeedlesWorkflow.test.ts` does).
Keep the existing `DELETED_FILES` / `DELETED_MODULE_NAMES` lists.

### Pattern 2: package inspection (D-07, package half; question 3)

One script (`meta/noNodeInPackage.cjs`) that takes an **extracted directory**, plus thin per-OS extraction steps after `tauri-action`. It runs on dry runs too.

| OS | Built artifact | Extract |
|----|----------------|---------|
| macOS | `src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/*.dmg` | `hdiutil attach -readonly -nobrowse -mountpoint "$D"`, scan, `hdiutil detach` |
| Linux | `src-tauri/target/release/bundle/appimage/*.AppImage` | `--appimage-extract` in an empty temp dir (no FUSE needed) |
| Windows | `src-tauri/target/release/bundle/nsis/*-setup.exe` | `7z x` into an empty temp dir [ASSUMED: 7z on `windows-latest`, and 7z unpacks NSIS LZMA] |

Bundle paths for Linux and Windows are the standard Tauri layout [ASSUMED]. Fail on:
- **names**: `gamelib-sidecar*`, `node`, `node.exe`, `*.node`, `libnode*`;
- **content needles** (joined from parts, as `releaseNeedles.cjs` does): `NODE_SEA_FUSE_fce680ab2cc467b6e072b8b5df1996b2`, `node_module_register`, `https://nodejs.org/download/release/`.

Measured on v0.15.6: the sidecar holds 1, 1 and 6 of these; `gamelib-shell` holds 0 of all three, and the sidecar was the only file over 3 MB with the fuse. [VERIFIED: local dmg, mounted read-only] Do **not** use `gamelib-sidecar` or `__GAMELIB_SIDECAR_READY__` as content needles: the v0.15.6 shell contains both.

Control, so the gate cannot pass vacuously: the same run scans the runner's own `node` executable (`process.execPath`) and requires every needle to hit, and requires a minimum file count in the extracted tree. Exit codes 0 clean, 1 found, 2 nothing proven. Whether every official Node build on all three runners carries all three strings is [ASSUMED]; verify in the first dry run. The PyInstaller helpers (legendary, gogdl, nile) are not expected to match [ASSUMED; verify].

`releaseWorkflow.test.ts` bans upload-artifact and cache actions, so inspect in the same job. `tauri-action` uploads draft assets **before** this step runs: a red job leaves a draft that must not be published.

### Signature and size (question 3)

Add a macOS step, gated on signing being enrolled:

```bash
codesign --verify --deep --strict --verbose=2 "$APP"
spctl --assess --type execute -vv "$APP"
xcrun stapler validate "$APP"
```

On v0.15.6 all three pass: "valid on disk / satisfies its Designated Requirement", `source=Notarized Developer ID`. [VERIFIED: local dmg]

Size delta: draft asset sizes are readable with `gh release view <tag> --json assets`. Baseline v0.15.6 (bytes) [VERIFIED: gh]:

| Asset | Bytes |
|-------|-------|
| `GameLib_0.15.6_aarch64.dmg` | 104362732 |
| `GameLib_0.15.6_aarch64.app.tar.gz` | 106083534 |
| `GameLib_0.15.6_amd64.AppImage` | 176953848 |
| `GameLib_0.15.6_x64-setup.exe` | 119639793 |

Installed macOS baseline: `.app` 262992 KiB; `gamelib-shell` 35687008 bytes; `gamelib-sidecar` 124558032 bytes. Record the new numbers in a table in the phase VERIFICATION.

### Anti-patterns to avoid
- Deleting `externalBin` without deleting the rust-test placeholder step (CI throws by design).
- Lowering a census floor to silence a failure without recounting what the scan now covers.
- Writing needles as whole literals in the inspection script.
- Publishing a draft to "see if promotion works": it is public and hard to undo.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead |
|---------|-------------|-------------|
| Update download/verify/install | custom HTTP + replace | `tauri_plugin_updater::UpdaterExt` (verifies minisign) |
| Feed update | manual `latest.json` edit | `promote-updater-feed.yml` (byte-identical, refuses downgrade) |
| Authenticode check | a second implementation | existing `gamelib-legendary` `game/signature.rs` |
| Comment-stripping in source gates | new regex | `stripSourceComments` helper |

## Runtime State Inventory

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | Keychain service `com.gamelib.launcher`, accounts `steam-refresh-token`, `humble-session`, `humble-csrf`, `steamgrid-api-key`, `itad-api-key`: identical in `release/v0.15.6` and HEAD (`main.rs` `keyring_account`). Bundle identifier `com.gamelib.shell` and updater pubkey identical. Store files under the app folder are written by Rust in both; 98.5-06 removed the queued-writes fence and sidecar store origin from `gamelib-store/src/host.rs` | none; verify live (RET-02) |
| Live service config | GitHub releases: `updater` release serves v0.8.0's `latest.json`; drafts for v0.15.x; a second stale v0.8.0 draft. CI secrets `ITAD_API_KEY`, `TAURI_SIGNING_*`, `APPLE_*` | publish per D-02; no secret changes |
| OS-registered state | `gamelib://` handler (Windows HKCU, self-healed on launch), game shortcuts. None names the sidecar. A running v0.15.6 sidecar dies with its shell on quit [ASSUMED] | none; confirm no `gamelib-sidecar` process remains after update |
| Secrets/env vars | `GAMELIB_SIDECAR_TARGET_TRIPLE` (CI only); `GAMELIB_DEV_SECRET_VAULT` (compiled out of release) | delete the first with the steps |
| Build artifacts | `src-tauri/binaries/gamelib-sidecar-aarch64-apple-darwin`, `build/main/`, `build/node-dist/` on each of three machines; installed `.app` replaced by updater; the memory note "fresh worktree needs build:sidecar-sea" becomes obsolete | delete locally (ignored files); update memory/docs |

## Updater from v0.15.6 (question 4)

| Fact | Value | Source |
|------|-------|--------|
| v0.15.6 base | `release/v0.15.6` `6482115cf2`; one commit off `main` (the version bump, 2026-12-18); merge-base `0ad126d879` | [VERIFIED: git] |
| Endpoint | `https://github.com/grayson-mitchell/GameLib/releases/download/updater/latest.json` (`tauri.conf.json:74`), same in both | [VERIFIED] |
| Public key | identical in both; `installMode` `passive` | [VERIFIED: git diff, only `version` differs] |
| Draft v0.15.6 | draft + prerelease; dmg, app.tar.gz+sig, AppImage+sig, setup.exe+sig, latest.json | [VERIFIED: gh] |
| `latest.json` keys | `linux-x86_64`, `linux-x86_64-appimage`, `windows-x86_64`, `windows-x86_64-nsis`, `darwin-aarch64`, `darwin-aarch64-app`; URLs are `api.github.com/.../releases/assets/<id>` | [VERIFIED: downloaded manifest] |
| Feed today | v0.8.0, published 2026-10-01 | [VERIFIED: gh] |
| `promote-updater-feed.yml` | **ran successfully** on 2026-10-01 (run 36904385028, v0.8.0); two later runs skipped by the `v` tag filter. Its header and D-02's "never run" are stale | [VERIFIED: gh run list] |
| Release triggers | `push: tags: 'v*'` and `workflow_dispatch` (`dry_run` default true); `tagName: v__VERSION__` comes from `tauri.conf.json`, `releaseDraft: true`, `prerelease: true` | [VERIFIED: release-tauri.yml] |
| Version surfaces | `package.json`, `src-tauri/Cargo.toml` (+ lock), `tauri.conf.json` (`appVersionParity.test.ts`), `public/changelog.json` (`changelogVersionGate.test.ts`) | [VERIFIED] |

**Version:** use `0.16.0`. `main` says `0.11.0`; anything not above 0.15.6 is never offered.
**Release mechanics:** cut `release/v0.16.0`, bump all surfaces, push the branch, then push tag `v0.16.0`. The tag-push path creates the draft for a tag that already exists. A dispatch leaves the tag uncreated until publish, and publishing may then fire `push: tags` and rebuild over a published release [ASSUMED; tag-first avoids the question]. Merge the bump back or leave `main` as is, deliberately.
**Things that would break the update:** signing key or password mismatch (preflight step and `pnpm verify:updater-key` exist); renamed artifacts or a missing platform key in `latest.json` (assert the six keys after the build); a manifest whose version differs from the tag (promotion only warns); publishing a draft whose inspection step failed.

### Open Question 1: the app never checks for updates (BLOCKS SC2 as written)

Evidence [VERIFIED]:
- `git grep -E "UpdaterExt|\.updater\(\)|updater_builder|plugin-updater|plugin:updater|tauri_plugin_updater"` over `src`, `src-tauri/src`, `crates`, `package.json` at `release/v0.15.6` and HEAD finds only `.plugin(tauri_plugin_updater::Builder::new().build())` (`release/v0.15.6` `main.rs:2342`, HEAD `main.rs:1982`).
- `capabilities/default.json` has no `updater` permission in either; `withGlobalTauri` is false.
- Plugin 2.10.1 registers state and JS commands; no automatic check.
- Phase 35's live gate already recorded that no UI control triggers an update check (`.planning/milestones/v0.8-phases/35-.../35-LIVE-GATE.md`, around line 1083).
- The "check for updates on startup" setting and the release-notice path are inert (`latest_releases()` returns empty).

So a v0.15.6 install will never update itself, whatever the feed says.

Options for the operator:

| Option | What | Cost / conflict |
|--------|------|-----------------|
| A (recommended) | Add a Rust-side update trigger. Cut `v0.15.7` from `release/v0.15.6` with only that trigger (sidecar intact) as the baseline, install it from its draft, then publish 0.16.0 and watch it update | one extra signed build; departs from D-01/D-02 "no special previous build". Truest test of "sidecar build updates to sidecar-free build" |
| B | Add the trigger to 0.16.0; test carry-over from v0.15.6 by installing over it by hand, and test auto-update as 0.16.0 to 0.16.1 | no backport; two publishes; never proves updating from a sidecar build |
| C | Drop auto-update from SC2 / RET-02, test install-over only, file the updater as later work | edits a requirement; ships an app that cannot update |

A trigger is needed in every option but C, or no shipped build can ever be updated. It is small but it is new behaviour, which the Phase Boundary excludes, hence an operator decision. No users exist yet, so A's only purpose is test fidelity; B is the cheapest honest alternative.

**If a trigger is built** (plugin source read, 2.10.1):

```rust
// tauri_plugin_updater::UpdaterExt
let update = app.updater_builder()
    .on_before_exit(move || { /* run the app's exit teardown, then app.cleanup_before_exit() */ })
    .build()?
    .check()
    .await?;
if let Some(update) = update {
    let bytes = update.download(|_, _| {}, || {}).await?;
    // confirm pending operations (the quit path) BEFORE install
    update.install(bytes)?;
    app.restart();
}
```

- On Windows `install()` calls `on_before_exit` then `std::process::exit(0)`; `RunEvent::Exit` (where `handle_exit` runs the exit budget) never fires. The default hook is only `cleanup_before_exit()`. [VERIFIED: plugin `updater.rs:835-865`, `lib.rs:103-108`] The teardown must be called explicitly.
- A boot check is in-flight work: hold a Shutdown Registrant and put a timeout on it.
- Decide the surface: startup check honouring the existing setting plus a confirm dialog is the smallest.

### Other open questions
2. **Push.** SC4 and the release need `main` pushed (953 commits). Recommendation: an explicit operator-authorised push early in the phase so CI feedback arrives before the release.
3. **`logSecretGate`.** Its only scope is `src/backend`. Recommendation: delete with a one-line reason, or retarget to `src/frontend` + `src/preload` if the operator wants it kept.
4. **`cargo test --workspace` literal wording.** CI runs `-p` lists plus `--bin gamelib-shell`. All 46 crate directories are in a `-p` list [VERIFIED: diff] and the shell has only a bin, so coverage matches. Recommendation: switch to `cargo test --workspace` (keep the early safety and proc steps), or record the equivalence in VERIFICATION.

## Credential and settings carry-over (question 5)

- Keychain names, identifier and signing team are unchanged, so the Keychain ACL should apply without prompts [ASSUMED until the live check]. In v0.15.6 the sidecar already reached the keychain through the shell, so the item creator is the shell binary.
- File-based store tokens (legendary, gogdl, nile config folders) keep their paths [ASSUMED; goldens cover format].
- Humble: a session held only in the vault can redirect sync off-origin silently, and re-sign-in may be needed (pending todo `2026-12-07-humble-vault-only-session-redirects...`; 94-VALIDATION "Finding carried forward").
- Live checklist for the update test: signed in to each store before; after update no Keychain prompt, all five secrets present, settings and library unchanged, finished-download list and queue intact (98 D-12).
- Related open bug: library empty after GOG/Amazon re-sign-in on signed builds (`2026-12-19-library-empty-after-sign-in-...`, `ready: live-gate`, major). The new signed build carries the trace; run its reproduction here. It was not folded by CONTEXT; raise it with the operator.

## Live checks handed to Phase 99 (question 6)

**Already done:** 91-UAT test 5 (91.2 D-44) passed 2026-12-08 on Windows 11 with legendary 0.21.0 through `gamelib-legendary-cli`, not through the app (91-VALIDATION still lists it). `2026-11-20-gog-windows-elevation-live-check` is `status: CLOSED` in completed/; confirm it covers 92 D-15's UAC item before dropping it.

| # | Check | Source | OS | Needs / risk of not run |
|---|-------|--------|----|--------|
| 1 | Update test + package inspection + codesign (must pass, D-04) | SC1-2 | all | Open Question 1 |
| 2 | Finished list and queue survive upgrade | todo 2026-12-17 (98 D-12) | macOS, then all | two builds |
| 3 | Move refused over another store's install; DLC move not refused (log `Refused to move the install folder: nested-known-install`) | todo 2026-12-11 | any | two installed games |
| 4 | Credential upgrade (no loss, no prompt) | 85 D-10 | Win, Linux (macOS in item 1) | signed-in accounts |
| 5 | Real title through the Rust funnel: play, status, quit, playtime, after-script | 88-VALIDATION handoff 1 | Win, Linux | one installed title |
| 6 | Windows Game Job re-adopted after Force Quit | handoff 2 | Win | |
| 7 | `Start-Process -Wait` with launcher child (A7) | handoff 3 | Win | launcher-style title |
| 8 | gamescope, umu-run, mangohud, gamemoderun | handoff 4 | Linux | hardware/tools likely missing |
| 9 | Wine/Proton launch and member re-adoption | handoff 5 | Linux | Proton runner |
| 10 | Shortcuts, Steam shortcut, GOG icon; robocopy move with locked file; `gamelib://` logs "windows pipe"; VC++ prompt; build+tests | todo 2026-12-21 windows (98.1/98.2/98.4 UAT) | Win | |
| 11 | Build+tests; 98.2 item 10; Snap warning (98.4-UAT #18) | todo 2026-12-21 linux | Linux | Snap may be unavailable |
| 12 | wine-manager (Wine-GE/Proton) and runtimes downloads | 87 D-13 | Linux | |
| 13 | ProtonDB / Steam Deck rows; anticheat null and artwork paths | 86 D-16 | Linux (Win for paths) | |
| 14 | In-game EOS overlay; real legendary output | 91 D-05/D-06 | Win, Linux | Epic title |
| 15 | Real `eos-overlay info` capture; declined-prefix check | 91.2 D-54 | Win, Linux | |
| 16 | Real gogdl and nile output; GOG UAC | 92 D-15 | Win, Linux | GOG/Amazon titles |
| 17 | Shortcuts (`.lnk`, `.desktop`); Humble hidden webview (2 MB URL cap, referrer, Cloudflare) | 94 D-11 | Win, Linux | Humble account; do not reveal the two reserved test-game keys early |
| 18 | Real-title checks | 89 D-23, 90 D-21 | Win, Linux | read those CONTEXT entries when building the checklist |
| 19 | `cargo test ... -- --ignored the_production_signer_check_reads_a_signed_program`; live EA and Ubisoft installs | 91.2 D-54 | Win | EA/Ubisoft titles likely missing (D-05) |

Also expected, not a failure: SmartScreen on unsigned Windows builds. The planner should open each named CONTEXT/UAT when writing the checklist; rows 13-18 are summaries.

## EA/Ubisoft installer signature check (question 7)

**Done.** Quick task 261220-gst (commits `7ab0e7a5e2`, `ed508b1654`, `65f555dc20`, `1de3062bba`; on `main`, not in v0.15.6). `gamelib-legendary/src/game/signature.rs` `authenticode_signer()` uses windows-sys `WinVerifyTrust` (`WTD_REVOKE_NONE`) and `CertGetNameStringW`; `game/install.rs` `install_launcher` removes a stale installer, re-downloads, and checks the signer against `"Electronic Arts, Inc."` / `"UBISOFT ENTERTAINMENT INC."`; non-Windows returns `Err("unchecked")`. Remaining for 99: the ignored Windows test at `tests/golden_flows_install.rs:1982` and, if titles exist, live installs. The Windows arm has never executed. Plan verification only; do not plan implementation.

## SC5 text locations (question 8)

| Where | Change |
|-------|--------|
| `CLAUDE.md` Conventions table row "create a timer, watcher, socket or child handle in the sidecar" | delete; keep the Rust row |
| `CLAUDE.md` intro "Six conventions... Three of the six are discipline-only... The sixth (Rust spawns and exit work)" | becomes five; recount |
| `CLAUDE.md` Project Skills bullet "the sidecar exit contract" | reword |
| `.claude/skills/gamelib-conventions/SKILL.md` frontmatter description | drop sidecar trigger |
| same, section "The sidecar's exit contract" (about lines 126-199) | delete |
| same, "The Rust shutdown contract" (about 201-290) | remove "Rust counterpart of the sidecar's exit contract above... stays as it is until Phase 99", "half 2 of the sidecar's contract", "sidecar grace (2 s)", "the sidecar's process group", "D-15 interim" TS-launch text; check each claim against `gamelib-core::shutdown` first; update gate paths that move |
| same, fake-HOME section | `jest.setupContainment.ts`, smoke exemption, helper path |
| `README.md` sidecar build section | rewrite |

Historical spike and milestone documents stay.

## CI state (question 9)

- `origin/main` = `26050b1473` (2026-12-20); local `main` is 953 commits ahead. CI says nothing about current code. [VERIFIED: git, gh]
- Last 6 `rust-test.yml` runs on `main` failed. Run 50602564578: macOS multi-crate step and clippy (`too_many_arguments`); Ubuntu multi-crate and shell tests; Windows multi-crate (about 37 `gamelib-steambridge` tests), shell test and clippy (`too_many_arguments`, `unused_mut`).
- Todos tracking these: `2026-12-20-rust-ci-test-failures-outside-phase-92-2`, `2026-12-20-clippy-ratchet-fails-on-macos-and-windows`, `2026-12-17-steambridge-unit-tests-red-on-windows...`, the three-shell-test and steamlaunch/delete-route reds, several flaky-test todos. Some may be fixed by local commits.
- `audit.yml`: cargo-deny fails on RUSTSEC-2026-0649, -0650, -0659 (`serde_json` 1.0.151; `cargo update -p serde_json` to >= 1.0.157). `pnpm-audit`, `test.yml`, `codecheck.yml`, `lint.yml` passed on `26050b1473`.

Budget at least one plan for "push, read CI, fix reds" with more than one round; the Windows leg is the slowest to iterate.

## Common Pitfalls

1. **Containment lost on move.** The Backend jest project redirects HOME (`jest.setupContainment.ts`, `jest.globalSetup.js`); Meta, Common and Frontend have none. Check every moved test for writes through `homedir`/env; give spawning tests `createFakeHomeProfile()`. `fakeHomeProfile.ts`'s eight env keys derive from the containment file, so move that constant first.
2. **`fakeHomeIsolation` pins paths and counts.** `SCAN_ROOTS ['src','meta']`, `MIN_FILES_SCANNED = 600`, `HELPER_REL_PATH 'src/backend/testUtils/fakeHomeProfile.ts'`, an allow entry for `jest.setupContainment.ts`, and an exemption for `meta/sidecarStartupSmoke.cjs` that must go with the file ("every declared exemption still exists on disk"). Recount the floor after deletion.
3. **Relative depth.** `src/backend/__tests__` is three levels below the root; `meta/__tests__` is two. A wrong `join(__dirname, ...)` in a census scans nothing and passes. Keep or add a floor in every moved scan.
4. **Floors and baselines elsewhere** drop when files leave (`gameInfoNarrowing` 525, `censusFloor` users). Recount, do not guess.
5. **Stray untracked trees.** `GameLib-gate-target/` sits inside the repo and `.claude/worktrees/phase-97.3` exists; walkers must skip them and they can hide or invent hits.
6. **Hook and CI drift.** `.husky/pre-push` and `lint.yml` both call the removed scripts.
7. **`sidecar_absent_proof.rs`** pins source text; reword comments carefully and run the shell tests.
8. **Bloated cargo target.** Use a fresh `CARGO_TARGET_DIR=../GameLib-gate-target` for gate runs.
9. **Release job needs `ITAD_API_KEY`** at the `tauri-action` step; leave that env when editing around it.

## State of the Art

| Old | Current | Impact |
|-----|---------|--------|
| Shell spawns a Node SEA sidecar | 98.5: no spawn; stub still built and shipped (124.6 MB) | this phase removes it |
| Installer run unchecked | checked (261220-gst) | verify only |
| Separate `draft-release-*.yml` Electron jobs | gone; only `release-tauri.yml` | promote workflow's Electron comments are stale |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `allow-jit` served only the SEA sidecar | Inventory | removing it could break a signed helper; keep by default |
| A2 | 7z on `windows-latest` unpacks the NSIS installer | Pattern 2 | need another extractor |
| A3 | Linux/Windows bundle paths | Pattern 2 | step fails loudly; adjust |
| A4 | Official Node on every runner carries all three needles; PyInstaller helpers carry none | Pattern 2 | control arm exits 2, or false positive |
| A5 | Publishing a dispatch-made draft may fire `push: tags` | Release mechanics | avoided by pushing the tag first |
| A6 | Keychain ACL and file-store paths carry over without prompts | Carry-over | RET-02 fails live |
| A7 | The listed rules are the only live ones inside `*PortComplete` tests | Fate table | a gate silently lost; executor reads each file |
| A8 | No `gamelib-sidecar` process survives the update | Runtime state | file lock on Windows install |

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Node / pnpm | tests, meta | yes | v22.23.4 / 10.28.0 | none needed |
| cargo / rustc | SC4 | yes | 1.99.1 | none needed |
| codesign, spctl, stapler, hdiutil | SC1 | yes | macOS 27.2 | none |
| gh (authenticated) | releases, CI | yes (read calls) | | |
| Docker, 7z | local Linux/Windows checks | no | | CI runners |
| Windows 11 machine | D-03, live checks | yes (used 2026-12-08) | | |
| Linux machine | D-03, live checks | not confirmed | | none: D-03 AppImage update needs one; ask the operator up front |
| Disk | release builds | 182 GiB free | | |

**Missing with no fallback:** a Linux desktop (unconfirmed) for the AppImage update test.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | jest + ts-jest (multi-project); cargo test |
| Config | `jest.config.js`, `meta/jest.config.js`, `src/common/jest.config.js` |
| Quick run | `pnpm exec jest --selectProjects Meta --runTestsByPath <file> 2>&1 \| tail -40` |
| Full | `pnpm test:ci && pnpm codecheck && pnpm find-deadcode && pnpm planning-gates && pnpm lint`; `cd src-tauri && CARGO_TARGET_DIR=../../GameLib-gate-target cargo test --workspace` (place the target outside the repo) |

### Phase Requirements to Test Map
| Req | Behavior | Type | Command | Exists? |
|-----|----------|------|---------|---------|
| RET-03 | tree and config stay Node-free | unit | `jest ... meta/__tests__/nodeRetired.test.ts` | no, Wave 0 (from `sidecarBackendAbsent`) |
| RET-03 | release legs run the inspection | unit (YAML) | same file or `noNodeInPackageWorkflow.test.ts` | no |
| RET-02 | inspection script detects and controls | unit, planted fixtures, exit 0/1/2 | `jest ... meta/__tests__/noNodeInPackage.test.ts` | no |
| RET-02 | built packages clean | CI, dry run | `release-tauri.yml` dispatch (`dry_run` true) | no |
| RET-02 | macOS signature | CI + manual | `codesign --verify --deep --strict` | no |
| RET-02 | update trigger (if built) runs teardown before install, bounded check | Rust unit / source pin | `cargo test --bin gamelib-shell updat` | no |
| RET-02 | update and carry-over | manual-only (three OSes, real feed) | UAT items | no |
| SC4 | workspace green on three OSes | CI | `rust-test.yml` | exists, red |
| SC5 | convention text replaced | gate | `nodeRetired` may assert the old heading is absent | no |

### Sampling Rate
- Per task: the touched test files, `pnpm codecheck` for moves, scoped `prettier --check`.
- Per wave: full suite above (compare the jest test count before and after moves: moved tests must not vanish).
- Phase gate: CI green on a pushed commit, release dry run green on three legs, UAT recorded.

### Wave 0 Gaps
- [ ] `meta/testUtils/` home for relocated helpers
- [ ] `meta/noNodeInPackage.cjs` and its test
- [ ] `meta/__tests__/nodeRetired.test.ts`
- [ ] Baseline record: jest suite and test counts per project before any move

## Security Domain

| ASVS | Applies | Control |
|------|---------|---------|
| V2 Authentication | carry-over only | unchanged keychain names; no new auth |
| V3 Session | no | |
| V4 Access Control | yes (webview permissions) | keep `updater:` permissions out of the renderer |
| V5 Input Validation | yes | moved IPC schema tests must keep running |
| V6 Cryptography | yes | plugin minisign verification; `WinVerifyTrust`; never hand-roll |
| V10/V14 Malicious code, build config | yes | package inspection, no secrets in logs, no artifact upload |

| Threat | STRIDE | Mitigation |
|--------|--------|------------|
| Tampered update payload or feed | Tampering | minisign check with committed pubkey; byte-identical promotion |
| Older manifest promoted | Tampering | promotion refuses downgrade |
| Forced exit mid-operation during update | DoS / data loss | quit-path confirm and teardown before `install()` |
| Vacuous inspection gate | Tampering | control arm and file-count floor |
| Fixture leaking credentials after move | Information disclosure | move redaction tests with their scan roots intact |
| Signing secrets | Information disclosure | no `gh secret` use; do not print env |

## Sources

### Primary (HIGH)
- Repository files and git history at HEAD and `release/v0.15.6`, read this session
- `tauri-plugin-updater` 2.10.1 source in the local cargo registry
- `gh` read-only: releases, asset list, v0.15.6 `latest.json`, workflow runs
- v0.15.6 dmg, mounted read-only

### Secondary / Tertiary
- None; no web research was needed. Unverified items are in the Assumptions Log.

## Metadata

- Inventory and updater finding: HIGH
- Test fates: MEDIUM (classified from headers and titles, not full reads)
- Package inspection: MEDIUM for macOS, LOW-MEDIUM for Windows and Linux (not executed)
- Live checklist: MEDIUM (compiled from handoff text)
- **Valid until:** 2027-01-06, or until the next push changes CI state
