/**
 * The GOG launch oracle (92-10, D-13, D-18): what the deployed TypeScript does when the Rust launch funnel asks it to
 * launch a GOG game, recorded as `golden/launch/<case>.json` in the `gamelib-gog` fixtures. 92-24 replays the goldens in
 * `cargo test -p gamelib-gog --test golden_launch`.
 *
 * Every case drives the real `answerFunnelHook` `launch` op, so the real `GOGGame.launch` runs the way production reaches
 * it: over the real `buildLaunchHooks`, the real `runRunnerCommand`, the real `createRunnerAdapter` on the scripted transport
 * of `gogOracle/scriptedRunner.ts`, and the call-recording launcher, process runner and wine command runner of
 * `gogOracle/launchRig.ts`. No module is mocked: the spies only record and pass through (or answer a seam). Nothing is
 * spawned, no network is reached and the case's HOME is a fresh `createFakeHomeProfile()` (D-18).
 *
 * Replies. 92-07 (same wave) owns the launch and comet transcripts, so every reply here is built in this file and labelled
 * synthetic, and `replyNote` says which TS lines the reply stands in for. Comet's credentials come from a synthetic gogdl
 * `auth` reply carrying two sentinel tokens; `guardTokens` writes them as `<TOKEN>` where the comet argv, that reply and the
 * scripted comet chunks hold them, and throws `token leaked into <field>` anywhere else (T-92-45).
 *
 * The golden shape is
 *   { family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust, threw, replyNote,
 *     launcherCalls, wineCommands, spawnAsync, comet, statusUpdates, dialogs, bus, logs, writerLines, storeWrites,
 *     timeline }
 * 92-24 replays it, so change it in both places or neither. `reply`, `runnerCalls` and `delivered` are aligned.
 *   - `input`: what the case was given: `launch` (the funnel frame: launch option, args), `game` (the install seed),
 *     `gameSettings`, `settings`, `user`, `launcher` (what each launcher step answered), `knownFix`, `umuId`, `cometChunks`,
 *     and `quirk` when the case pins a recorded oddity of the TS (D-13) that 92-24 fixes in its own commit.
 *   - `result`: `{ returned, execResults }`: the funnel's `{ launched, rotated }` answer and what each runner call settled
 *     with; `threw` is the error text or `null` (the funnel itself turns a manager's exception into `launched: false`).
 *   - `runnerCalls`: the `launch_runner_call` requests, `commandParts` starting `--auth-config-path <file>`, then the
 *     subcommand; `env` holds only the pairs GameLib added (never a host variable).
 *   - `comet`: `{ spawn: { cmd, argv, id }, lines, unregister, kill, writer }`: the helper started before the game call,
 *     every line its log received (after the TS redaction), whether it was unregistered and killed afterwards, and the
 *     log writer it asked for.
 *   - `launcherCalls`, `wineCommands`, `spawnAsync`: the launcher steps, the wine commands and the `spawnAsync` calls, in
 *     order. `statusUpdates`, `dialogs` and `bus` are what reached the renderer. `logs` carry the timeline length they were
 *     written at. `writerLines` are the lines a log writer sent. `timeline` is one ordered list across all of it.
 *
 * Quirks recorded as they are (D-13), owed to 92-24: (a) stderr containing `deploy has succeeded` shows "Mod deploy failed"
 * and answers launched `true` with no game call; (b) comet's redaction works per chunk, so a token split across two chunks
 * reaches the comet log; (c) comet is killed only after the game call resolves (no `finally`), so a rejected call leaves it
 * running until quit; (d) REDmod's stdout goes to gamelib.log at Info and "No mods selected" has no GOG prefix.
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import type { RunnerScriptStep } from 'backend/testUtils/gogOracle/scriptedRunner'
import {
  guardTokens,
  withGogLaunchRig,
  type LaunchInput,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome,
  type TokenSplit
} from 'backend/testUtils/gogOracle/launchRig'

const FAMILY = 'launch'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const LAUNCH_FLOOR = 1

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

// ---------------------------------------------------------------------------------------------
// Synthetic replies, labelled as such (D-05). None of them is a capture.
// ---------------------------------------------------------------------------------------------

/** Clean exit, nothing printed. */
const GAME_EXITED: RunnerScriptStep['reply'] = {
  source: 'synthetic',
  chunks: [],
  exit: { code: 0, signal: null }
}

