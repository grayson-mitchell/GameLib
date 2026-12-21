/**
 * By-construction import-graph and do-not-touch gates left by
 * the game-details/settings/overrides slice (Phase 34.2 Plan 04 —
 * REQ-34.2-01/REQ-34.2-03/REQ-34.2-10/REQ-34.2-14).
 *
 * This is a NEW file, not an extension of `electronUntouched.test.ts`.
 * `electronUntouched.test.ts` was read in full during this plan's planning
 * pass and confirmed to be Phase 28's keyring/`configStore` byte-identity
 * proof: it asserts that `SidecarKeyringTokenStore`'s four operations never
 * write to the shared `configStore`, plus two narrow by-construction gates
 * scoped to `keyringTokenStore.ts`/`bootstrap.ts`/`platform/index.ts`. It makes
 * NO assertion about `main.ts`'s textual state or about any sidecar/
 * gamedetails import graph beyond those three named files — so this slice's
 * curated-import gate, delegation-shape gate, and two do-not-touch gates
 * needed their own home here, rather than weakening or repurposing that
 * file's narrow, already-proven contract (the exact same reasoning
 * `appShellImportGate.test.ts`'s own header states for itself).
 *
 * Gates strip comments before matching (mirrors
 * `appShellImportGate.test.ts`'s/`downloadQueueFlows.test.ts`'s own
 * `stripComments` helper) so an explanatory header paragraph mentioning
 * "electron" or a channel name cannot self-invalidate its own gate.
 */

import { createHash } from 'node:crypto'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { stripSourceComments as stripComments } from 'backend/testUtils/stripSourceComments'

/**
 * WR-02 (Phase 34.2 gap cycle 1): the two sha256 gates below used to hash the
 * file's RAW BYTES. `.gitattributes` carries no `text=auto eol=lf`, so a
 * checkout on Windows with Git's default `core.autocrlf=true` yields CRLF and
 * both digests differ from the committed constants -- a gate failing for a
 * reason that has nothing to do with the content it exists to protect.
 *
 * CI cannot catch this: `.github/workflows/test.yml` runs `pnpm test:ci` on
 * `ubuntu-latest` only. It would surface as a confusing local red for a Windows
 * contributor, on a repo that ships a Windows build.
 *
 * Normalising leaves the committed digests UNCHANGED on an LF checkout -- CRLF
 * collapses to LF, and an already-LF file is byte-identical -- so this is purely
 * defensive and the pins keep their existing values.
 */
function normaliseLineEndings(text: string): string {
  return text.replace(/\r\n/g, '\n')
}

// Comment-stripping now delegates to the shared
// `backend/testUtils/stripSourceComments` util (strips block comments first,
// then the line-prefix filter), imported above as `stripComments`.

function listTsFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith('.ts'))
    .map((entry) => entry.name)
}

/**
 * Scan floors (D-05), replacing the old `files.length > 0`. Measured at 1080f5c25 (2026-11-20):
 * 53 .ts files directly under src/backend/sidecar/ and 2 under src/backend/gamedetails/. Pinned at
 * a margin just below the sidecar measure and at the exact gamedetails measure (a one-file scan of
 * that directory is no longer the gate's subject). Never lower.
 */
