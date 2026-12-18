/**
 * 66.4-20 NOTE: `sidecar/pathShim.ts` and `constants/paths.ts` are deleted; every `pathShim` mention
 * below is history. Paths now come from `process/appPaths` (pure derivation from explicit roots),
 * so the `pathShim` mock kit is gone, Block A pins the derivation instead, and Block B no longer
 * requires a `pathShim` mock (it requires that none is left behind).
 *
 * Containment proof + declared-list gate for the sidecar's `pathShim` mock kit
 * (Phase 34.2 gap cycle 2, plan 34.2-18 --
 * closes verification gap #3 / CR-03 / WR-01, REQ-34.2-07/-14).
 *
 * **Block A** is the platform-conditional evidence the plan's own objective
 * demands: `sidecarRejectionGuard.test.ts`'s CR-03 gap was "confirmed green
 * on macOS. A green local run is therefore NOT evidence of a fix." The four
 * in-scope suites' own tests are ALL run on this developer's real macOS
 * host, where `pathShim.ts`'s real `resolveAppDataDir()` and
 * (until 84-07) the TS log path's real `getBaseLogPath()` take their `darwin` branch
 * unconditionally -- which reads ONLY `homedir()`, never
 * `env.APPDATA`/`env.XDG_CONFIG_HOME`/`env.XDG_STATE_HOME`/
 * `env.LOCALAPPDATA`. That means simply exporting those four env vars on
 * this host, by itself, exercises nothing: the real darwin resolvers would
 * never consult them regardless of whether any mock is in effect. To make
 * the Windows/Linux code paths genuinely observable here, this suite ALSO
 * forces `process.platform` to `'linux'` for its own duration (mirroring
 * this repo's own established `overrideProcessPlatform` precedent,
 * `src/backend/__tests__/constants.test.ts`) -- restored in `afterAll`. With
 * both the hostile env vars AND the forced non-darwin platform in place,
 * Block A proves the `pathShim` mocks below (the
 * SAME shape as the in-scope suites') still resolve every path inside
 * `os.tmpdir()`, because those mocks ignore `platform` and `env` entirely --
 * a property a bare `os.homedir()` mock does NOT have.
 *
 * BLOCK A DOES NOT DEPEND ON THIS FILE'S OWN `os` MOCK, and never did
 * (audited by quick task 260905-jg4, 2026-09-05, when the shadowing rule in
 * `jest.setupContainment.ts` raised the question of whether Block A was
 * exercising a factory that is never installed). Both of Block A's assertions
 * were RED-PROOFed against the `../pathShim` and TS-log-path mocks
 * only -- see the RED-PROOF note at the foot of Block A (the log-path half was retired in 84-07
 * with the module). The sentence above is the same finding stated from the other
 * side: what Block A proves is precisely the property the `os` mock lacks, so
 * no re-pointing of Block A's assertions was required. What WAS wrong is the
 * comment above this file's own `jest.mock('os', ...)` below, which described
 * it as redirecting `homedir()`; it is corrected in place.
 *
 * **Block B** is a declared-list (not derived) source gate over the four
 * in-scope suites' own text, proving each still carries all four elements
 * of the containment kit, matched against COMMENT-STRIPPED source (mirrors
 * `gameDetailsImportGate.test.ts`'s own `stripComments` convention) --
 * required because every one of these four files' own explanatory prose
 * necessarily names the exact patterns under test and would otherwise
 * self-satisfy the gate trivially.
 *
 * Hardened in gap-cycle-3 plan 34.2-23 (WR-01/WR-04/WR-07): the
 * "no longer claims NO FILESYSTEM WRITES" gate below now matches RAW source
 * rather than `stripComments` output (the claim can only ever appear on a
 * `*`-prefixed docblock line, which `stripComments` always removes -- see
 * the WR-01 self-test immediately below that gate); the
 * `backend/constants/environment` mock's comment now states plainly that it
 * is LOAD-BEARING for RED-PROOF-2 rather than "included for parity"; and
 * Block A's `process.platform`/env-var mutations are applied and restored
 * inside each test body that needs them (via `withAdversarialPlatformAndEnv`),
 * never left outstanding in a `beforeAll`/`afterAll` pair that could leak
 * into a later test file sharing the same Jest worker.
 *
 * **Block C** (plan 34.2-23, WR-08) and **Block D** (plan 34.2-23, T-34.2-84)
 * close the gap the paragraph above used to describe. Containment for this
 * whole directory is now STRUCTURAL: `src/backend/jest.setupContainment.ts`,
 * registered once via `src/backend/jest.config.js`'s `setupFiles` entry
 * (plan 34.2-19), redirects `os.homedir()` and the HOME/USERPROFILE/APPDATA/
 * LOCALAPPDATA/XDG_* environment variables for every backend test file
 * before that file's own imports run -- so a suite added tomorrow with zero
 * containment code of its own is contained by construction, with no
 * per-suite opt-in required. `IN_SCOPE_SUITES`' hand-maintained kit (Block
 * A/B) is retained as DEFENCE IN DEPTH on top of that structural floor, not
 * as the sole containment mechanism. Block C is a `readdirSync`-derived
 * set-equality tripwire proving every `*.test.ts` file actually present in
 * this directory is classified by exactly one of the two declared lists
 * below (`IN_SCOPE_SUITES` or `STRUCTURALLY_CONTAINED_SUITES`) -- replacing
 * the prior 11-suite accepted-debt list this file used to declare, which
 * plan 34.2-19 closed structurally and which had therefore become a false
 * statement about the tree. Block D reads
 * `jest.config.js` and `jest.setupContainment.ts` directly and asserts the
 * structural mechanism itself is still wired up, so its removal is caught
 * here as a third independent failure site (alongside
 * `structuralContainment.test.ts` and `bootstrap.test.ts`'s own tripwire).
 *
 * Every gate in this file carries a self-test proving that gate can fail --
 * `stripComments`' own self-test (pre-existing), the WR-01 anti-claim
 * self-test, the Block C tripwire self-test, and the Block D structural-gate
 * self-test.
 */

import { existsSync, readdirSync, readFileSync } from 'fs'
import { join, relative, resolve, isAbsolute } from 'path'
import { tmpdir } from 'os'
import {
  stripSourceComments as stripComments,
  stripTrailingLineCommentTs
} from 'backend/testUtils/stripSourceComments'

// ── WR-02 (gap cycle 4): ONE root, minted atomically ───────────────────────
// `mkdtempSync` — atomic (no TOCTOU), mode 0700, unpredictable suffix —
// replacing `join(tmpdir(), 'gamelib-testcontainment-test-home-' +
// process.pid)`, a predictable path created implicitly by `mkdir(recursive)`
// with default permissions. On a shared, world-writable Linux CI `/tmp`
// another uid could pre-create it as a symlink and receive an arbitrary-path
// write as the CI user. Same remedy cycle 3's WR-07 applied to
// `jest.setupContainment.ts`; this file and the since-deleted `loggerFlows.test.ts`
// were the two that still carried the old pattern.
//
// `mock`-prefixed and declared before the factories that read it: ts-jest's
// hoist transform only lets a `jest.mock()` factory reference an out-of-scope
// identifier when that identifier is `mock`-prefixed (same convention as
// the retired call-site guard suite's `mockScratchDir`). All three factories below
// now read ONE value; the path used to be re-derived as a literal in each.
const mockTmpRoot = jest
  .requireActual<typeof import('fs')>('fs')
  .mkdtempSync(
    jest
      .requireActual<typeof import('path')>('path')
      .join(
        jest.requireActual<typeof import('os')>('os').tmpdir(),
        'gamelib-testcontainment-'
      )
  )

