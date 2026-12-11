/**
 * The GOG runner oracle (92-06, D-13, D-18): what the deployed TypeScript sends to Rust for each gogdl subcommand on each
 * host platform, recorded as `golden/runner/<case>.json` in the `gamelib-gog` fixtures.
 *
 * Every case drives the real entry point at its call site (`getInstallInfo`, `GOGUser.login`, `GOGGame.install`, ...) over
 * the real `runRunnerCommand` and the real `createRunnerAdapter`, whose `requestRustInvoke` is the scripted transport of
 * `gogOracle/scriptedRunner.ts`. What a golden pins is therefore exactly the `launch_runner_call` request Rust's
 * `call_runner` receives (argv with `--auth-config-path`, env pairs with `GOGDL_CONFIG_PATH`, the runner, the log targets,
 * `logMessagePrefix`, `logSanitizer`, `abortId`, `observe`), the `ExecResult` the call settled with, and the chunks the
 * caller's `onOutput` received. Each reply is a labelled synthetic one (D-05) that ends the flow right after the call: the
 * flows themselves belong to 92-08 through 92-12.
 *
 * The golden shape is `{ family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust }`. 92-13 and 92-14
 * replay it, so change it in both places or neither. `reply` and `delivered` and `result.execResults` are aligned with
 * `runnerCalls`. `result.returned` is what the entry returned (or `{ threw }`).
 *
 * The "redacted log line" of 88 D-14 is Rust's since 88.2-22 (`call_runner.rs` builds and redacts it, gamelib-launch
 * `golden/runner` pins it), so these goldens pin the line's INPUTS: the argv, the env pairs, `logMessagePrefix` and the
 * `logSanitizer` name. 92-14 asserts the seam passes them on.
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens; the default compares. Launch is recorded in 92-10's `golden/launch`.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  withGogOracleProfile,
  type GogOracleProfile,
  type GogOracleProfileOptions,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import type {
  RunnerReply,
  RunnerScriptStep
} from 'backend/testUtils/gogOracle/scriptedRunner'
import type { GogGameInfo } from 'common/types/gog'

const FAMILY = 'runner'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const RUNNER_FLOOR = 1

const APP = '1000000001'

// ---------------------------------------------------------------------------------------------
// Synthetic replies, labelled as such (D-05). None of them is a capture.
// ---------------------------------------------------------------------------------------------

/** Clean exit, nothing printed: the flow under test ends right after the call. */
const NOTHING: RunnerReply = { source: 'synthetic', chunks: [] }

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** A library entry for a made-up title. */
function libraryGame(override: Partial<GogGameInfo> = {}): GogGameInfo {
  return {
    runner: 'gog',
    app_name: APP,
    title: 'Oracle Quest',
    art_cover: '',
    art_square: '',
    folder_name: 'Oracle Quest',
    install: {},
    is_installed: false,
    canRunOffline: false,
    ...override
  }
}

interface RunnerCase {
  /** `<command>--<platform>[--<variant>]` */
  id: string
  platform: OraclePlatform
  /** The entry point under test, as the golden names it. */
  entry: string
  /** What the entry is given and what the profile is seeded with, as the golden records it. */
  input: Record<string, unknown>
  /** The runner script: each step is a labelled synthetic reply. */
  script: readonly RunnerScriptStep[]
  options?: Pick<GogOracleProfileOptions, 'settings' | 'online'>
  /** Seeds the profile (stores, library, credentials) before the entry runs. */
  setup?: (profile: GogOracleProfile) => void
  run: (profile: GogOracleProfile) => Promise<unknown>
}

const CASES: RunnerCase[] = [
  {
    id: 'info--darwin',
    platform: 'darwin',
    entry: 'GOGLibraryManager.getInstallInfo',
    input: {
      appName: APP,
      installPlatform: 'osx',
      loggedIn: true,
      online: true,
      library: [APP]
    },
    script: [{ subcommand: 'info', reply: NOTHING }],
    setup: (profile) => {
      profile.deps.stores.gog.configStore.set('isLoggedIn', true)
      profile.seedLibrary([libraryGame()])
    },
    run: (profile) => profile.gog.getInstallInfo(APP, 'osx')
  }
]

async function recordCase(c: RunnerCase): Promise<void> {
  await withGogOracleProfile(
    async (profile) => {
      profile.scriptRunner(c.script)
      c.setup?.(profile)
      let result: Record<string, unknown>
      try {
        result = { returned: (await c.run(profile)) ?? null }
      } catch (error) {
        result = { threw: profile.normalise(String(error)) }
      }
      profile.rust.expectAllConsumed()
      const recorded = profile.takeRecorded()
      writeOrCompareGolden(FAMILY, c.id, {
        family: FAMILY,
        case: c.id,
        platform: c.platform,
        entry: c.entry,
        input: profile.normaliseValue(c.input),
        reply: recorded.replies,
        runnerCalls: recorded.runnerCalls,
        delivered: recorded.delivered,
        result: {
          ...profile.normaliseValue(result),
          execResults: recorded.execResults
        },
        rust: recorded.rust
      })
    },
    { platform: c.platform, ...c.options }
  )
}

describe('golden/runner: what the TS asks gogdl to do', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, RUNNER_FLOOR)
    assertManifest(FAMILY, ids, RUNNER_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, RUNNER_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })
})
