/**
 * Phase 92.3 delete gate for the TypeScript nile (Amazon) manager (92.3-18, D-19, D-20), built on `runSlice` from
 * `backend/testUtils/portSliceGate` as `sideloadPortComplete.test.ts` is. Since 92.3-12 nothing constructs `NileGameManager`
 * or `NileLibraryManager`: Rust owns every Amazon library, launch, hook, install and sign-in path, and the thin router
 * (`nile/router/`) answers what is left. The old TypeScript (the game, library, user and setup modules, `windowsPostInstall`,
 * `constants`, every unit and oracle test, the `nileOracle` harness, `storeManagerCommon/umuGameId.ts` and
 * `runnerLaunchArgv.ts`) is deleted. The describe fails if a deleted file comes back, a deleted identifier is named in
 * non-test code under src/backend, a TS `ipc.handle` or `ipc.on` registers one of the `nile` slice's native channels, or the
 * rollback flag string appears under src/ or src-tauri/src.
 *
 * The one test that guarded credentials, `nileCredentialRedaction.test.ts`, went only after each of its three guarantees had a
 * named, passing Rust test in `src-tauri/crates/gamelib-nile/tests/login_stub.rs` (T-92.3-64).
 *
 * D-13 and D-39 no rollback: `GAMELIB_NILE_TS` may not appear anywhere under src/ or src-tauri/src. There is no flag, no dual
 * path and no fallback window; this file names the flag to forbid it and lives under `__tests__`, which the walk skips.
 *
 * What stays: every golden of the eleven families (facade included: the router test replays it), every `MANIFEST.json` and
 * `deltas.json` (their provenance is the TS that wrote them, so a golden is never re-recorded from a deleted file), the
 * transcripts MANIFEST, `meta/nileRedact.ts`, the `router/` and `mirror/` modules, `nileRuntime.ts` (`{ mirror }` only),
 * `stores.ts` (the nile cache and config stores `utils.ts` clears and the sign-in verdict reads until 98), and `nilerust/`.
 *
 * Never lower a floor or widen an allow-list to turn a red run green.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { findRollbackFlag, walkStripped } from 'backend/testUtils/infoPortGate'
import {
  BACKEND_FILES_FLOOR,
  flagWalk,
  runSlice,
  rustWalk,
  RUST_FILES_FLOOR,
  SCANNED_FILES_FLOOR,
  tsWalk
} from 'backend/testUtils/portSliceGate'
import type { SliceSpec } from 'backend/testUtils/portSliceGate'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

/** The rollback flag D-13 forbids; named here once so the scan and its self-tests agree. */
const FORBIDDEN_FLAG = 'GAMELIB_NILE_TS'

const CRATE = 'src-tauri/crates/gamelib-nile'
const GOLDEN = `${CRATE}/tests/fixtures/golden`

/** The golden families that carry a `deltas.json`; `classify`, `parsers` and `runner` carry only a MANIFEST. */
const FAMILIES_WITH_DELTAS = [
  'auth',
  'facade',
  'hooks',
  'install',
  'launch',
  'library',
  'lifecycle',
  'setup'
] as const
const FAMILIES_MANIFEST_ONLY = ['classify', 'parsers', 'runner'] as const