// ── os — INERT, and retained deliberately (mirrors the four in-scope suites'
// own kit, which is equally inert). This factory is SHADOWED by
// `src/backend/jest.setupContainment.ts`, which registers from the backend
// project's `setupFiles` and therefore wins on both the `'os'` and `'node:os'`
// specifiers -- see that module's SHADOWING section. `homedir()` IS redirected
// under test, just to setupContainment's root rather than `mockTmpRoot`. The
// declaration stays as defence in depth: it becomes effective again if the
// `setupFiles` entry is ever removed. Block A does not rely on it either way
// (see the module docstring), and Block B does not gate on it. ─────────────
jest.mock('os', () => {
  const actual = jest.requireActual('os')
  return {
    ...actual,
    homedir: () => mockTmpRoot
  }
})

// ── electron / electron-store — constants/paths.ts imports `app` from
// 'electron' at module scope; route Jest's own module resolution at the
// REAL sidecar shims (mirrors the four in-scope suites' own kit) ───────────
// Comment-stripping now delegates to the shared
// `backend/testUtils/stripSourceComments` util (strips block comments first,
// then the line-prefix filter), imported above as `stripComments`.

describe('Block A: env-simulating containment proof (34.2 gap cycle 2, plan 34.2-18, REQ-34.2-07/-14)', () => {
  const ENV_KEYS = [
    'APPDATA',
    'XDG_CONFIG_HOME',
    'XDG_STATE_HOME',
    'LOCALAPPDATA'
  ] as const
  type EnvKey = (typeof ENV_KEYS)[number]

  /**
   * Deterministic sentinel path for `key` -- absolute, guaranteed-not-to-
   * exist, OUTSIDE `os.tmpdir()` (a sentinel INSIDE tmpdir would make every
   * assertion below vacuous, since an uncontained resolution would still
   * land inside tmpdir and pass). A pure function of `process.pid`, so the
   * precondition tests below can check the sentinel shape without actually
   * mutating `process.env`.
   */
  function computeSentinelPath(key: EnvKey): string {
    return `/gamelib-containment-sentinel-${process.pid}-${key}`
  }

  /**
   * WR-07: sets `process.platform` to `'linux'` and all four `ENV_KEYS` to
   * their sentinel paths, runs `run`, then restores BOTH inside this same
   * function's own `finally` -- never deferred to `afterAll`. Jest reuses a
   * worker process across every test FILE in a run (not just within this
   * describe block); a `beforeAll`/`afterAll`-scoped mutation left
   * outstanding by a force exit silently leaks a fake `'linux'` platform and
   * four bogus path roots into every later suite sharing that worker -- the
   * exact pattern this repo's `tests-clobbering-real-steam-store` lesson
   * (commit `92c29a5e`) already flagged as unsafe.
   *
   * `process.platform` is restored via `Object.defineProperty` inside this
   * function's own `finally`, NOT `jest.replaceProperty` (this project pins
   * `jest@^29.7.0`, confirmed via `npx jest --version`, and
   * `jest.replaceProperty` has been available since Jest 29.4 -- it was
   * tried first here and empirically rejected, not overlooked). On this
   * project's Node version, `process.platform`'s own descriptor is
   * `{ value: 'darwin', writable: false, configurable: true }`
   * (`Object.getOwnPropertyDescriptor(process, 'platform')`):
   * `jest.replaceProperty`'s replacement succeeds, but its `.restore()`
   * internally performs a plain `object[key] = originalValue` assignment
   * (`node_modules/jest-mock/build/index.js`), which throws
   * `TypeError: Cannot assign to read only property 'platform' of object
   * '#<process>'` against a `writable: false` descriptor -- reproduced
   * directly: the whole test FILE failed to run with that error the first
   * time this mechanism was used. `Object.defineProperty` does not have this
   * problem because it redefines the property (value AND its writability)
   * rather than assigning through it, exactly as the pre-plan-34.2-23 version
   * of this file already did -- only the SCOPE moved (per-test via this
   * helper's `finally`, not a suite-wide `beforeAll`/`afterAll` pair). The
   * four env vars are restored via plain assignment/`delete`, which is safe
   * for `process.env` (a Proxy with fully mutable string properties, not a
   * fixed-descriptor native binding like `process.platform`).
   */
  function withAdversarialPlatformAndEnv<T>(
    run: (sentinelPaths: Record<EnvKey, string>) => T
  ): T {
    const sentinelPaths = {} as Record<EnvKey, string>
    const originalEnv: Partial<Record<EnvKey, string>> = {}
    for (const key of ENV_KEYS) {
      originalEnv[key] = process.env[key]
      sentinelPaths[key] = computeSentinelPath(key)
      process.env[key] = sentinelPaths[key]
    }

    // RED PROPERTY (see module docstring): force the non-darwin resolution
    // branch the real resolveAppDataDir() would take on Windows/Linux. Without
    // this, on THIS macOS host, the real resolver's darwin branch never consults any of
    // the four env vars above -- the sentinel values alone would exercise
    // nothing, and removing either mock below would NOT fail here. Mirrors
    // `overrideProcessPlatform` in `src/backend/__tests__/constants.test.ts`.
    const originalPlatform = process.platform
    Object.defineProperty(process, 'platform', {
      value: 'linux',
      configurable: true
    })

    try {
      return run(sentinelPaths)
    } finally {
      Object.defineProperty(process, 'platform', {
        value: originalPlatform,
        configurable: true
      })
      for (const key of ENV_KEYS) {
        if (originalEnv[key] === undefined) {
          delete process.env[key]
        } else {
          process.env[key] = originalEnv[key]
        }
      }
    }
  }

  it('precondition: none of the four sentinel paths pre-exist on disk', () => {
    for (const key of ENV_KEYS) {
      expect(existsSync(computeSentinelPath(key))).toBe(false)
    }
  })

  it('precondition: every sentinel path is OUTSIDE os.tmpdir()', () => {
    const tmpRoot = resolve(tmpdir())
    for (const key of ENV_KEYS) {
      const rel = relative(tmpRoot, resolve(computeSentinelPath(key)))
      expect(rel.startsWith('..') || isAbsolute(rel)).toBe(true)
    }
  })

  it('REQ-34.2-07/-14: AppPaths derived from a contained root stay inside os.tmpdir() under hostile platform and env (derivePaths reads neither)', () => {
    withAdversarialPlatformAndEnv(() => {
      // The retired pathShim mock ignored platform and env; the pure derivation does the same by
      // construction: it takes explicit roots and reads nothing ambient.
      /* eslint-disable @typescript-eslint/no-require-imports */
      const { derivePaths } =
        require('../../process/appPaths') as typeof import('../../process/appPaths')
      /* eslint-enable @typescript-eslint/no-require-imports */
      const paths = derivePaths({
        appData: mockTmpRoot,
        configRoot: mockTmpRoot,
        home: mockTmpRoot,
        userHome: mockTmpRoot,
        flatpakHome: mockTmpRoot,
        appRoot: mockTmpRoot,
        assetDir: 'public',
        arch: process.arch,
        tempDir: tmpdir()
      })

      const tmpRoot = resolve(tmpdir())
      for (const candidate of [
        paths.appFolder,
        paths.userData,
        paths.fixesPath
      ]) {
        const rel = relative(tmpRoot, resolve(candidate))
        expect(rel.startsWith('..')).toBe(false)
        expect(isAbsolute(rel)).toBe(false)
      }
    })
  })

  it('REQ-34.2-07/-14 control: the env-reading resolver DOES escape os.tmpdir() under the same hostile conditions, so the test above is not vacuous', () => {
    withAdversarialPlatformAndEnv((sentinelPaths) => {
      /* eslint-disable @typescript-eslint/no-require-imports */
      const { resolveAppDataDir } =
        require('../../process/appPaths') as typeof import('../../process/appPaths')
      /* eslint-enable @typescript-eslint/no-require-imports */
      expect(
        resolveAppDataDir(process.platform, process.env, mockTmpRoot)
      ).toBe(sentinelPaths.XDG_CONFIG_HOME)
    })
  })

  it('WR-07: process.platform and all four env vars are restored to their pre-test originals within the same test body that changed them, not deferred to a hook', () => {
    const originalPlatform = process.platform
    const originalEnv = {} as Partial<Record<EnvKey, string>>
    for (const key of ENV_KEYS) {
      originalEnv[key] = process.env[key]
    }

    withAdversarialPlatformAndEnv((sentinelPaths) => {
      expect(process.platform).toBe('linux')
      for (const key of ENV_KEYS) {
        expect(process.env[key]).toBe(sentinelPaths[key])
      }
    })

    // If this ran in a beforeAll/afterAll pair, the restoration wouldn't be
    // observable synchronously here -- it would only happen once the WHOLE
    // describe block finished. Asserting it immediately, in the very next
    // statement after the adversarial call returns, is what proves
    // restoration happens inside this test's own control flow, not a hook.
    expect(process.platform).toBe(originalPlatform)
    for (const key of ENV_KEYS) {
      expect(process.env[key]).toBe(originalEnv[key])
    }
  })

  // RED-PROOF (recorded verbatim in 34.2-18-SUMMARY.md; the pathShim mock it names is gone since
  // 66.4-20): commenting out the
  // `jest.mock('../pathShim', ...)` block above makes the first assertion
  // test fail on THIS macOS host (appFolder/userDataPath/fixesPath resolve
  // to a path under the `XDG_CONFIG_HOME` sentinel instead), because
  // `withAdversarialPlatformAndEnv` has already forced `process.platform` to
  // `'linux'` for the duration of that test. Restored immediately
  // afterwards, `git diff` confirmed clean.
  //
  // RED-PROOF 2 (a `backend/logger` path mock plus a `backend/constants/environment` pin) was retired
  // in 84-07: the TS process computes and writes no log path, so that element had no subject.
})

