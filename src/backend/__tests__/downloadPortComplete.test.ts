/**
 * Phase 93 delete gate for the TypeScript download queue (93-21, D-16), built on `runSlice` from
 * `backend/testUtils/portSliceGate` as `sideloadPortComplete.test.ts` is. Since 93-17 the Rust actor (`gamelib-downloads`,
 * booted by `downloads_dispatch.rs`) owns the queue, and since 93-15 the post-install steps are Rust's. The old TypeScript
 * (`downloadmanager/`, its tests, the oracle harness that recorded the goldens, and the sidecar registration that served the
 * queue channels) is deleted. The describe fails if a deleted file comes back, a deleted identifier is named in non-test code
 * under src/backend, a TS `ipc.handle` or `ipc.on` registers one of the `downloads` slice's native channels, or the rollback
 * flag string appears under src/ or src-tauri/src.
 *
 * D-13 and D-16 no rollback: `GAMELIB_DOWNLOADS_TS` may not appear anywhere under src/ or src-tauri/src. There is no flag, no
 * dual path and no fallback window; this file names the flag to forbid it and lives under `__tests__`, which the walk skips.
 *
 * What stays: every golden of the four families with its `MANIFEST.json` and `deltas.json` (their provenance is the TS that
 * wrote them, so a golden is never re-recorded from a deleted file, D-11) and the sidecar's client of the Rust queue.
 * `downloads/updateElement.ts` stayed for the TypeScript auto-update caller until 98.2-22 (2026-12-20) deleted that
 * caller with the update check; the Rust queue's `element::build_update_element` builds the element.
 *
 * Never lower a floor or widen an allow-list to turn a red run green.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  assertDeleted,
  findIdentifiers,
  findRollbackFlag,
  walkStripped
} from 'backend/testUtils/infoPortGate'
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
const FORBIDDEN_FLAG = 'GAMELIB_DOWNLOADS_TS'

const CRATE = 'src-tauri/crates/gamelib-downloads'
const GOLDEN = `${CRATE}/tests/fixtures/golden`

/** The four golden families; each carries a `MANIFEST.json` and a `deltas.json`. */
const FAMILIES = ['queue', 'run', 'store', 'watchdog'] as const

const DM = 'src/backend/downloadmanager'
const ORACLE = 'src/backend/testUtils/downloadQueueOracle'

const SPEC: SliceSpec = {
  deleted: [
    `${DM}/__tests__/downloadqueue.test.ts`,
    `${DM}/__tests__/downloadqueueFinished.test.ts`,
    `${DM}/__tests__/installStallWatchdog.test.ts`,
    `${DM}/__tests__/updateElement.test.ts`,
    `${DM}/__tests__/utils.test.ts`,
    `${DM}/downloadqueue.ts`,
    `${DM}/finishedList.ts`,
    `${DM}/installStallWatchdog.ts`,
    `${DM}/stores.ts`,
    `${DM}/updateElement.ts`,
    `${DM}/utils.ts`,
    `${ORACLE}/__tests__/queue.oracle.test.ts`,
    `${ORACLE}/__tests__/run.oracle.test.ts`,
    `${ORACLE}/__tests__/store.oracle.test.ts`,
    `${ORACLE}/__tests__/watchdog.oracle.test.ts`,
    `${ORACLE}/harness.ts`,
    'src/backend/sidecar/downloadQueueFlowRegistration.ts',
    // 98.2-22: the update element's TS builder and its test, unused once the TS auto-update was deleted.
    'src/backend/downloads/__tests__/updateElement.test.ts',
    'src/backend/downloads/updateElement.ts',
    // 93-22: the modules that only re-emitted a Rust run's progress frames for the TS stall watchdog.
    'src/backend/gogrust/progressFrames.ts',
    'src/backend/legendaryrust/progressFrames.ts',
    'src/backend/nilerust/progressFrames.ts',
    'src/backend/storeManagers/steam/session/installProgressFrames.ts'
  ],
  kept: [
    GOLDEN,
    ...FAMILIES.flatMap((family) => [
      `${GOLDEN}/${family}/MANIFEST.json`,
      `${GOLDEN}/${family}/deltas.json`
    ]),
    'src/backend/downloads/queueClient.ts',
    'src-tauri/src/downloads_dispatch.rs',
    `${CRATE}/src/lib.rs`
  ],
  forbiddenIdentifiers: [
    'createDownloadQueue',
    'withStallTimeout',
    'installQueueElement',
    'updateQueueElement',
    'INSTALL_NO_PROGRESS_TIMEOUT_MS'
  ],
  identifierRoot: 'src/backend',
  flag: FORBIDDEN_FLAG,
  manifestSlice: 'downloads',
  channelsFloor: 7
}

describe('downloadPortComplete', () => {
  runSlice(SPEC)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'downloadPortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'downloadPortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'downloadPortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'downloadPortComplete flag walk files',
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

    it('self-test: a planted deleted path is caught', () => {
      expect(() =>
        assertDeleted(['src/backend/downloads/queueClient.ts'])
      ).toThrow(/queueClient\.ts/)
    })

    it.each(SPEC.forbiddenIdentifiers)(
      'self-test: a planted %s is caught, a longer name is not',
      (id) => {
        const files = [
          planted('hit.ts', `export const x = () => ${id}()`),
          planted('longer.ts', `export const y = x${id}Extra`)
        ]
        expect(findIdentifiers(files, [id])).toEqual([`hit.ts: ${id}`])
      }
    )

    it('self-test: a planted flag is caught in code, in a comment and as a longer name, a different flag is not', () => {
      const files = [
        planted('flag.ts', "const on = process.env['GAMELIB_DOWNLOADS_TS']"),
        planted('doc.rs', '// GAMELIB_DOWNLOADS_TS=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_DOWNLOADS_TS_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_SIDELOAD_SLICE']")
      ]
      expect(findRollbackFlag(files, FORBIDDEN_FLAG)).toEqual([
        'flag.ts',
        'doc.rs',
        'longer.ts'
      ])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'download-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_DOWNLOADS_TS']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_DOWNLOADS_TS is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_DOWNLOADS_TS']\n"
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
      const dir = mkdtempSync(join(tmpdir(), 'download-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'downloadPortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/downloadPortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
