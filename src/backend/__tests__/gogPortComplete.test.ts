/**
 * Phase 92.1 delete gate for the GOG TypeScript (92.1-16, D-19, D-20), built on `runSlice` from
 * `backend/testUtils/portSliceGate` as `legendaryPortComplete.test.ts` is. After the three D-09 cut-over check passes
 * and the operator's dev-app check Rust owns every GOG library, install, launch, sign-in, presence and save-sync path,
 * so the old TypeScript (the manager bodies, `user`, `setup`, `redist`, `presence`, `windowsElevation`, `keepSaves`,
 * `resumeProgress`, `constants`, the TS store registrations, `save_sync.ts`, every unit test and the eleven oracles that
 * recorded the goldens, and the `gogOracle/` rigs that drove them) is deleted. The describe fails if a deleted file
 * comes back, a deleted identifier is named in non-test code under src/backend, a TS `ipc.handle` or `ipc.on`
 * registers one of the `gog` slice's native channels, or the rollback flag string appears under src/ or src-tauri/src.
 *
 * D-13 and D-39 no rollback: `GAMELIB_GOG_TS` may not appear anywhere under src/ or src-tauri/src. There is no flag,
 * no dual path and no fallback window; this file names the flag to forbid it and lives under `__tests__`, which the
 * walk skips.
 *
 * What stays: every golden of the eleven families (facade included), every `MANIFEST.json` and `deltas.json`, the
 * transcripts and the Rust replays (their provenance is the TS that wrote them, so a golden is never re-recorded from a
 * deleted file), the `mirror/`, `router/` and `gogrust/` modules, `gogRuntime.ts` (`{ mirror }`), the sign-in probe's
 * one TS store (`stores/gogConfigStore.ts`, deleted in 92.2, D-22), `meta/gogRedact.ts` and the nine `gog_store/*` and
 * `store_cache/gog_*` rows of `storeTable.json`, which the Rust host still opens.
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
const FORBIDDEN_FLAG = 'GAMELIB_GOG_TS'

const GOLDEN = 'src-tauri/crates/gamelib-gog/tests/fixtures/golden'

/** The eleven golden families (ten plus `facade`); `runner` is the one family with no `deltas.json`. */
const FAMILIES_WITH_DELTAS = [
  'auth',
  'elevation',
  'facade',
  'hooks',
  'install',
  'launch',
  'library',
  'parsers',
  'presence_playtime',
  'saves'
] as const

const SPEC: SliceSpec = {
  deleted: [
    'src/backend/storeManagers/gog/constants.ts',
    'src/backend/storeManagers/gog/games.ts',
    'src/backend/storeManagers/gog/keepSaves.ts',
    'src/backend/storeManagers/gog/library.ts',
    'src/backend/storeManagers/gog/presence.ts',
    'src/backend/storeManagers/gog/redist.ts',
    'src/backend/storeManagers/gog/resumeProgress.ts',
    'src/backend/storeManagers/gog/setup.ts',
    'src/backend/storeManagers/gog/stores.ts',
    'src/backend/storeManagers/gog/user.ts',
    'src/backend/storeManagers/gog/windowsElevation.ts',
    'src/backend/storeManagers/gog/__tests__/expiryProbe.test.ts',
    'src/backend/storeManagers/gog/__tests__/gogImportGame.test.ts',
    'src/backend/storeManagers/gog/__tests__/gogPresenceKeepAlive.test.ts',
    'src/backend/storeManagers/gog/__tests__/gogRuntime.test.ts',
    'src/backend/storeManagers/gog/__tests__/keepSaves.test.ts',
    'src/backend/storeManagers/gog/__tests__/library.test.ts',
    'src/backend/storeManagers/gog/__tests__/logoutCookies.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/auth.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/elevation.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/facade.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/hooks.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/install.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/launch.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/library.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/parsers.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/presencePlaytime.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/runner.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/oracle/saves.oracle.test.ts',
    'src/backend/storeManagers/gog/__tests__/resumeProgress.test.ts',
    'src/backend/storeManagers/gog/__tests__/setup.engine.test.ts',
    'src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts',
    'src/backend/storeManagers/gog/__tests__/setupFailure.test.ts',
    'src/backend/storeManagers/gog/__tests__/uninstallSafety.test.ts',
    'src/backend/storeManagers/gog/__tests__/user.test.ts',
    'src/backend/storeManagers/gog/__tests__/windowsElevation.test.ts',
    'src/backend/save_sync.ts',
    'src/backend/testUtils/gogOracle/__tests__/harness.test.ts',
    'src/backend/testUtils/gogOracle/bootLegs.ts',
    'src/backend/testUtils/gogOracle/harness.ts',
    'src/backend/testUtils/gogOracle/installRig.ts',
    'src/backend/testUtils/gogOracle/launchRig.ts',
    'src/backend/testUtils/gogOracle/legacyClearCache.ts',
    'src/backend/testUtils/gogOracle/scriptedHttp.ts',
    'src/backend/testUtils/gogOracle/scriptedRunner.ts',
    'src/backend/testUtils/gogOracle/sessionRig.ts'
  ],
  kept: [
    GOLDEN,
    ...FAMILIES_WITH_DELTAS.flatMap((family) => [
      `${GOLDEN}/${family}/MANIFEST.json`,
      `${GOLDEN}/${family}/deltas.json`
    ]),
    `${GOLDEN}/runner/MANIFEST.json`,
    'src-tauri/crates/gamelib-gog/tests/fixtures/transcripts/MANIFEST.json',
    'src/backend/__tests__/gogFixtureRedaction.test.ts',
    'meta/gogRedact.ts',
    'src/backend/storeManagers/gog/mirror/GogLibraryMirror.ts',
    'src/backend/storeManagers/gog/router/gogRouterLibrary.ts',
    'src/backend/storeManagers/gog/router/gogRouterGame.ts',
    'src/backend/gogrust',
    'src/backend/storeManagers/gog/gogRuntime.ts',
    'src/backend/stores/gogConfigStore.ts'
  ],
  forbiddenIdentifiers: [
    'GOGLibraryManager',
    'GOGGame',
    'GOGUser',
    'createGogStores',
    'deriveGogPaths',
    'createRedistDMQueueElement',
    'getDefaultGogSavePaths',
    'setGogPresenceWhenOnline'
  ],
  identifierRoot: 'src/backend',
  flag: FORBIDDEN_FLAG,
  manifestSlice: 'gog',
  channelsFloor: 10,
  storeRowKeys: [
    'gog_store/config',
    'gog_store/installed',
    'gog_store/privateBranches',
    'gog_store/saveTimestamps',
    'store_cache/gog_achievements',
    'store_cache/gog_api_info',
    'store_cache/gog_install_info',
    'store_cache/gog_library',
    'store_cache/gog_playtime_sync_queue'
  ]
}

describe('gogPortComplete', () => {
  runSlice(SPEC)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'gogPortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'gogPortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'gogPortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'gogPortComplete flag walk files',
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
        planted('flag.ts', "const on = process.env['GAMELIB_GOG_TS']"),
        planted('doc.rs', '// GAMELIB_GOG_TS=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_GOG_TS_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, FORBIDDEN_FLAG)).toEqual([
        'flag.ts',
        'doc.rs',
        'longer.ts'
      ])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'gog-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_GOG_TS']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_GOG_TS is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_GOG_TS']\n"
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
      const dir = mkdtempSync(join(tmpdir(), 'gog-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'gogPortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/gogPortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