// ── Block B: declared-list source gate ──────────────────────────────────────

/**
 * The suites this gate holds to the containment kit (the `pathShim` retirement; the TS log-path
 * mock and tripwire elements were retired in 84-07). DECLARED, not derived (this
 * repo's own D-13 precedent, `gameDetailsImportGate.test.ts`) -- a
 * `readdirSync`-derived list would silently shrink to fit whatever exists,
 * defeating the anti-vacuity purpose of pinning an exact count below.
 *
 * As of plan 34.2-23, this per-suite kit is DEFENCE IN DEPTH layered on top
 * of the structural containment `src/backend/jest.setupContainment.ts`
 * provides to the whole backend project (plan 34.2-19) -- it is no longer
 * the sole containment mechanism for these four files, only the most
 * heavily-proven one.
 */
//
// Phase 84 Plan 06 (2026-11-21): 4 -> 3. `loggerFlows.test.ts` is deleted -- the logger channels it
// covered are served by the Rust native router, and every case it held moved to the native tests
// in `src-tauri/src/log_upload.rs` / `log_dispatch.rs` or to the gamelib-log golden. Block B then
// gates three suites and Block C has no phantom entry.
const IN_SCOPE_SUITES = [
  'gameDetailsFlows.test.ts',
  'enrichmentFlows.test.ts',
  'sidecarRejectionGuard.test.ts'
]

