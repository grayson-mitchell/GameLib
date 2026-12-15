/**
 * Phase 91.2 delete gate for the Epic TypeScript (91.2-14, D-42 wave H), built on `runSlice` from
 * `backend/testUtils/portSliceGate` as `humblePortComplete.test.ts` is. After the four D-41 cut-over check passes
 * Rust owns every Epic library, install, launch, sign-in and EOS path, so the old TypeScript (the manager
 * bodies, `user`, `setup`, `thirdParty`, `launchFailure`, the `commands/` builders, the EOS overlay hook, the TS
 * `installed.json` watcher, every unit test and the eleven oracles that recorded the goldens, and the launch,
 * library and login-window oracle rigs) is deleted. The describe fails if a deleted file comes back, a deleted
 * identifier is named in non-test code under src/backend, a TS `ipc.handle` or `ipc.on` registers one of the
 * `legendary` slice's native channels, or the rollback flag string appears under src/ or src-tauri/src.
 *
 * D-13 and D-39 no rollback: `GAMELIB_LEGENDARY_TS` may not appear anywhere under src/ or src-tauri/src. There
 * is no flag, no dual path and no fallback window; this file names the flag to forbid it and lives under
 * `__tests__`, which the walk skips.
 *
 * What stays: the D-13 goldens, every `MANIFEST.json` and `deltas.json` and the Rust replays (their provenance is
 * the TS that wrote them, so a golden is never re-recorded from a deleted file), the `mirror/`, `router/` and
 * `legendaryrust/` modules, the shrunk `stores.ts` (only `legendaryConfigStore`, deleted in 92.2) and
 * `legendaryRuntime.ts` (`{ mirror }`), and the four `store_cache/legendary_*` rows of `storeTable.json`, which
 * the Rust host still opens.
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
const FORBIDDEN_FLAG = 'GAMELIB_LEGENDARY_TS'

const SPEC: SliceSpec = {
  deleted: [
    'src/backend/sidecar/__tests__/installedJsonWatcher.test.ts',
    'src/backend/sidecar/installedJsonWatcher.ts',
    'src/backend/storeManagers/legendary/__tests__/epicCookieCensus.test.ts',
    'src/backend/storeManagers/legendary/__tests__/epicLogoutDomains.test.ts',
    'src/backend/storeManagers/legendary/__tests__/expiryProbe.test.ts',
    'src/backend/storeManagers/legendary/__tests__/getGameInfoForceReloadStaleness.test.ts',
    'src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts',
    'src/backend/storeManagers/legendary/__tests__/launchFailure.test.ts',
    'src/backend/storeManagers/legendary/__tests__/legendaryRuntime.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/argv.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/eos.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/extra.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/launch.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/library.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/libraryRunner.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/move.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/progress.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/oracle/user.oracle.test.ts',
    'src/backend/storeManagers/legendary/__tests__/user.test.ts',
    'src/backend/storeManagers/legendary/commands/auth.ts',
    'src/backend/storeManagers/legendary/commands/base.ts',
    'src/backend/storeManagers/legendary/commands/cleanup.ts',
    'src/backend/storeManagers/legendary/commands/egl_sync.ts',
    'src/backend/storeManagers/legendary/commands/eos_overlay.ts',
    'src/backend/storeManagers/legendary/commands/import.ts',
    'src/backend/storeManagers/legendary/commands/index.ts',
    'src/backend/storeManagers/legendary/commands/info.ts',
    'src/backend/storeManagers/legendary/commands/install.ts',
    'src/backend/storeManagers/legendary/commands/launch.ts',
    'src/backend/storeManagers/legendary/commands/list.ts',
    'src/backend/storeManagers/legendary/commands/move.ts',
    'src/backend/storeManagers/legendary/commands/status.ts',
    'src/backend/storeManagers/legendary/commands/sync_saves.ts',
    'src/backend/storeManagers/legendary/commands/uninstall.ts',
    'src/backend/storeManagers/legendary/constants.ts',
    'src/backend/storeManagers/legendary/eos_overlay/eos_overlay.ts',
    'src/backend/storeManagers/legendary/games.ts',
    'src/backend/storeManagers/legendary/launchFailure.ts',
    'src/backend/storeManagers/legendary/library.ts',
    'src/backend/storeManagers/legendary/setup.ts',
    'src/backend/storeManagers/legendary/thirdParty.ts',
    'src/backend/storeManagers/legendary/user.ts',
    'src/backend/testUtils/legendaryOracle/launchRig.ts',
    'src/backend/testUtils/legendaryOracle/libraryRig.ts',
    'src/backend/testUtils/legendaryOracle/loginWindowRig.ts'
  ],
  kept: [
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/classify/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/extra/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/extra/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/launch/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/launch/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library_runner/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library_runner/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/logout/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/logout/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/user/MANIFEST.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/golden/user/deltas.json',
    'src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/MANIFEST.json',
    'src/backend/__tests__/legendaryFixtureRedaction.test.ts',
    'src/backend/storeManagers/legendary/mirror/LegendaryLibraryMirror.ts',
    'src/backend/storeManagers/legendary/router/legendaryRouterLibrary.ts',
    'src/backend/storeManagers/legendary/router/legendaryRouterGame.ts',
    'src/backend/legendaryrust',
    'src/backend/storeManagers/legendary/stores.ts',
    'src/backend/storeManagers/legendary/legendaryRuntime.ts'
  ],
  forbiddenIdentifiers: [
    'LegendaryLibraryManager',
    'LegendaryGame',
    'LegendaryUser',
    'legendarySetup',
    'createInstalledJsonWatcher'
  ],
  identifierRoot: 'src/backend',
  flag: FORBIDDEN_FLAG,
  manifestSlice: 'legendary',
  channelsFloor: 15,
  storeRowKeys: [
    'store_cache/legendary_library',
    'store_cache/legendary_install_info',
    'store_cache/legendary_games_override',
    'store_cache/legendary_gameinfo'
  ]
}

describe('legendaryPortComplete', () => {
  runSlice(SPEC)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'legendaryPortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'legendaryPortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'legendaryPortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'legendaryPortComplete flag walk files',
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
        planted('flag.ts', "const on = process.env['GAMELIB_LEGENDARY_TS']"),
        planted('doc.rs', '// GAMELIB_LEGENDARY_TS=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_LEGENDARY_TS_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, FORBIDDEN_FLAG)).toEqual([
        'flag.ts',
        'doc.rs',
        'longer.ts'
      ])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'legendary-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_LEGENDARY_TS']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_LEGENDARY_TS is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_LEGENDARY_TS']\n"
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
      const dir = mkdtempSync(join(tmpdir(), 'legendary-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'legendaryPortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/legendaryPortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
