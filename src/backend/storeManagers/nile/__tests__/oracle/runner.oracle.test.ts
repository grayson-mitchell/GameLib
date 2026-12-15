/**
 * The nile runner oracle (92.2-04, D-13, D-15, D-18): what nile is asked to run.
 *
 * Every case drives the real TypeScript entry that sends a nile subcommand, through the real
 * `runRunnerCommand` and the real `createRunnerAdapter`, over a scripted `requestRustInvoke`, and records the
 * exact `launch_runner_call` request (argv, the `NILE_CONFIG_PATH` env, `logMessagePrefix`, `logSanitizer`,
 * `abortId`, `observe`) as a golden `runner/<case>.json` under the gamelib-nile fixtures. No expected value is
 * typed by hand: `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens from the TypeScript and the default run
 * compares, so a hand edit of a golden fails.
 *
 * Each case runs on a fresh `withNileOracleProfile` (two-profile rule, the isolated arm) on an injected
 * platform. The replies are labelled synthetic: they only end each flow right after the call (the flows
 * themselves are 92.2-06 to 92.2-08), so what is pinned is the request. Case ids are `<what>--<platform>`.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  createNileCaseRig,
  nileGolden,
  settle,
  type NileCaseRig,
  type NileRunnerStep
} from 'backend/testUtils/nileOracle/scriptedRunner'
import type { AppSettings } from 'common/types'
import { getNileVersion } from 'backend/utils/helperBinaries'

const FAMILY = 'runner'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 3

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

interface RunnerCase {
  /** The case id without its platform suffix. */
  name: string
  /** The entry driven, as `Class.method`. */
  entry: string
  input: unknown
  /** The labelled synthetic reply (or replies) that end the flow right after the call. */
  script: readonly NileRunnerStep[]
  /** Seed files under the nile config dir. */
  seed?: Record<string, string>
  settings?: Partial<AppSettings>
  drive(rig: NileCaseRig): Promise<unknown>
}

const CASES: RunnerCase[] = [
  {
    name: 'version',
    entry: 'getNileVersion',
    input: {},
    script: [
      {
        label: 'synthetic: nile prints its version on stdout',
        argv: ['--version'],
        reply: { stdout: '1.2.0', stderr: '' }
      }
    ],
    drive: (rig) => getNileVersion(rig.deps)
  }
]

const caseIds = CASES.flatMap((c) => PLATFORMS.map((p) => `${c.name}--${p}`))

describe('golden/runner', () => {
  it.each(
    CASES.flatMap((c) =>
      PLATFORMS.map(
        (platform) => [`${c.name}--${platform}`, c, platform] as const
      )
    )
  )('%s', async (caseId, c, platform) => {
    await withNileOracleProfile(
      async (profile) => {
        const rig = createNileCaseRig(profile, c.script, {
          settings: c.settings
        })
        const result = await settle(() => c.drive(rig))
        rig.runner.expectAllConsumed()
        writeOrCompareGolden(
          FAMILY,
          caseId,
          nileGolden(
            profile,
            rig,
            { family: FAMILY, caseId, entry: c.entry, input: c.input },
            result
          )
        )
      },
      { platform, seed: c.seed }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR)
    assertManifest(FAMILY, caseIds, CASE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