/**
 * Every OTHER `*.test.ts` suite in this directory (plan 34.2-23, gap cycle 3
 * -- replaces the prior accepted-debt list this file used to declare, which
 * named an 11-suite containment HOLE that plan 34.2-19 closed structurally;
 * keeping that declaration would have been the same
 * over-claim-by-stale-declaration failure this phase was cited for three
 * verification rounds running).
 *
 * Membership here carries NO obligation beyond being consciously classified
 * -- these suites rely on the `setupFiles` entry in
 * `src/backend/jest.config.js` (`jest.setupContainment.ts`) alone, with no
 * per-suite mock kit of their own, and that is SAFE precisely because
 * containment is now structural: registered once, before any suite's own
 * imports run, for the whole backend project, rather than something each
 * suite author must remember to opt into.
 *
 * `testContainment.test.ts` (this file) classifies ITSELF here: it is just
 * another backend suite that benefits from structural containment like any
 * other, and excluding it would leave the Block C tripwire below with a
 * permanent one-file blind spot.
 *
 * `structuralContainment.test.ts`'s membership was INACCURATE from 2026-07-26
 * to 2026-08-23 (WR-05, gap cycle 4): plan 34.2-25 gave it a top-level import
 * of `backend/jest.setupContainment`, so it carried that module's two
 * `jest.mock` registrations in its own graph and no longer relied on
 * `setupFiles` alone. The import is gone and the classification is accurate
 * again — and it no longer depends on anyone noticing: that file's own
 * "WR-05" describe block walks its static import graph and fails if any file
 * in it registers a mock, so this entry cannot rot the same way twice.
 *
 * The directory holds 28 `*.test.ts` files as of Phase 34.3 Plan 06 (27
 * before this plan added `clipboardFlows.test.ts`; 26 before plan 34.3-01
 * added `shellFilesFlows.test.ts`; 25 before gap cycle 4 plan 34.2-26 added
 * the call-site guard suite (retired in Phase 84 plan 03), itself classified here rather than left as
 * the deliberately-open Block C failure that plan left as live evidence the
 * tripwire fires); 4 are `IN_SCOPE_SUITES` and the 24 below account for the
 * rest (counts recomputed from `readdirSync` by this plan, not carried
 * forward by hand -- see Block C's own anti-vacuity test, which asserts
 * every name declared here still exists on disk).
 *
 * The call-site guard suite (plan 34.2-26) was classified here as structurally contained and
 * was RETIRED by Phase 84 plan 03: it guarded CR-01 (a rejecting general-writer promise escaping the
 * renderer log listener) through a real ENOTDIR write failure and a source shape keyed on the old
 * general writer binding. Once the general log is the forwarder, `logErrorSettled` cannot reject, so
 * that subject is gone; its Contract C (a promise-returning `logErrorSettled`) lives in
 * `logger/__tests__/forwarder.test.ts`. The entry is removed so Block C's set-equality does not fail
 * on a phantom name.
 *
 * `clipboardFlows.test.ts` (Phase 34.3 Plan 06) is classified as
 * structurally contained: it uses the identical `os`/`electron`/
 * `electron-store` mock kit already classified here for
 * `appShellFlows.test.ts`/`shellFilesFlows.test.ts`, calling
 * `registerClipboardFlows()` directly rather than booting the full sidecar
 * via `../bootstrap`'s `init()`. Phase 98 plan 98-01 (2026-12-18) deleted it with
 * `clipboardFlowRegistration.ts`: both clipboard channels are native `app-shell` channels now.
 *
 * `humbleFlows.test.ts` (Phase 34.4 Plan 04) is classified as structurally
 * contained: it uses the identical `electron`/`electron-store` mock kit
 * already classified here for `steamAuthFlows.test.ts`, driving the real
 * sidecar via `../bootstrap`'s `init()`.
 *
 * `netStub.test.ts` (Phase 34.4 Plan 06, D-06) is classified as structurally
 * contained: it uses the identical `os`/`electron`/`electron-store` mock kit
 * already classified here for `dialogStub.test.ts`/`lifecycleStub.test.ts`,
 * additionally mocking `backend/logger` (avoids a real log write from one
 * code path it deliberately exercises) -- no new containment surface. A
 * `readdirSync` recount at this plan's execution time (not carried forward
 * by hand, correcting the stale "28" figure above by one -- `humbleFlows.test.ts`
 * had already raised it to 29 without this comment being updated) puts the
 * directory at 30 `*.test.ts` files: 4 `IN_SCOPE_SUITES` + 26 below.
 *
 * `humbleLoginFlows.test.ts` (Phase 34.4.1 Plan 02) is classified as
 * structurally contained: it uses the identical `electron`/`electron-store`
 * mock kit already classified here for `humbleFlows.test.ts`/
 * `clipboardFlows.test.ts`, calling `registerHumbleLoginFlows()` directly
 * (mirroring `clipboardFlows.test.ts`'s style) rather than booting the full
 * sidecar via `../bootstrap`'s `init()` -- its own frame-shape describe block
 * drives the real `sidecarRpc` transport via the lighter-weight
 * `startRpcServer()`, which shares the same underlying stream-binding
 * containment guarantees as `init()`. No new containment surface.
 *
 * `storeEmbedFlows.test.ts` and `storeEmbedWireContract.test.ts` (Phase 40 Plan 05 and 11) were deleted by 98-07 with the store-embed
 * registration they tested (the ten channels are answered by Rust; the goldens in `src-tauri/crates/gamelib-app/tests/fixtures/golden/store_embed/`
 * and the `store_embed_native.rs` wire-contract tests hold what they held); they are no longer classified below.
 *
 * `engineStateWiring.test.ts` (Phase 66.3 Plan 12) was deleted by 87-56c with the 'engine-state' boot step
 * it tested (the engine state is Rust's); it is no longer classified below.
 *
 * `configBootOrder.test.ts` (Phase 66.3 Plan 04) is structurally contained: it reads bootstrap.ts as
 * text to pin the 'config' boot step order, boots nothing and spawns nothing.
 *
 * `appShellState.test.ts` (Phase 66.4 Plan 16) is structurally contained: it exercises
 * `createAppShellState()` instances, with no path
 * module, `homedir()`, filesystem or child process.
 *
 * `engineWineResolvers.test.ts` (Phase 87 Plan 34) is structurally contained: it drives the scheduled
 * resolvers over a fake `requestRustInvoke` and an in-memory `createIpcRegistry()`, and reaches no path
 * module, `homedir()`, filesystem or child process.
 *
 * `shortcutsResolvers.test.ts` (Phase 94 Plans 11 and 22) is structurally contained: it drives the scheduled
 * shortcut resolvers over fake library managers and a fake `requestRustInvoke` and an in-memory
 * `createIpcRegistry()`, and reaches no `homedir()` or child process. It also drives one RPC frame through the real
 * `startRpcServer` loop over in-memory streams and reads the shell source as text. Its one filesystem read is the GOG
 * lazy-icon check (`existsSync` of `goggame-<id>.ico` and `support/icon.png` under an install path), driven over
 * a path that does not exist and over a temp directory it creates and removes under `os.tmpdir()`; it writes
 * nothing outside that directory.
 *
 * `ipcRegistry.test.ts` (Phase 66.3 Plan 03) is structurally contained: it exercises
 * `createIpcRegistry()` instances with in-memory handlers, and reaches no path module, `homedir()`,
 * filesystem or child process.
 */
const STRUCTURALLY_CONTAINED_SUITES = [
  'appFolderStep.test.ts',
  'appRootResolution.test.ts',
  'appShellFlows.test.ts',
  'appShellImportGate.test.ts',
  'appShellState.test.ts',
  'bootSourceShape.test.ts',
  'bootstrap.steamcm.test.ts',
  'bootstrap.test.ts',
  'bootstrapUserReconcile.test.ts',
  'bootstrapWirings.test.ts',
  // 98.1-10: drives the two runs-for-me handlers over the real store in a `createFakeHomeProfile()` profile per case (every path under
  // it); its one write outside is the golden family under `src-tauri/.../golden/compat/`, only with GAMELIB_WRITE_COMPAT_GOLDEN=1.
  'compatMarksOracle.test.ts',
  'configBootOrder.test.ts',
  'devSecretVault.test.ts',
  'dismissedSignInNoticesSetting.test.ts',
  'downloadQueueFlows.test.ts',
  'electronReachLedger.test.ts',
  'electronUntouched.test.ts',
  'engineTempSweepBootWire.test.ts',
  'engineWineResolvers.test.ts',
  'eosOverlayFlows.test.ts',
  'externalDynamicImportGate.test.ts',
  'flowRegistrationCensus.test.ts',
  'focusRowFirstLaunchHydration.test.ts',
  'gameDetailsImportGate.test.ts',
  'gamelibNamespaceLoad.test.ts',
  'gogPresenceBootWire.test.ts',
  // 94-29: humbleFlows.test.ts and humbleLoginFlows.test.ts are deleted with the two Humble registrations (every Humble
  // renderer channel is native).
  // 94-30: humbleSecretStore.test.ts is deleted with the sidecar's Humble secret store (the secret is Rust's, D-18).
  'importGameEngine.test.ts',
  'installFlows.test.ts',
  // 91.2-14: installedJsonWatcher.test.ts is deleted with installedJsonWatcher.ts (Rust's legendary_watch is the only
  // installed.json watcher); the paragraph on it above is the history of its classification.
  'invokeReturnValueSweep.test.ts',
  'ipcDomainCensus.test.ts',
  'ipcRegistry.test.ts',
  'ipcSchemaCoverage.test.ts',
  'ipcValidation.test.ts',
  'isPackagedSidecar.test.ts',
  'keyringTokenStore.test.ts',
  'knownFolders.test.ts',
  'legacyZoomDataCleanup.test.ts',
  'nativeChannelOwnership.test.ts',
  'nativeImageShim.test.ts',
  'oauthLoginCapture.test.ts',
  'onlineMonitorWiring.test.ts',
  'openPolicy.test.ts',
  'outboundHttpRegistry.test.ts',
  'outputStreamBinding.test.ts',
  'pathsBootOrder.test.ts',
  'phase70PassthroughCensus.test.ts',
  'playtimeLockBootClear.test.ts',
  'playtimeQueueBootDrain.test.ts',
  'rendererAllowList.test.ts',
  'rendererPathGuard.test.ts',
  'resolveAppPaths.test.ts',
  'rosettaBootWiring.test.ts',
  'rosettaPlatformGate.test.ts',
  'runnerMiscFlows.test.ts',
  'registrationOncePerBoot.test.ts',
  'runnerSliceRegistration.test.ts',
  'rustInvokeChannel.test.ts',
  'rustInvokeSchemas.test.ts',
  'seamBranchParity.test.ts',
  'sendChannelObservable.test.ts',
  'shellFilesFlows.test.ts',
  'shortcutsResolvers.test.ts',
  'sidecarRpcFraming.test.ts',
  'sidecarStdoutFramesOnly.test.ts',
  'signInProbeBootWire.test.ts',
  'skeletonFlows.test.ts',
  'steamAuthFlows.test.ts',
  'steamFlows.test.ts',
  'steamFocusRefreshWire.test.ts',
  'steamNativeInstallDefault.test.ts',
  'stdinEofRelease.test.ts',
  'storeLayer.test.ts',
  'structuralContainment.test.ts',
  'testContainment.test.ts',
  'wakeLock.test.ts'
]

