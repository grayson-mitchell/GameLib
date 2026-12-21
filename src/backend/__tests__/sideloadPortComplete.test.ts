/**
 * Phase 92.3 delete gate for the TypeScript sideload manager (92.3-16, D-19, D-20), built on `runSlice` from
 * `backend/testUtils/portSliceGate` as `gogPortComplete.test.ts` is. Since 92.3-12 nothing constructs `SideloadGame` or
 * `SideloadLibraryManager`: Rust owns every sideload library, launch, hook and uninstall path, and the thin router
 * (`sideload/router/`) answers what is left. The old TypeScript (the game and library managers, every unit and oracle test, and
 * `storeManagerCommon/games.ts`, whose only importer was `sideload/games.ts`) is deleted. The describe fails if a deleted file comes
 * back, a deleted identifier is named in non-test code under src/backend, a TS `ipc.handle` or `ipc.on` registers one of the
 * `sideload` slice's native channels, or the rollback flag string appears under src/ or src-tauri/src.
 *
 * The one test that guarded user data, `uninstallSafety.test.ts`, went only after each of its eight cases had a named Rust test
 * (`src-tauri/crates/gamelib-sideload/tests/uninstall_safety.rs`, kept below).
 *
 * D-13 and D-39 no rollback: `GAMELIB_SIDELOAD_TS` may not appear anywhere under src/ or src-tauri/src. There is no flag, no dual path
 * and no fallback window; this file names the flag to forbid it and lives under `__tests__`, which the walk skips.
 *
 * What stays: every golden of the five families (facade included), every `MANIFEST.json` and `deltas.json` (their provenance is
 * the TS that wrote them, so a golden is never re-recorded from a deleted file), the `router/` modules, `stores.ts` (the
 * `sideloadedStore` registration the read-only view reads until 98, Decision F), `uninstall_safety.rs`.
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
const FORBIDDEN_FLAG = 'GAMELIB_SIDELOAD_TS'

const CRATE = 'src-tauri/crates/gamelib-sideload'
const GOLDEN = `${CRATE}/tests/fixtures/golden`

/** The five golden families; `uninstall` is the one with no `deltas.json`. */
const FAMILIES_WITH_DELTAS = ['facade', 'hooks', 'launch', 'library'] as const

const SPEC: SliceSpec = {
  deleted: [
    'src/backend/storeManagers/sideload/router/sideloadedStoreView.ts',
    'src/backend/storeManagers/sideload/router/sideloadRouterLibrary.ts',
    'src/backend/storeManagers/sideload/router/sideloadRouterGame.ts',
    'src/backend/storeManagers/sideload/games.ts',
    'src/backend/storeManagers/sideload/library.ts',
    'src/backend/storeManagers/sideload/__tests__/uninstallSafety.test.ts',
    'src/backend/storeManagers/sideload/__tests__/oracle/facade.oracle.test.ts',
    'src/backend/storeManagers/sideload/__tests__/oracle/hooks.oracle.test.ts',
    'src/backend/storeManagers/sideload/__tests__/oracle/launch.oracle.test.ts',
    'src/backend/storeManagers/sideload/__tests__/oracle/library.oracle.test.ts',
    'src/backend/storeManagers/sideload/__tests__/oracle/sideloadRig.ts',
    'src/backend/storeManagers/sideload/__tests__/oracle/uninstall.oracle.test.ts',
    'src/backend/storeManagers/storeManagerCommon/games.ts'
  ],
  kept: [
    GOLDEN,
    ...FAMILIES_WITH_DELTAS.flatMap((family) => [
      `${GOLDEN}/${family}/MANIFEST.json`,
      `${GOLDEN}/${family}/deltas.json`
    ]),
    `${GOLDEN}/uninstall/MANIFEST.json`,
    `${CRATE}/tests/uninstall_safety.rs`,
    'src/backend/storeManagers/sideload/stores.ts'
    // 98.3-10 (2026-12-21): `sideloadrust/` left this list; its one shim went with the router's stop().
  ],
  forbiddenIdentifiers: ['SideloadLibraryManager', 'SideloadGame'],
  identifierRoot: 'src/backend',
  flag: FORBIDDEN_FLAG,
  manifestSlice: 'sideload',
  channelsFloor: 1
}

describe('sideloadPortComplete', () => {
  runSlice(SPEC)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'sideloadPortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'sideloadPortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'sideloadPortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'sideloadPortComplete flag walk files',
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
        planted('flag.ts', "const on = process.env['GAMELIB_SIDELOAD_TS']"),
        planted('doc.rs', '// GAMELIB_SIDELOAD_TS=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_SIDELOAD_TS_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, FORBIDDEN_FLAG)).toEqual([
        'flag.ts',
        'doc.rs',
        'longer.ts'
      ])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'sideload-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_SIDELOAD_TS']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_SIDELOAD_TS is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_SIDELOAD_TS']\n"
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
      const dir = mkdtempSync(join(tmpdir(), 'sideload-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'sideloadPortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/sideloadPortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