const LAUNCH_NOTE =
  'synthetic gogdl launch answer (D-05): the game exits cleanly; 92-07 owns the real launch capture'

interface LaunchCase {
  /** `<variant>` is `launch--<platform>--<variant>` unless the id carries its own prefix. */
  id: string
  platform: OraclePlatform
  /** The entry point under test, as the golden names it. */
  entry: string
  /** A recorded oddity of the TS this case pins (D-13). */
  quirk?: string
  /** Which reply it is, in words. */
  replyNote: string
  rig: Omit<LaunchRigOptions, 'platform'>
  runner: readonly RunnerScriptStep[]
  rust?: Readonly<Record<string, (args: unknown[]) => unknown>>
  launch?: LaunchInput
  /** A case with a flow of its own; the default is one funnel `launch`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
  splits?: readonly TokenSplit[]
}

const launchCase = (
  variant: string,
  platform: OraclePlatform,
  body: Partial<LaunchCase> & Pick<LaunchCase, 'rig'>
): LaunchCase => ({
  id: `launch--${platform}--${variant}`,
  platform,
  entry: 'answerFunnelHook launch',
  replyNote: LAUNCH_NOTE,
  runner: [{ subcommand: 'launch', reply: GAME_EXITED }],
  ...body
})

const CASES: LaunchCase[] = [
  // The tracer: one native-mac launch argv. An `osx` install runs natively, so there is no wine step, no wrapper and no
  // comet (no stored user): the one gogdl `launch` call is the whole story.
  launchCase('native', 'darwin', {
    rig: { game: { platform: 'osx' } }
  })
]

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

async function recordCase(c: LaunchCase): Promise<void> {
  await withGogLaunchRig(
    async (rig) => {
      rig.script(c.runner)
      if (c.rust) rig.scriptRust(c.rust)
      const outcome = c.run ? await c.run(rig) : await rig.launch(c.launch)
      await rig.settle()
      const recorded = rig.record()
      const { profile } = rig
      profile.rust.expectAllConsumed()
      const input = profile.normaliseValue({
        launch: c.launch ?? {},
        game: c.rig.game ?? {},
        gameSettings: c.rig.gameSettings ?? {},
        settings: c.rig.settings ?? {},
        user: c.rig.user === true,
        launcher: c.rig.launcher ?? {},
        ...(c.rig.knownFix ? { knownFix: c.rig.knownFix } : {}),
        ...(c.rig.umuId ? { umuId: c.rig.umuId } : {}),
        ...(c.rig.cometChunks ? { cometChunks: c.rig.cometChunks } : {}),
        ...(c.quirk ? { quirk: c.quirk } : {})
      })
      const { execResults, ...rest } = recorded
      const body = {
        family: FAMILY,
        case: c.id,
        platform: c.platform,
        entry: c.entry,
        input,
        reply: rest.reply,
        runnerCalls: rest.runnerCalls,
        delivered: rest.delivered,
        result: { returned: outcome.answer ?? null, execResults },
        rust: rest.rust,
        threw: outcome.threw ?? null,
        replyNote: c.replyNote,
        launcherCalls: rest.launcherCalls,
        wineCommands: rest.wineCommands,
        spawnAsync: rest.spawnAsync,
        comet: rest.comet,
        statusUpdates: rest.statusUpdates,
        dialogs: rest.dialogs,
        bus: rest.bus,
        logs: rest.logs,
        writerLines: rest.writerLines,
        storeWrites: rest.storeWrites,
        timeline: rest.timeline
      }
      writeOrCompareGolden(FAMILY, c.id, guardTokens(body, c.splits))
    },
    { ...c.rig, platform: c.platform }
  )
}

describe('golden/launch: what GOGGame.launch does for the Rust launch funnel', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, LAUNCH_FLOOR)
    assertManifest(FAMILY, ids, LAUNCH_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })
})