describe('Block B: declared-list source gate over the in-scope suites (34.2 gap cycle 2, plan 34.2-18; three since 84-06)', () => {
  it('anti-vacuity: the declared in-scope list has exactly 3 entries and every file exists', () => {
    expect(IN_SCOPE_SUITES).toHaveLength(3)
    for (const name of IN_SCOPE_SUITES) {
      const filePath = join(__dirname, name)
      expect(existsSync(filePath)).toBe(true)
    }
  })

  it.each(IN_SCOPE_SUITES)(
    'anti-vacuity: comment-stripping %s materially shortens its source and leaves it non-empty',
    (name) => {
      const raw = readFileSync(join(__dirname, name), 'utf-8')
      const stripped = stripComments(raw)
      expect(stripped.length).toBeGreaterThan(0)
      expect(stripped.length).toBeLessThan(raw.length)
    }
  )

  it.each(IN_SCOPE_SUITES)(
    'REQ-34.2-07/-14: %s leaves no reference to the retired pathShim module, matched on comment-stripped source (66.4-20)',
    (name) => {
      const stripped = stripComments(
        readFileSync(join(__dirname, name), 'utf-8')
      )
      expect(stripped).not.toMatch(/pathShim/)
    }
  )

  // 84-07 (2026-11-21): the two per-suite gates that required a `backend/logger/paths` jest.mock and a
  // `getLogFilePath({})` tripwire in every in-scope suite are retired. The module no longer exists, the TS
  // process computes and writes no log path, and `loggerPortComplete.test.ts` forbids file writes in the
  // TS logger and the `getLogFilePath` identifier anywhere in non-test source.

  // WR-01: this anti-claim gate matches RAW source, unlike the
  // pattern gates above (pathShim, which correctly stays on `stripComments`
  // output). The claim this gate hunts for can ONLY ever be written on a
  // `*`-prefixed docblock line (see the WR-01 self-test immediately below) --
  // `stripComments` drops every such line before matching, so running this
  // gate against stripped source made it permanently vacuous (the gap-cycle-2
  // verification finding this closes). This file (`testContainment.test.ts`)
  // is not itself one of `IN_SCOPE_SUITES`, so there is no self-satisfaction
  // risk here the way there is for the pattern gates above --
  // do not "restore consistency" by moving this gate back onto stripped
  // source.
  it.each(IN_SCOPE_SUITES)(
    'REQ-34.2-07/-14: %s no longer claims "NO FILESYSTEM WRITES", matched on RAW source (WR-01)',
    (name) => {
      const raw = readFileSync(join(__dirname, name), 'utf-8')
      expect(raw.toUpperCase()).not.toContain('NO FILESYSTEM WRITES')
    }
  )

  // WR-01 gate self-test (mirrors gameDetailsImportGate.test.ts's own Gate-2
  // self-test convention): proves the OLD (stripped-source) gate could NEVER
  // fail. A synthetic source whose only occurrence of the claim sits on a
  // `*`-prefixed docblock line IS detected by the raw matcher above, but is
  // NOT detected once the same source is run through `stripComments` -- this
  // is the executable record of why the prior gate was vacuous.
  it('WR-01 gate self-test: the raw matcher detects a docblock-only "NO FILESYSTEM WRITES" claim that stripComments would hide', () => {
    const synthetic = [
      '/**',
      ' * NO FILESYSTEM WRITES occur in this suite.',
      ' */',
      "import { readFileSync } from 'fs'"
    ].join('\n')

    expect(synthetic.toUpperCase()).toContain('NO FILESYSTEM WRITES')
    expect(stripComments(synthetic).toUpperCase()).not.toContain(
      'NO FILESYSTEM WRITES'
    )
  })

  // Gate self-test (mirrors gameDetailsImportGate.test.ts's own Gate 2
  // self-test): stripComments must remove a comment-only line naming a
  // forbidden pattern before matching, proving the stripper itself works
  // rather than merely asserting a raw grep would pass.
  it('gate self-test: stripComments removes a comment-only pathShim mention before matching, and a live one is still caught', () => {
    const source = [
      "// this comment intentionally says: jest.mock('../pathShim', () => {})",
      "import { readFileSync } from 'fs'"
    ].join('\n')
    expect(stripComments(source)).not.toMatch(/pathShim/)
    expect(stripComments("jest.mock('../pathShim', () => ({}))\n")).toMatch(
      /pathShim/
    )
  })
})

// RED-PROOF (recorded verbatim in 34.2-18-SUMMARY.md): temporarily renaming
// `loggerFlows.test.ts`'s own `jest.mock('../pathShim', ...)` call (backed
// up first, restored immediately afterwards, `git diff` confirmed clean)
// made exactly one Block B test fail -- the pathShim-mock-presence check
// for `loggerFlows.test.ts` -- proving Block B is not vacuous. (That suite was deleted in Phase 84
// plan 84-06; the same per-suite presence checks still run for the three remaining suites.)

// ── Block C: derived readdirSync tripwire over the whole directory
// (plan 34.2-23, WR-08, T-34.2-83) ──────────────────────────────────────────

/** Every `*.test.ts` file actually present in this directory, sorted. */
function listActualTestSuites(): string[] {
  return readdirSync(__dirname)
    .filter((name) => name.endsWith('.test.ts'))
    .sort()
}

