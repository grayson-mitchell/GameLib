/**
 * Phase 92.3 delete gate for the TypeScript sign-in probe (92.3-19, D-19, D-20), built on `runSlice` from
 * `backend/testUtils/portSliceGate` as `nilePortComplete.test.ts` is. Since 92.3-14 the shell's sign-in owner
 * (`signin_dispatch.rs`, the `gamelib-signin` crate) owns the boot probe pass, the per-store epochs, the outcome map and
 * every verdict, and since 92.3-18 nothing that imported the TypeScript modules exists. The old TypeScript (the whole
 * `signInProbe/` tree with its unit tests and oracles, `utils/boundedOutputCapture.ts`, `testUtils/testSignInProbe.ts`)
 * is deleted, together with the `sign-in-probe-state` boot step and the `signInProbe` and `ManagerDeps.signIn` fields.
 * The describe fails if a deleted file comes back, a deleted identifier is named in non-test code under src/backend, a TS
 * `ipc.handle` or `ipc.on` registers the `signin` slice's native channel, or the rollback flag string appears under src/
 * or src-tauri/src.
 *
 * D-13 and D-39 no rollback: `GAMELIB_SIGNIN_TS` may not appear anywhere under src/ or src-tauri/src. There is no flag, no
 * dual path and no fallback window; this file names the flag to forbid it and lives under `__tests__`, which the walk
 * skips.
 *
 * What stays: every golden of the four `gamelib-signin` families (epochs, outcomes, pass, verdict) with each `MANIFEST.json`
 * (the family has no `deltas.json`), because a golden's provenance is the TypeScript that wrote it and is never re-recorded
 * from a deleted file; `testUtils/goldenIo.ts`, relocated here because the safety census oracle still compares its goldens
 * through it; `signin_dispatch.rs`; and `common/signInState.ts`, the shared outcome types the renderer reads.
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
const FORBIDDEN_FLAG = 'GAMELIB_SIGNIN_TS'

const GOLDEN = 'src-tauri/crates/gamelib-signin/tests/fixtures/golden'

/** The four golden families of the crate; none carries a `deltas.json`, each a `MANIFEST.json`. */
const FAMILIES = ['epochs', 'outcomes', 'pass', 'verdict'] as const

const SPEC: SliceSpec = {
  deleted: [
    'src/backend/signInProbe/__tests__/classify.test.ts',
    'src/backend/signInProbe/__tests__/dismissBackstop.test.ts',
    'src/backend/signInProbe/__tests__/fakeFlagStore.ts',
    'src/backend/signInProbe/__tests__/oracle/goldenIo.ts',
    'src/backend/signInProbe/__tests__/oracle/nileClassify.oracle.test.ts',
    'src/backend/signInProbe/__tests__/oracle/signInVectors.oracle.test.ts',
    'src/backend/signInProbe/__tests__/outcomes.test.ts',
    'src/backend/signInProbe/__tests__/pass.test.ts',
    'src/backend/signInProbe/__tests__/runnerProbes.test.ts',
    'src/backend/signInProbe/__tests__/verdict.test.ts',
    'src/backend/signInProbe/classify.ts',
    'src/backend/signInProbe/outcomes.ts',
    'src/backend/signInProbe/pass.ts',
    'src/backend/signInProbe/runnerProbes.ts',
    'src/backend/signInProbe/sessionEpoch.ts',
    'src/backend/signInProbe/verdict.ts',
    'src/backend/utils/boundedOutputCapture.ts',
    'src/backend/testUtils/testSignInProbe.ts'
  ],
  kept: [
    GOLDEN,
    ...FAMILIES.map((family) => `${GOLDEN}/${family}/MANIFEST.json`),
    'src/backend/testUtils/goldenIo.ts',
    'src/common/signInState.ts',
    'src-tauri/src/signin_dispatch.rs'
  ],
  forbiddenIdentifiers: [
    'createSignInProbePass',
    'createSignInProbeOutcomes',
    'createSignInEpochs',
    'SignInProbeOutcomes',
    'SignInProbePass',
    'SignInProbeServices',
    'SignInEpochs',
    'applySignInVerdict',
    'classifyLegendaryStatus',
    'classifyGogdlAuth',
    'classifyNileOutput',
    'classifyNileLibrarySync',
    'probeLegendarySession',
    'probeNileSession',
    'probeGogSession',
    'runSignInProbePass',
    'boundedSignInProbe',
    'createTestSignInProbe'
  ],
  identifierRoot: 'src/backend',
  flag: FORBIDDEN_FLAG,
  manifestSlice: 'signin',
  channelsFloor: 1
}

describe('signInPortComplete', () => {
  runSlice(SPEC)
})

describe('noRollbackFlag', () => {
  it('anti-vacuity: the walks read real trees', () => {
    assertAtOrAboveFloor(
      'signInPortComplete src and meta files',
      tsWalk.count,
      SCANNED_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'signInPortComplete src-tauri/src files',
      rustWalk.count,
      RUST_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'signInPortComplete src/backend files',
      tsWalk.files.filter((f) => f.path.startsWith('src/backend/')).length,
      BACKEND_FILES_FLOOR
    )
    assertAtOrAboveFloor(
      'signInPortComplete flag walk files',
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
        planted('flag.ts', "const on = process.env['GAMELIB_SIGNIN_TS']"),
        planted('doc.rs', '// GAMELIB_SIGNIN_TS=0 falls back'),
        planted('longer.ts', "process.env['GAMELIB_SIGNIN_TS_SWITCH']"),
        planted('other.ts', "process.env['GAMELIB_INFO_SLICE']")
      ]
      expect(findRollbackFlag(files, FORBIDDEN_FLAG)).toEqual([
        'flag.ts',
        'doc.rs',
        'longer.ts'
      ])
    })

    it('self-test: a planted tree holding the flag string is walked and the scan returns it', () => {
      const dir = mkdtempSync(join(tmpdir(), 'signin-port-complete-'))
      try {
        mkdirSync(join(dir, 'src', 'backend', '__tests__'), { recursive: true })
        mkdirSync(join(dir, 'src-tauri', 'src'), { recursive: true })
        writeFileSync(
          join(dir, 'src', 'backend', 'a.ts'),
          "export const a = process.env['GAMELIB_SIGNIN_TS']\n"
        )
        writeFileSync(
          join(dir, 'src-tauri', 'src', 'b.rs'),
          '// GAMELIB_SIGNIN_TS is the old switch\nfn b() {}\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', 'clean.ts'),
          'export const clean = 1\n'
        )
        writeFileSync(
          join(dir, 'src', 'backend', '__tests__', 'gate.ts'),
          "process.env['GAMELIB_SIGNIN_TS']\n"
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
      const dir = mkdtempSync(join(tmpdir(), 'signin-port-complete-'))
      try {
        const walk = walkStripped(['src', 'src-tauri/src'], { base: dir })
        expect(walk.count).toBe(0)
        expect(findRollbackFlag(walk.files, FORBIDDEN_FLAG)).toEqual([])
        expect(() =>
          assertAtOrAboveFloor(
            'signInPortComplete flag walk files',
            walk.count,
            SCANNED_FILES_FLOOR
          )
        ).toThrow(/signInPortComplete flag walk files/)
      } finally {
        rmSync(dir, { recursive: true, force: true })
      }
    })
  })
})
