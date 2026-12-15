/**
 * The nile launch oracle (92.2-10, D-13, D-16, D-18): what the deployed TypeScript does when the Rust launch funnel asks it
 * to launch an Amazon game, recorded as `golden/launch/<case>.json` in the `gamelib-nile` fixtures. 92.2-19 replays the
 * goldens against the Rust nile launch.
 *
 * Every case drives the real `answerFunnelHook` `launch` op, so the real `NileGame.launch` runs the way production reaches
 * it: over the real `buildLaunchHooks`, the real `NileLibraryManager.runRunnerCommand`, the real `createRunnerAdapter` on the
 * scripted transport of `nileOracle/scriptedRunner.ts`, and the call-recording launcher and wine command runner of
 * `nileOracle/launchRig.ts`. No module is mocked: the spies only record and pass through (or answer a seam). Nothing is
 * spawned, no network is reached and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * Replies. 92.2-03 (real nile captures) has not run, so every reply here is built in this file and labelled synthetic
 * (D-05): the game exits cleanly, or fails. `replyNote` says which lines of the TypeScript the reply stands in for.
 *
 * The golden shape is
 *   { family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust, threw, replyNote,
 *     launcherCalls, wineCommands, spawnAsync, statusUpdates, dialogs, bus, logs, writerLines, settingWrites, timeline }
 * `input` is what the case was given (`launch` the funnel frame, `game`, `gameSettings`, `settings`, `launcher`, `knownFix`,
 * `umuId`, `umuInstalled`, and `quirk` when the case pins a recorded oddity of the TS, D-13). `result.returned` is the
 * funnel's `{ launched, rotated }` answer. `runnerCalls` are the `launch_runner_call` requests (the `env` holds only the
 * pairs GameLib added, never a host variable), which carry `wrappers`, `logMessagePrefix` (`Launching <title>`) and
 * `spawnClass: game`.
 *
 * The completed todo `2026-11-28-nile-has-no-override-exe-so-an-amazon-exe-override-launches-nothing` is recorded as parity:
 * every source of an executable override is ignored with one warning and the argv never carries one.
 *
 * `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  withNileLaunchRig,
  type LaunchInput,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome
} from 'backend/testUtils/nileOracle/launchRig'
import type { GameSettings, LaunchOption, WineInstallation } from 'common/types'

const FAMILY = 'launch'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LAUNCH_FLOOR = 1

// ---------------------------------------------------------------------------------------------
// Synthetic replies, labelled as such (D-05). None of them is a capture.
// ---------------------------------------------------------------------------------------------

const isLaunch = (parts: readonly string[]): boolean => parts[0] === 'launch'

/** A nile `launch` that exits cleanly. */
const GAME_EXITED: NileRunnerStep = {
  label: 'synthetic: nile launch exits cleanly',
  match: isLaunch,
  reply: { stdout: '', stderr: '' }
}

const LAUNCH_NOTE =
  'synthetic nile launch answer (D-05): the game exits cleanly; 92.2-03 owns the real launch capture'

interface LaunchCase {
  /** `<variant>` is `<variant>--<platform>`. */
  id: string
  platform: OraclePlatform
  entry: string
  /** A recorded oddity of the TS this case pins (D-13). */
  quirk?: string
  replyNote: string
  rig: Omit<LaunchRigOptions, 'platform'>
  /** Runs after the rig is built and before the entry (writes the files the case needs). */
  prepare?: (rig: LaunchRig) => void
  launch?: LaunchInput
  /** A case with a flow of its own; the default is one funnel `launch`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
}

const launchCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'rig'>
): LaunchCase => ({
  id: `${variant}--${platform}`,
  platform,
  entry: 'answerFunnelHook launch',
  replyNote: LAUNCH_NOTE,
  ...body
})

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** Wine installations that exist nowhere: only their shape and `type` reach the argv. */
const wine = (
  type: WineInstallation['type'],
  bin: string,
  name: string
): WineInstallation => ({ bin, name, type }) as WineInstallation

const CROSSOVER = wine(
  'crossover',
  '/opt/oracle-wine/crossover/bin/wine',
  'CrossOver 24'
)
const PLAIN_WINE = wine('wine', '/opt/oracle-wine/wine/bin/wine', 'Wine 9')
const PROTON = wine('proton', '/opt/oracle-wine/proton/proton', 'Proton 9')

/** The settings an Amazon (Windows) install on a non-Windows host runs with. */
const withWine = (
  wineVersion: WineInstallation,
  more: Partial<GameSettings> = {}
): Partial<GameSettings> => ({
  wineVersion,
  winePrefix: '/opt/oracle-prefix',
  ...more
})

/** What a wine launch's prepare step answers: a prefix variable, so the env shows where wine's output joins. */
const WINE_PREPARED = {
  success: true,
  envVars: { WINEPREFIX: '/opt/oracle-prefix' }
}

const altExe = (executable: string): LaunchOption => ({
  type: 'altExe',
  executable: executable as never
})

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const CASES: LaunchCase[] = [
  launchCase('wine', 'darwin', {
    rig: {
      gameSettings: withWine(CROSSOVER),
      launcher: { prepareWineLaunch: WINE_PREPARED }
    }
  })
]

const caseIds = CASES.map((c) => c.id)

describe('golden/launch', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withNileLaunchRig(
      async (rig) => {
        c.prepare?.(rig)
        const outcome = await (c.run
          ? c.run(rig)
          : rig.launch({ args: [], ...c.launch }))
        await rig.settle()
        rig.caseRig.runner.expectAllConsumed()
        writeOrCompareGolden(
          FAMILY,
          c.id,
          rig.golden({
            family: FAMILY,
            id: c.id,
            platform: c.platform,
            entry: c.entry,
            input: {
              launch: c.launch ?? {},
              game: c.rig.game ?? {},
              gameSettings: c.rig.gameSettings ?? {},
              settings: c.rig.settings ?? {},
              launcher: c.rig.launcher ?? {},
              ...(c.rig.knownFix ? { knownFix: c.rig.knownFix } : {}),
              ...(c.rig.umuId ? { umuId: c.rig.umuId } : {}),
              ...(c.rig.umuInstalled ? { umuInstalled: true } : {}),
              ...(c.quirk ? { quirk: c.quirk } : {})
            },
            outcome,
            replyNote: c.replyNote
          })
        )
      },
      { ...c.rig, platform: c.platform }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, LAUNCH_FLOOR)
    assertManifest(FAMILY, caseIds, LAUNCH_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOOR)
  })
})

// Referenced by the cases a later task adds.
void [PLAIN_WINE, PROTON, altExe, GAME_EXITED]