/**
 * Set-EQUALITY (not merely "no unclassified file") between `actualFiles`
 * and the union of the two declared lists above -- so this catches BOTH an
 * unclassified new suite (T-34.2-83) AND a phantom entry left behind after a
 * suite is renamed or deleted. Factored into its own function so the gate
 * below and its self-test exercise the SAME comparison code path -- a
 * self-test that reimplements the comparison would prove nothing about the
 * gate it claims to test.
 */
function diffSuiteClassification(
  actualFiles: string[],
  declaredNames: string[]
): { unclassified: string[]; phantom: string[] } {
  const actualSet = new Set(actualFiles)
  const declaredSet = new Set(declaredNames)
  const unclassified = actualFiles
    .filter((name) => !declaredSet.has(name))
    .sort()
  const phantom = declaredNames.filter((name) => !actualSet.has(name)).sort()
  return { unclassified, phantom }
}

describe('Block C: derived readdirSync tripwire over the whole directory (plan 34.2-23, WR-08)', () => {
  it('anti-vacuity: the derived directory listing has more than 20 entries and every classified name exists on disk', () => {
    const actualFiles = listActualTestSuites()
    expect(actualFiles.length).toBeGreaterThan(20)

    for (const name of [...IN_SCOPE_SUITES, ...STRUCTURALLY_CONTAINED_SUITES]) {
      expect(existsSync(join(__dirname, name))).toBe(true)
    }
  })

  it('T-34.2-83: every *.test.ts file in this directory is classified by exactly one of the two declared lists (set equality)', () => {
    const actualFiles = listActualTestSuites()
    const declared = [...IN_SCOPE_SUITES, ...STRUCTURALLY_CONTAINED_SUITES]
    const { unclassified, phantom } = diffSuiteClassification(
      actualFiles,
      declared
    )
    expect({ unclassified, phantom }).toEqual({
      unclassified: [],
      phantom: []
    })
  })

  // WR-05: both self-tests below use fully synthetic, LITERAL input arrays
  // -- neither calls listActualTestSuites(). Before this plan, both self-
  // tests derived their "actual files" input from the live directory
  // listing (listActualTestSuites() plus/minus one synthetic name), which
  // coupled them to the exact state the real gate above is itself
  // comparing. The moment the real gate's own set-equality check failed
  // (e.g. an unclassified suite added and not yet registered), BOTH
  // self-tests failed too, because listActualTestSuites() returned a
  // right-hand set the self-tests' own hardcoded expectations no longer
  // matched. Reproduced live during this plan's own arrival state (see
  // 34.2-29-SUMMARY.md): dropping the call-site guard suite unclassified
  // produced 3 failures, not 1 -- the two self-tests below failed WITH
  // misleading `expected ['zzSyntheticUnclassifiedSuite.test.ts']` /
  // `expected []` messages that named the WRONG file and actively misdirect
  // whoever is diagnosing the real failure, rather than surfacing the one
  // genuinely unclassified suite. Both self-tests still call
  // diffSuiteClassification -- the SAME function the real gate above calls
  // -- so they prove the gate's own comparison logic, not a
  // reimplementation of it; they just no longer borrow their INPUT from the
  // state under test.
  it('tripwire self-test: an unclassified synthetic file name is reported by diffSuiteClassification', () => {
    const actualFiles = ['a.test.ts', 'b.test.ts', 'zzSynthetic.test.ts']
    const declared = ['a.test.ts', 'b.test.ts']

    const { unclassified, phantom } = diffSuiteClassification(
      actualFiles,
      declared
    )
    expect(unclassified).toEqual(['zzSynthetic.test.ts'])
    expect(phantom).toEqual([])
  })

  // Tripwire self-test (phantom direction): proves the same function also
  // catches a declared name naming a file that no longer exists.
  it('tripwire self-test: a phantom declared name naming a nonexistent file is reported by diffSuiteClassification', () => {
    const actualFiles = ['a.test.ts', 'b.test.ts']
    const declared = ['a.test.ts', 'b.test.ts', 'zzPhantom.test.ts']

    const { unclassified, phantom } = diffSuiteClassification(
      actualFiles,
      declared
    )
    expect(unclassified).toEqual([])
    expect(phantom).toEqual(['zzPhantom.test.ts'])
  })
})

// TRIPWIRE RED PROOF (recorded verbatim in 34.2-23-SUMMARY.md): a real
// placeholder file, `zzTripwireProbe.test.ts`, was created in this
// directory containing one trivially-passing test; running this suite with
// the probe present made the "every *.test.ts file ... classified" test
// above fail, naming `zzTripwireProbe.test.ts` as unclassified; the probe
// was then deleted and `git status` confirmed clean.

// ── Block D: structural containment gate (plan 34.2-23, T-34.2-84) ─────────

const JEST_CONFIG_PATH = join(__dirname, '..', '..', 'jest.config.js')
const JEST_SETUP_CONTAINMENT_PATH = join(
  __dirname,
  '..',
  '..',
  'jest.setupContainment.ts'
)

/**
 * True if `source` (comment-stripped) wires a `setupFiles` entry naming
 * `jest.setupContainment` -- the single registration point plan 34.2-19
 * added to `src/backend/jest.config.js`. Shared by the real-file assertion
 * below and its own self-test, so the self-test proves the SAME logic that
 * gates the real file can fail.
 */
function hasSetupContainmentEntry(source: string): boolean {
  const stripped = stripComments(source)
  return /setupFiles\s*:\s*\[[^\]]*jest\.setupContainment/.test(stripped)
}

const REQUIRED_CONTAINMENT_ENV_VARS = [
  'HOME',
  'USERPROFILE',
  'APPDATA',
  'LOCALAPPDATA',
  'XDG_CONFIG_HOME',
  'XDG_STATE_HOME',
  'XDG_DATA_HOME',
  'XDG_CACHE_HOME'
]

/**
 * WR-01: true iff `source` assigns `process.env.<key> =` as an actual code
 * statement. Matches on comment-stripped source -- deliberately the OPPOSITE
 * of Block B's "NO FILESYSTEM WRITES" anti-claim gate above, which correctly
 * stays on RAW source. The two are not inconsistent: Block B's gate hunts a
 * *comment* (a claim that can only ever be written in prose, which
 * `stripComments` would hide), while this gate hunts a *code statement* (an
 * assignment that a docblock line can merely mention without making true).
 * Before this plan, this gate matched RAW source, so a docblock line merely
 * mentioning `process.env.HOME =` (e.g. in explanatory prose) satisfied it
 * identically to the real assignment actually being present -- deleting the
 * real assignment left the gate green. Do not "harmonise" this with Block
 * B's raw-source gate; a future reader must not move this back onto raw
 * source. Self-test below.
 */
function assignsContainmentEnvVar(source: string, key: string): boolean {
  return new RegExp(`process\\.env\\.${key}\\s*=`).test(stripComments(source))
}