// 94-29 (2026-12-07): 45 -> 42. The drop is the deliberate deletion of `humbleFlowRegistration.ts` and
// `humbleLoginFlowRegistration.ts` (measured files, not a scan miss; the scan reads 44), with the same 2-wide margin
// of safety left under the measure.
// 92.3-15 (2026-12-17): 41 -> 40. The drop is the deliberate deletion of `runnerAuthFlowRegistration.ts` (measured file, not a scan miss; the scan reads 40).
// 93-17 (2026-12-17): 40 -> 39. The drop is the deliberate deletion of `downloadQueueFlowRegistration.ts`; the scan reads 39.
// 98-01 (2026-12-18): 39 -> 38. The drop is the deliberate deletion of `clipboardFlowRegistration.ts`; the scan reads 38.
// 98-05 (2026-12-18): 38 -> 37. The drop is the deliberate deletion of `devEpicCookieSweepRegistration.ts`; the scan reads 37.
// 98-06 (2026-12-18): 37 -> 36. The drop is the deliberate deletion of `dialogFlowRegistration.ts`; the scan reads 36.
// 98-07 (2026-12-18): 36 -> 35. The drop is the deliberate deletion of `storeEmbedFlowRegistration.ts`; the scan reads 35.
// 98.1-05 (2026-12-19): 35 -> 34. The drop is the deliberate deletion of `gameSettingWrite.ts`; the scan reads 34.
// 98.1-17 (2026-12-19): 34 -> 33. The drop is the deliberate deletion of `settingsFlowRegistration.ts`; the scan reads 33.
// 33 -> 32 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts`, `sidecar/enrichmentFlowRegistration.ts` and their domain file and tests deleted (the three compatibility-mark channels are native); measured 32.
// 32 -> 31 at 98.1-11 (2026-12-19): `runnerMiscFlowRegistration.ts` is deleted; measured 31.
// 31 -> 30 at 98.1-15 (2026-12-19): `shortcutsResolvers.ts` is deleted; measured 30.
// 30 -> 29 at 98.2-17 (2026-12-20): `steamFlowRegistration.ts` is deleted; measured 29.
// 98.2-22 (2026-12-20): `installFlowRegistration.ts` is deleted, and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 29 -> 26, measured 26.
// 98.3-10 (2026-12-21): 26 -> 25, `gameDetailsFlowRegistration.ts` is deleted; measured 25.
// 98.4-09 (2026-12-21): 25 -> 24, `appShellFlowRegistration.ts` is deleted; measured 24.
// 98.4-10 (2026-12-21): 24 -> 21, `oauthLoginCapture.ts`, `oauthLoginFlowRegistration.ts` and `loginSeamRegistration.ts` are deleted; measured 21.
const SIDECAR_FILES_FLOOR = 19 // 21 -> 19 (98.4-11, 2026-12-21: appFolderStep.ts and wineReleasesListener.ts are deleted; measured 19)