const SPEC: SliceSpec = {
  deleted: [
    'src/backend/storeManagers/__tests__/runnerLaunchArgv.test.ts',
    'src/backend/storeManagers/nile/__tests__/expiryProbe.test.ts',
    'src/backend/storeManagers/nile/__tests__/getUserData.test.ts',
    'src/backend/storeManagers/nile/__tests__/installEndDiagnostics.test.ts',
    'src/backend/storeManagers/nile/__tests__/installStateEntry.test.ts',
    'src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts',
    'src/backend/storeManagers/nile/__tests__/librarySyncLatchClear.test.ts',
    'src/backend/storeManagers/nile/__tests__/logoutCookies.test.ts',
    'src/backend/storeManagers/nile/__tests__/nileCredentialRedaction.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/auth.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/facade.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/hooks.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/install.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/installRig.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/launch.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/library.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/libraryRig.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/lifecycle.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/parsers.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/runner.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/oracle/setup.oracle.test.ts',
    'src/backend/storeManagers/nile/__tests__/refreshAwaitsSync.test.ts',
    'src/backend/storeManagers/nile/__tests__/setupFailure.test.ts',
    'src/backend/storeManagers/nile/__tests__/setupPostInstall.win32.test.ts',
    'src/backend/storeManagers/nile/__tests__/user.test.ts',
    'src/backend/storeManagers/nile/__tests__/windowsPostInstall.test.ts',
    'src/backend/storeManagers/nile/constants.ts',
    'src/backend/storeManagers/nile/games.ts',
    'src/backend/storeManagers/nile/library.ts',
    'src/backend/storeManagers/nile/setup.ts',
    'src/backend/storeManagers/nile/user.ts',
    'src/backend/storeManagers/nile/windowsPostInstall.ts',
    'src/backend/storeManagers/runnerLaunchArgv.ts',
    'src/backend/storeManagers/storeManagerCommon/__tests__/umuGameId.test.ts',
    'src/backend/storeManagers/storeManagerCommon/umuGameId.ts',
    'src/backend/testUtils/nileOracle/__tests__/harness.test.ts',
    'src/backend/testUtils/nileOracle/harness.ts',
    'src/backend/testUtils/nileOracle/launchRig.ts',
    'src/backend/testUtils/nileOracle/scriptedRunner.ts'
  ],
  kept: [
    GOLDEN,
    ...FAMILIES_WITH_DELTAS.flatMap((family) => [
      `${GOLDEN}/${family}/MANIFEST.json`,
      `${GOLDEN}/${family}/deltas.json`
    ]),
    ...FAMILIES_MANIFEST_ONLY.map(
      (family) => `${GOLDEN}/${family}/MANIFEST.json`
    ),
    `${CRATE}/tests/fixtures/transcripts/MANIFEST.json`,
    `${CRATE}/tests/login_stub.rs`,
    'src/backend/__tests__/nileFixtureRedaction.test.ts',
    'meta/nileRedact.ts',
    'meta/captureNileTranscripts.ts',
    'src/backend/storeManagers/nile/mirror/NileLibraryMirror.ts',
    'src/backend/storeManagers/nile/router/nileRouterLibrary.ts',
    'src/backend/storeManagers/nile/router/nileRouterGame.ts',
    'src/backend/storeManagers/nile/stores.ts',
    'src/backend/nilerust',
    'src/backend/storeManagers/nile/nileRuntime.ts'
  ],
  forbiddenIdentifiers: [
    'NileGameManager',
    'NileLibraryManager',
    'NileUser',
    'NileSetupResult',
    'deriveNilePaths',
    'withdrawNileInstallAfterSetupFailure',
    'askNileSetupRetry',
    'runNileWindowsPostInstall',
    'runPostInstallActionsWithRetry',
    'resolveLaunchUmuId',
    'nileLaunchCommandParts'
  ],
  identifierRoot: 'src/backend',
  flag: FORBIDDEN_FLAG,
  manifestSlice: 'nile',
  channelsFloor: 5
}

describe('nilePortComplete', () => {
  runSlice(SPEC)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'nilePortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'nilePortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'nilePortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'nilePortComplete flag walk files',
      flagWalk.count,
      SCANNED_FILES_FLOOR
    )
  })

  it('no rollback flag text exists in src/ or src-tauri/src', () => {
    expect(findRollbackFlag(flagWalk.files, FORBIDDEN_FLAG)).toEqual([])
  })

  describe('planted violations', () => {
    const planted = (path: string, raw: string) => ({
      path,
      raw,
      code: raw
    })

    it('self-test: a planted flag is caught in code, in a comment and as a longer name, a different flag is not', () => {
      const files = [
        planted('flag.ts', "const on = process.env['GAMELIB_NILE_TS']"),
        planted('doc.rs', '// GAMELIB_NILE_TS=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_NILE_TS_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, FORBIDDEN_FLAG)).toEqual([
        'flag.ts',
        'doc.rs',
        'longer.ts'
      ])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'nile-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_NILE_TS']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_NILE_TS is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_NILE_TS']\n"
        )
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(3)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([
          'src/backend/a.ts',
          'src-tauri/src/b.rs'
        ])
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })

    it('self-test: an empty directory walks no files and fails the flag-walk floor', () => {
      const dir = mkdtempSync(join(tmpdir(), 'nile-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'nilePortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/nilePortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