/**
 * WR-02: true iff `source` (comment-stripped) registers the load-bearing
 * containment mechanism `jest.setupContainment.ts`'s own docstring calls
 * "THE load-bearing fix" -- the `jest.mock` module-registry substitution for
 * BOTH the bare `'os'` specifier and the `'node:os'` specifier, with a
 * `homedir` override (an arrow function) AND a `userInfo` override. Before
 * this plan, Block D gated only the eight `process.env` assignments the
 * containment module itself labels "defense-in-depth" -- deleting the
 * `jest.mock('node:os', ...)` registration (the exact CR-02 regression) left
 * Block D fully green. Self-tests below.
 */
function hasContainmentOsMock(source: string): boolean {
  const stripped = stripComments(source)
  const hasBareOsMock = /jest\.mock\(\s*['"]os['"]/.test(stripped)
  const hasNodeOsMock = /jest\.mock\(\s*['"]node:os['"]/.test(stripped)
  const hasHomedirOverride = /homedir\s*:\s*\([^)]*\)\s*=>/.test(stripped)
  const hasUserInfoOverride = /userInfo\s*:\s*\(/.test(stripped)
  return (
    hasBareOsMock && hasNodeOsMock && hasHomedirOverride && hasUserInfoOverride
  )
}

describe('Block D: structural containment gate -- gates BOTH the load-bearing os/node:os module-registry substitution (WR-02) AND the defence-in-depth process.env assignments (WR-01), on comment-stripped source (plan 34.2-23 T-34.2-84, hardened by plan 34.2-29)', () => {
  it('src/backend/jest.config.js still wires a setupFiles entry naming jest.setupContainment', () => {
    const source = readFileSync(JEST_CONFIG_PATH, 'utf-8')
    expect(hasSetupContainmentEntry(source)).toBe(true)
  })

  // Structural-gate self-test: proves hasSetupContainmentEntry (the SAME
  // function the gate above calls) can actually fail against a config that
  // lacks the entry, not just pass against the real file.
  it('structural gate self-test: a synthetic jest.config.js lacking the setupFiles entry is detected as missing', () => {
    const synthetic = [
      'module.exports = {',
      "  displayName: 'Backend',",
      "  roots: ['<rootDir>/src/backend']",
      '}'
    ].join('\n')
    expect(hasSetupContainmentEntry(synthetic)).toBe(false)
  })

  it.each(REQUIRED_CONTAINMENT_ENV_VARS)(
    'src/backend/jest.setupContainment.ts still assigns process.env.%s, matched on comment-stripped source (WR-01)',
    (key) => {
      const source = readFileSync(JEST_SETUP_CONTAINMENT_PATH, 'utf-8')
      expect(assignsContainmentEnvVar(source, key)).toBe(true)
    }
  )

  // WR-01 self-test: proves assignsContainmentEnvVar (the SAME function the
  // gate above calls) rejects a docblock-only occurrence of the assignment
  // it is supposed to require as a real code statement.
  it('WR-01 self-test: a synthetic source whose only process.env.HOME = occurrence sits on a docblock line is rejected', () => {
    const synthetic = [
      '/**',
      ' * process.env.HOME = containmentRoot',
      ' */',
      'const unrelated = 1'
    ].join('\n')
    expect(assignsContainmentEnvVar(synthetic, 'HOME')).toBe(false)
  })

  it('src/backend/jest.setupContainment.ts still registers the load-bearing os/node:os homedir+userInfo mock (WR-02)', () => {
    const source = readFileSync(JEST_SETUP_CONTAINMENT_PATH, 'utf-8')
    expect(hasContainmentOsMock(source)).toBe(true)
  })

  it("WR-02 self-test: a synthetic factory registered only for the bare 'os' specifier is rejected (documents the pre-34.2-25 CR-02 state)", () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { homedir: () => '/tmp/fake', userInfo: () => ({ homedir: '/tmp/fake' }) }",
      '}',
      "jest.mock('os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(false)
  })

  it('WR-02 self-test: a synthetic factory registered for both specifiers but with no homedir override is rejected', () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { userInfo: () => ({ homedir: '/tmp/fake' }) }",
      '}',
      "jest.mock('os', mockOsFactory)",
      "jest.mock('node:os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(false)
  })

  it('WR-02 self-test: a synthetic factory overriding homedir but not userInfo is rejected', () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { homedir: () => '/tmp/fake' }",
      '}',
      "jest.mock('os', mockOsFactory)",
      "jest.mock('node:os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(false)
  })

  it('WR-02 self-test: a synthetic factory registered for both specifiers with homedir and userInfo overrides is accepted', () => {
    const synthetic = [
      'function mockOsFactory() {',
      "  return { homedir: () => '/tmp/fake', userInfo: () => ({ homedir: '/tmp/fake' }) }",
      '}',
      "jest.mock('os', mockOsFactory)",
      "jest.mock('node:os', mockOsFactory)"
    ].join('\n')
    expect(hasContainmentOsMock(synthetic)).toBe(true)
  })
})

// STRUCTURAL GATE RED PROOF (recorded verbatim in 34.2-23-SUMMARY.md): the
// `setupFiles` entry in `src/backend/jest.config.js` was temporarily
// commented out; running this suite made the "still wires a setupFiles
// entry" test above fail; the entry was restored and
// `git diff --exit-code src/backend/jest.config.js` returned 0.

// ── Block E: cross-project containment scope gate (plan 34.2-29,
// CR-02 secondary) ───────────────────────────────────────────────────────
//
// `src/backend/jest.config.js`'s `setupFiles` comment justifies registering
// `jest.setupContainment.ts` on the Backend project ONLY by asserting the
// destruction path is "reachable only from `src/backend`, so the
// frontend/common/preload/meta jest projects are deliberately untouched" --
// true today, hand-maintained, and previously UNENFORCED: nothing failed if
// a `meta` or `preload` suite started importing `backend/logger` tomorrow.
// This block enforces that assumption AT DEPTH 1: if a
// frontend/common/preload/meta test file ever imports one of the four
// containment-relevant module specifiers below DIRECTLY, it would run WITHOUT
// the containment `setupFiles` entry (that entry is registered on the Backend
// jest project only), reopening the destruction path in a project nobody is
// watching for it.
//
// IN-08 (gap cycle 4, corrected 2026-08-23): this used to say the block
// "converts that assumption into an enforced invariant", full stop, which
// overstates what it does. `importsContainmentModule` reads the import
// specifiers of the test file ITSELF and nothing further. A frontend test that
// imports a frontend module which in turn imports `backend/logger` is
// invisible to this gate.
//
// Deliberately NOT made transitive, and the reasoning is worth recording so
// the decision is not re-litigated as an oversight. Going transitive here
// means resolving the full import graph of every `*.test.ts(x)` file across
// four whole project trees, on every run of this suite, with a hand-rolled
// resolver that would have to understand this repo's path aliases, its `.tsx`
// and `index.ts` resolution, and its `node_modules` boundary -- a resolver
// whose own bugs fail SILENTLY in the passing direction, which is the defect
// class this entire gap cycle exists to close. The narrow gate catches the
// direct import, which is how every real instance of this has actually
// appeared, and the structural `setupFiles` containment remains the mechanism
// that makes a missed one non-destructive rather than merely undetected.
// (`structuralContainment.test.ts`'s WR-05 block does walk an import graph
// transitively, but over ONE file's imports, not four project trees -- and it
// throws rather than skips on anything it cannot resolve, which is affordable
// at that scale and would be a permanent maintenance tax at this one.) `meta/__tests__/buildSidecarSea.test.ts` reads backend
// source as TEXT only (an esbuild `--alias:electron=./src/backend/...`
// CLI-arg string) -- this gate matches only quoted import/require
// specifiers, never an arbitrary string mention, so that file continues to
// be allowed.

/** Module specifiers whose real implementation reaches the destruction path
 * `jest.setupContainment.ts` exists to contain (`os.homedir()` /
 * `resolveAppDataDir()`). */
const CONTAINMENT_MODULE_SPECIFIERS = [
  'backend/logger',
  'backend/constants/paths',
  'backend/sidecar/pathShim'
]

/**
 * True if comment-stripped `source` contains an `import ... from` or
 * `require(...)` specifier naming `moduleSpecifier`, either as the bare
 * form (`'backend/logger'`, resolved via this project's `baseUrl`) or a
 * relative form ending in the same path (`'../../../backend/logger'`, any
 * number of `../` segments). Matches only within a quoted import/require
 * specifier -- never an arbitrary string mention elsewhere in the file.
 */
function importsContainmentModule(
  source: string,
  moduleSpecifier: string
): boolean {
  // IN-08 (gap cycle 4, fixed 2026-08-23): `stripComments` alone left TRAILING
  // comments in place, so `const x = 1 // import a from 'backend/logger'` was
  // reported as a violation. Measured before the fix, and it is a FALSE
  // POSITIVE -- the direction that makes someone weaken a gate to get a green
  // run.
  //
  // The review prescribed "fix the shared stripper per CR-01". That remedy is
  // wrong: CR-01's fix HAS landed (this gate already calls the shared util),
  // and that util deliberately does NOT strip trailing comments, because a
  // naive `/\/\/.*$/gm` pass is the WR-08 regression class that cut six
  // `main.rs` lines containing `"https://"` literals in half. Its docstring
  // says so, and directs callers needing trailing-comment stripping to layer
  // one on top -- which is what happens here.
  //
  // `stripTrailingLineCommentTs`, not `stripTrailingLineComment`: the latter
  // tracks double quotes only, because Rust lifetimes (`&'a str`) put unpaired
  // single quotes in ordinary code. Applied to TypeScript it would truncate
  // `const a = 'https://x'` at the `//`.
  const stripped = stripComments(source)
    .split('\n')
    .map(stripTrailingLineCommentTs)
    .join('\n')
  const escaped = moduleSpecifier.replace(/\//g, '\\/')
  const pattern = new RegExp(
    `(?:from\\s+|require\\(\\s*)['"](?:\\.\\./)*${escaped}['"]`
  )
  return pattern.test(stripped)
}

/** Recursively collects every `*.test.ts`/`*.test.tsx` file under `rootDir`,
 * skipping `node_modules`. Returns `[]` for a directory that does not
 * exist, so a project that has not yet grown any tests does not crash the
 * gate. */
function collectTestFilesRecursive(rootDir: string): string[] {
  if (!existsSync(rootDir)) return []
  const results: string[] = []
  for (const entry of readdirSync(rootDir, { withFileTypes: true })) {
    if (entry.name === 'node_modules') continue
    const fullPath = join(rootDir, entry.name)
    if (entry.isDirectory()) {
      results.push(...collectTestFilesRecursive(fullPath))
    } else if (entry.isFile() && /\.test\.tsx?$/.test(entry.name)) {
      results.push(fullPath)
    }
  }
  return results
}

const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const EXTERNAL_PROJECT_DIRS = [
  join(REPO_ROOT, 'src', 'frontend'),
  join(REPO_ROOT, 'src', 'common'),
  join(REPO_ROOT, 'src', 'preload'),
  join(REPO_ROOT, 'meta')
]

interface ContainmentImportViolation {
  file: string
  specifier: string
}

/** Every (file, specifier) pair where a frontend/common/preload/meta
 * `*.test.ts(x)` file imports a containment-relevant backend module. */
function findCrossProjectContainmentViolations(): ContainmentImportViolation[] {
  const violations: ContainmentImportViolation[] = []
  for (const projectDir of EXTERNAL_PROJECT_DIRS) {
    for (const filePath of collectTestFilesRecursive(projectDir)) {
      const source = readFileSync(filePath, 'utf-8')
      for (const specifier of CONTAINMENT_MODULE_SPECIFIERS) {
        if (importsContainmentModule(source, specifier)) {
          violations.push({ file: relative(REPO_ROOT, filePath), specifier })
        }
      }
    }
  }
  return violations
}

describe('Block E: cross-project containment scope gate (plan 34.2-29, CR-02 secondary)', () => {
  it('no frontend/common/preload/meta *.test.ts(x) file imports a containment-relevant backend module', () => {
    expect(findCrossProjectContainmentViolations()).toEqual([])
  })

  it('self-test: a synthetic source importing backend/logger is detected', () => {
    const synthetic = "import { logInfo } from 'backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(true)
  })

  it('self-test: a synthetic source importing an unrelated backend module is accepted (not flagged by any containment specifier)', () => {
    const synthetic = "import type { ValidStoreName } from 'common/types'\n"
    for (const specifier of CONTAINMENT_MODULE_SPECIFIERS) {
      expect(importsContainmentModule(synthetic, specifier)).toBe(false)
    }
  })

  it('self-test (IN-08): a TRAILING comment naming a containment module is NOT a violation', () => {
    // Measured as a false positive before the fix. The failure direction
    // matters: a gate that reports work nobody did is the kind someone
    // eventually weakens to get a green run.
    const synthetic = "const x = 1 // import a from 'backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(false)
  })

  it('self-test (IN-08): a real import on the SAME line as a //-bearing string literal is still detected', () => {
    // The other direction, and the reason `stripTrailingLineCommentTs` exists
    // rather than a naive `/\/\/.*$/`. A naive pass cuts at the `//` inside
    // the single-quoted URL and loses the import that follows it.
    const synthetic =
      "const u = 'https://example.com'; import { logInfo } from 'backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(true)
  })

  it('self-test (IN-08): a //-bearing literal does not by itself trip the gate', () => {
    // Non-vacuity for the test above: it must pass because of the import, not
    // because the URL happens to contain the specifier-ish text.
    const synthetic = "const u = 'https://example.com/backend/logger'\n"
    expect(importsContainmentModule(synthetic, 'backend/logger')).toBe(false)
  })

  it('self-test: a relative-form import (../../../backend/constants/paths) is detected the same as the bare form', () => {
    const synthetic =
      "import { appFolder } from '../../../backend/constants/paths'\n"
    expect(importsContainmentModule(synthetic, 'backend/constants/paths')).toBe(
      true
    )
  })
})

// BLOCK E DELIBERATE-BREAK PROOF (recorded verbatim in 34.2-29-SUMMARY.md):
// a real import of a containment module (then the TS log-path module) was
// temporarily added to `src/common/types/__tests__/storePolicy.test.ts`;
// running this suite made the real-file gate above fail, naming that exact
// file and specifier; the line was reverted and
// `git status --porcelain` confirmed clean.