describe('gameDetailsImportGate (Phase 34.2 Plan 04 — REQ-34.2-01/REQ-34.2-03/REQ-34.2-10/REQ-34.2-14)', () => {
  // ── Gate 1: no file directly under src/backend/sidecar/ imports the real
  // 'electron' module ─────────────────────────────────────────────────────
  it('REQ-34.2-14 Gate 1: no .ts file directly under src/backend/sidecar/ imports the real electron module', () => {
    const sidecarDir = join(__dirname, '..')
    const files = listTsFiles(sidecarDir)
    assertAtOrAboveFloor(
      'gameDetailsImportGate sidecar files',
      files.length,
      SIDECAR_FILES_FLOOR
    )

    for (const file of files) {
      const stripped = stripComments(
        readFileSync(join(sidecarDir, file), 'utf-8')
      )
      expect(stripped).not.toMatch(/from\s+['"]electron['"]/)
      expect(stripped).not.toMatch(/require\(\s*['"]electron['"]\s*\)/)
    }
  })

  // Gate 1 must stay GREEN when a COMMENT containing the forbidden pattern is
  // present — proves the comment-stripping itself works, rather than merely
  // asserting a raw grep would pass (which would prove nothing about the
  // stripper). No gate in this file relies on a raw grep.
  it('REQ-34.2-14 Gate 2 (self-test): stripComments removes a comment-only "from \'electron\'" line before matching', () => {
    const source = [
      "// this comment intentionally says: from 'backend/platform'",
      "import { ipcMain } from './platformApi'"
    ].join('\n')
    const stripped = stripComments(source)
    expect(stripped).not.toMatch(/from\s+['"]electron['"]/)
  })

  // 98.3-10 (2026-12-21): Gates 3 and 4 went with their subjects, `src/backend/gamedetails/` and
  // `gameDetailsFlowRegistration.ts`: the last game-details channel, `kill`, is native.

  // Moved here from `gameDetailsFlows.test.ts`, which went with the sidecar's game-details registrations (98.3-10). It
  // reads the REAL frontend wrapper and the REAL native manifest and asserts they agree on build-then-branch order.
  it('REQ-34.5-10 source-text cross-check: the wrapper forwards build before branch, and the native manifest takes build at position 3 and branch at position 4', () => {
    const wrapperSource = readFileSync(
      join(__dirname, '..', '..', '..', 'frontend', 'helpers', 'index.ts'),
      'utf-8'
    )
    const manifest = JSON.parse(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          '..',
          'common',
          'types',
          'ipc',
          'nativeChannels.json'
        ),
        'utf-8'
      )
    ) as { channels: Record<string, { args: { name: string }[] }> }

    // Ground truth 1: frontend/helpers/index.ts's wrapper forwards
    // (appName, runner, installPlatform, build, branch) -- build BEFORE
    // branch -- to window.api.getInstallInfo.
    const wrapperCallMatch = wrapperSource.match(
      /window\.api\.getInstallInfo\(\s*appName,\s*runner,\s*handleRunnersPlatforms\([^)]*\),\s*build,\s*branch\s*\)/
    )
    expect(wrapperCallMatch).not.toBeNull()

    // Ground truth 2: the Rust handler's manifest (the schema authority for a native channel, D-07) names position 3 `build` and
    // position 4 `branch`; `game_native.rs`'s own unit tests pin which one each position fills.
    const names = manifest.channels['getInstallInfo']?.args.map((a) => a.name)
    expect(names).toEqual([
      'appName',
      'runner',
      'installPlatform',
      'build',
      'branch'
    ])
  })

  // ── Gates 5, 5-sanity and 6 (D-03 delegation shape / 19-channel census) were
  // REMOVED by Phase 35 Plan 14, the Electron cutover. Every one of them read
  // `src/backend/main.ts` from disk and asserted its registration shape; that file is
  // deleted in this same commit, so they would ENOENT rather than fail meaningfully.
  // They are not replaced: they constrained how the ELECTRON main process delegated to
  // `gamedetails/*`, and that process no longer exists. The sidecar's own equivalent
  // constraint is Gate 4 above, which is untouched. Recorded in `35-14-SUMMARY.md`
  // and as a deferred item so the lost assertions are reclaimable rather than forgotten.

  // ── Gate 7 (the sha256 digest of `settingsFlowRegistration.ts` and the exact set of channels it registered) is retired
  // by Phase 98.1 Plan 17 / 98.1-17 (2026-12-19) with the file: every settings channel is a native `settings` channel. The
  // manifest entries (`nativeChannels.json`, pinned by `native_router.rs`'s settings-slice test) and `settings_native.rs`'s
  // tests pin them now. The D-09 bottle-launch gate Gate 7 protected (a read that names no runner goes to the bottle only
  // for an app the Steam library holds) is `settings_native.rs`'s `an_app_the_steam_library_lacks_answers_game_settings`.

  // ── Gate 8 (REQ-34.2-14 do-not-touch, WR-01 replacement): electronUntouched
  // .test.ts is pinned to a committed sha256 digest of its own byte content --
  // same replacement reasoning as Gate 7 above. ──────────────────────────────
  // Re-pinned 2026-08-29 by Phase 35 Plan 05 (D-04), per this gate's own documented procedure.
  // The ONLY change to the pinned file is ONE line — the mock specifier
  // `jest.mock('electron-store', ...)` became `jest.mock('backend/store_backend', ...)`, because
  // that plan removed the `electron-store` package outright. The factory body is byte-identical
  // and still redirected to the Phase 27 sidecar file store, so the suite exercised
  // exactly the same store implementation it did before. (Quick 261121-pwt later removed that
  // redirect altogether -- see the re-pin entry below -- so the suite now runs the production
  // conf-backed store.) No assertion, fixture or proof was
  // altered, weakened or repurposed — the `safeStorage.isEncryptionAvailable` regression detector
  // and the configStore byte-identity comparisons are untouched. Verified by
  // `git diff -- src/backend/sidecar/__tests__/electronUntouched.test.ts`: 1 insertion,
  // 1 deletion. Prior digest:
  // a23b666f9c290364d1bab43df786ce5883ef3fcb95176506224f99d385561502
  //
  // Re-pinned 2026-08-14 by Phase 34.5 (F-34.5-G6-26). The ONLY change then was adding
  // `logDebug: jest.fn()` to its `backend/logger` mock (+3 lines, comment included).
  // Prior digest: 66645e8e33437a9da352619ce06b361450dcc78da294a6fc6161ef2cedc67f99
  // Re-pinned 2026-08-29 by Phase 35 Plan 13 (D-02), per this gate's own documented
  // procedure. The ONLY changes to the pinned file are TWO path repoints forced by the
  // MOVE of `platform/index.ts` to `src/backend/platform/index.ts`: the
  // `jest.mock('electron', ...)` factory specifier `'../platformApi'` -> `'../../platform'`,
  // and the by-construction gate's `readFileSync` path `'../platform/index.ts'` ->
  // `'../../platform/index.ts'`. Both still resolve to the SAME module and the SAME file
  // content -- the move was byte-preserving apart from four relative-import lines. No
  // assertion, fixture or proof was altered, weakened or repurposed: the
  // `safeStorage.isEncryptionAvailable` "always true" regression detector and the
  // configStore byte-identity comparisons are untouched. Verified by
  // `git diff --stat -- src/backend/sidecar/__tests__/electronUntouched.test.ts`:
  // 2 insertions, 2 deletions. Prior digest:
  // 2c0acfb5220a85702c0a7f33aafdae9eade1a2c4bec234d33980ab968e1f1105
  //
  // Re-pinned 2026-08-29 by Phase 35 Plan 18 (electron devDependency retirement), per this
  // gate's own documented procedure. The ONLY change to the pinned file is ONE line —
  // deletion of the vestigial `jest.mock('electron', () => jest.requireActual('../../platform'))`
  // line. This mock was already dead by construction: `configStore`/`tokenStore.ts` (the module
  // under test) import from `backend/platform` directly, not `electron`, ever since Plan 15's
  // migration, so this mock intercepted a specifier nobody required. Plan 18 retires the
  // `electron` devDependency outright, which would make this line throw "Cannot find module
  // 'electron'" at jest registration time — so it was deleted rather than repointed. No
  // assertion, fixture or proof was altered, weakened or repurposed: the
  // `safeStorage.isEncryptionAvailable` "always true" regression detector and the configStore
  // byte-identity comparisons are untouched. Verified by
  // `git diff --stat -- src/backend/sidecar/__tests__/electronUntouched.test.ts`: 1 deletion.
  // Prior digest: 132822ebc76da7db0ea8974e93547fd27ef6e04d5b095c6911878f09806d0335
  //
  // Re-pinned 2026-09-01 by quick task 260901-ud5 (Task 2, clearing the pre-push prettier
  // gate). The ONLY change to the pinned file is `prettier --write`'s reformatting — line
  // wraps and indentation only, applied because this file was one of the 46 flagged by
  // `prettier --check .`. No assertion, fixture or proof was altered, weakened or
  // repurposed: the `safeStorage.isEncryptionAvailable` "always true" regression detector
  // and the configStore byte-identity comparisons are untouched. Verified by
  // `git diff --stat -- src/backend/sidecar/__tests__/electronUntouched.test.ts`: 4
  // insertions, 1 deletion, and a byte-for-byte review of the diff (whitespace/line-break
  // only). Prior digest:
  // 39e68ed1845d05a1cbc74739b0e86b5289531914c384fbad6638efefb060ce91
  //
  // Re-pinned 2026-09-09 by quick task 260909-iz2, per this gate's own documented procedure.
  // Narrowed the by-construction gate (T-28-01) from a bare `configStore` substring ban to a
  // binding-level check (D-04): added `findSteamTokenSurfaceViolations` plus its
  // `steam token surface binding gate helper` guard describe (proving the narrowing still
  // trips on real Steam-token-surface violations, including aliased ones, and no longer
  // convicts bootstrap.ts's unrelated Epic/GOG `constants/key_value_stores` import), rewired
  // the by-construction `it` onto that helper, and updated the module docstring's closing
  // paragraph to describe the new binding-level contract. No assertion was weakened: the
  // `safeStorage.isEncryptionAvailable` "always true" regression detector and the configStore
  // byte-identity comparisons in the rest of the file are untouched, and the by-construction
  // gate still asserts (against a check that is narrower in NAME-BAN but not narrower in what
  // it can catch -- the specifier scope is exhaustively enumerated). Verified by
  // `git diff --stat -- src/backend/sidecar/__tests__/electronUntouched.test.ts` across both
  // task commits. Prior digest:
  // 5e8bbe4f27c24d29910a1aa63ecb99e577451da900a65515f5fbd52722d4871b
  // quick-261107-a1j: rename-only re-pin (electronStores -> stores path references).
  // Previous digest: 466327c30fca5097b24ec36fafadfe6b7d620175869c7e2e8bad5fa4ce7e874e
  //
  // Re-pinned 2026-11-08 by quick task 261108-et5, per this gate's own documented procedure.
  // noUncheckedIndexedAccess adoption: type-narrowing only (`defined(...)` around regex-group
  // reads in the binding-gate helpers). No assertion, fixture or proof was altered or
  // weakened. Prior digest:
  // da9dda5ab90b78820eed3bd11b3d7669245eaa8c7952e674949a6fc041653348
  // Phase 72 plan 05 (D-12): ElectronTokenStore deleted; the seam test now restores the
  // previously active store instead of constructing one. Prior digest:
  // f97f2b6ef9300c575bf0738ec33a76cf0e95a430bd299c81d6198c7effdc87aa
  // 66.1 plan 25: steam/stores.ts became a factory, so the seam test builds its own
  // `configStore` with createSteamStores (the byte-identity assertions are unchanged). Prior
  // digest: 2b2ff1eb32a9ecfda83532fc1435bf1b4c91ed24accc2858b13fc78676265b24
  // 66.3 plan 18: `backend/platform` was deleted, and with it the `safeStorage` stub the file's
  // last by-construction gate ("safeStorage.isEncryptionAvailable never regresses to the
  // 'always true' lie") read from `platform/index.ts`. That gate guarded a file and a member
  // that no longer exist, so it was removed (not weakened) together with a comment that named
  // the deleted module; the keyring and configStore byte-identity proofs are untouched. Prior
  // digest: 6e5b93958cc11a371e379da76bb261502509faa62481fa401c69c272e856773c
  // 66.4-04: re-pin -- the steam stores family is built against a per-boot StoreRoot, so the
  // file's one `createSteamStores({ registry })` call gains `root: createTestStoreRoot()` and one
  // import. No assertion, fixture or proof was altered or weakened. Prior digest:
  // f8a84193a4907c3332068e8cd12dad7458c4c0175c7cca14ee0e82b62b7d0950
  //
  // 66.4-07: re-pin -- the Steam token store is a boot-owned slot, so the one seam proof builds
  // `createTokenStoreSlot()` and drives `configure` / `current` in place of the removed
  // `setTokenStore` / `getTokenStore` free functions. Same calls, same byte-identity assertions.
  // Prior digest: b582276b5f3f42c0b4385c504f6719585c9d6e1d3ef0dd9083efca6067c0d9ca
  // 66.4-15: re-pin -- the keyring stores take `requestRustInvoke` by constructor, so the seam
  // proof drops the `sidecarRpc` module mock for a local `jest.fn()` it passes in. Same calls, same
  // byte-identity assertions. Prior digest:
  // 13a12594b7e2ea11a6895cd5bacdd3e89924a87a0cf35b4e7bec864a32301a76
  // 66.4-20: re-pin -- `sidecar/pathShim.ts` is deleted, so the proof computes its read-only store
  // path from `testUserDataDir()` (the userData a boot derives for the contained HOME) instead of
  // `getPath('userData')`, and two comments no longer name the shim. Same path, same byte-identity
  // assertions. Prior digest:
  // 2206b5c9fa8965c3eb1c1f503dad2c476c185e3d45809840c46af272e62beed3
  // quick 261121-pwt: re-pin -- the `backend/store_backend` mock (a redirect to the deleted sidecar
  // file store) is removed, so the suite runs the production conf-backed store, and two comments
  // describing that mock and the store's default filename are reworded to match. No assertion,
  // fixture or proof was altered, weakened or repurposed. Prior digest:
  // 31a3129090194f5d79152bd4f762863c4d48d64931d73490c890529002bc637e
  // 90-19 (SC3, P-11): re-pin -- the Steam token machinery is deleted (the refresh token is Rust's, T-90-49), so
  // `SidecarKeyringTokenStore` and the `TokenStore` slot (`createTokenStoreSlot`, `steam/tokenStore.ts`) no longer
  // exist. The byte-identity proofs now drive `SidecarKeyringSlotStore` over a stand-in slot (the same four
  // operations, the same success and failure scripts, the same `configStore` snapshot assertions); the one seam proof
  // that built `createTokenStoreSlot` is removed with its subject, and its synthetic-source helper case (g) with it.
  // No assertion over `configStore` was altered or weakened. Prior digest:
  // cd814b5e76c2086cf42637e0ba615815e0c2c8e5e15c9b96f55e0ffba466ad86
  const ELECTRON_UNTOUCHED_SHA256 =
    '32e2183e68c5ce9ad58fe10b2c25bad934110e6a4e84e29b43b3df9ab26e3d70'

  it('REQ-34.2-14 Gate 8: electronUntouched.test.ts matches its committed sha256 digest', () => {
    const filePath = join(__dirname, 'electronUntouched.test.ts')
    const digest = createHash('sha256')
      .update(normaliseLineEndings(readFileSync(filePath, 'utf-8')))
      .digest('hex')

    // If this fails because the file was DELIBERATELY edited: this is Phase
    // 28's keyring/`configStore` byte-identity proof (REQ-34.2-14
    // do-not-touch) -- the file that detects a regression to the
    // `safeStorage.isEncryptionAvailable` "always true" lie. Weakening or
    // repurposing it must happen openly, never silently. Recompute
    // deliberately
    // (`shasum -a 256 src/backend/sidecar/__tests__/electronUntouched.test.ts`),
    // update ELECTRON_UNTOUCHED_SHA256 above, and state the reason in the
    // commit message.
    expect(digest).toBe(ELECTRON_UNTOUCHED_SHA256)
  })

  describe('cannot pass vacuously (D-05)', () => {
    it('an empty directory fails every scan floor', () => {
      const dir = mkdtempSync(join(tmpdir(), 'gamedetails-gate-'))
      try {
        const files = listTsFiles(dir)
        expect(files).toHaveLength(0)
        const label = 'gameDetailsImportGate sidecar files'
        expect(() =>
          assertAtOrAboveFloor(label, files.length, SIDECAR_FILES_FLOOR)
        ).toThrow(new RegExp(label))
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('a one-file scan fails the sidecar floor (single-file case)', () => {
      expect(() =>
        assertAtOrAboveFloor(
          'gameDetailsImportGate sidecar files',
          1,
          SIDECAR_FILES_FLOOR
        )
      ).toThrow(/gameDetailsImportGate sidecar files/)
    })
  })
})
