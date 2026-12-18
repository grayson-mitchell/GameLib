/**
 * Records what the TypeScript runner handlers answered (Phase 98.1, 98.1-11: `getLegendaryVersion`, `syncSaves`,
 * `getAchievements`, `getPlaytimeFromRunner`), for the Rust replay in `src-tauri/src/runner_misc_native.rs` and the
 * `legendary_version` op. One golden per case under `src-tauri/crates/gamelib-app/tests/fixtures/golden/runner_misc/`,
 * written with `GAMELIB_WRITE_RUNNER_MISC_GOLDEN=1` and compared otherwise.
 *
 * Each case drives the real registered handler over the real router games. Only what they reach is scripted: the
 * `rustInvoke` answers, the settings, the online flag and the `legendary --version` run. The golden holds the
 * arguments, those scripted answers, the ops called with their arguments, and the reply the renderer received
 * (`wire`: whether the sidecar's argument schema let the call reach the handler at all).
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type GoldenOptions
} from 'backend/testUtils/goldenIo'
import * as logger from 'backend/logger'
import { GogRouterGame } from 'backend/storeManagers/gog/router/gogRouterGame'
import { LegendaryRouterGame } from 'backend/storeManagers/legendary/router/legendaryRouterGame'
import { NileRouterGame } from 'backend/storeManagers/nile/router/nileRouterGame'
import { SideloadRouterGame } from 'backend/storeManagers/sideload/router/sideloadRouterGame'
import { syncSaves as steamSyncSaves } from 'backend/storeManagers/steam/gameMaintenance'
import { registerRunnerMiscFlows } from '../runnerMiscFlowRegistration'
import { validateInbound } from '../ipcValidation'

const FAMILY = 'runner_misc'

const OPTIONS: GoldenOptions = {
  root: join(
    __dirname,
    '..',
    '..',
    '..',
    '..',
    'src-tauri',
    'crates',
    'gamelib-app',
    'tests',
    'fixtures'
  ),
  mode:
    process.env.GAMELIB_WRITE_RUNNER_MISC_GOLDEN === '1' ? 'write' : 'compare'
}

type Channel =
  | 'getLegendaryVersion'
  | 'syncSaves'
  | 'getAchievements'
  | 'getPlaytimeFromRunner'

/** What one `legendary --version` run answers, or `throws` for a run that could not start. */
type Probe =
  | { code: number; stdout: string; timedOut: boolean }
  | { throws: true }

interface Script {
  settings?: { disablePlaytimeSync?: boolean }
  online?: boolean
  /** `rustInvoke` answers by op; `{ reject }` is a refused call. */
  answers?: Record<string, unknown>
  probe?: Probe
}

interface Case extends Script {
  id: string
  channel: Channel
  args: unknown[]
}

const APP = 'the.game'
const OTHER_RUNNERS = ['legendary', 'nile', 'sideload', 'steam']
const ALL_RUNNERS = ['gog', ...OTHER_RUNNERS]
const EPIC = 'launch_epic_service_offline'

const playtime = (id: string, runner: string, script: Script = {}): Case => ({
  id: `playtime-${id}`,
  channel: 'getPlaytimeFromRunner',
  args: [runner, APP],
  ...script
})

const achievements = (
  id: string,
  runner: string,
  rest: unknown[],
  script: Script = {}
): Case => ({
  id: `achievements-${id}`,
  channel: 'getAchievements',
  args: [APP, runner, ...rest],
  ...script
})

const sync = (
  id: string,
  runner: string,
  request: Record<string, unknown>,
  script: Script = {}
): Case => ({
  id: `sync-${id}`,
  channel: 'syncSaves',
  args: [{ path: '/saves/dir', appName: APP, runner, ...request }],
  ...script
})

const version = (id: string, probe: Probe): Case => ({
  id: `version-${id}`,
  channel: 'getLegendaryVersion',
  args: [],
  probe
})

const printed = (stdout: string): Probe => ({
  code: 0,
  stdout,
  timedOut: false
})

const ACHIEVEMENTS = [{ achievement_id: '1', name: 'First' }]
const SAMPLE = 'legendary version "0.20.33", codename "Undue Alarm"'
const up = { [EPIC]: false }
const UP_AND_ANSWERING = {
  ...up,
  legendary_sync_saves: 'legendary synced',
  gog_sync_saves: 'gogdl synced'
}

const CASES: Case[] = [
  playtime('gog-number', 'gog', { answers: { gog_playtime_get: 125 } }),
  playtime('gog-zero', 'gog', { answers: { gog_playtime_get: 0 } }),
  playtime('gog-null', 'gog', { answers: { gog_playtime_get: null } }),
  playtime('gog-rejected', 'gog', {
    answers: { gog_playtime_get: { reject: 'gog_playtime_get:not-ready' } }
  }),
  playtime('gog-disabled', 'gog', {
    settings: { disablePlaytimeSync: true },
    answers: { gog_playtime_get: 125 }
  }),
  playtime('legendary-disabled', 'legendary', {
    settings: { disablePlaytimeSync: true }
  }),
  ...OTHER_RUNNERS.map((runner) => playtime(runner, runner)),

  achievements('gog-no-lang', 'gog', [], {
    answers: { gog_achievements: ACHIEVEMENTS }
  }),
  achievements('gog-lang', 'gog', ['de-DE'], {
    answers: { gog_achievements: ACHIEVEMENTS }
  }),
  achievements('gog-null-lang', 'gog', [null], {
    answers: { gog_achievements: [] }
  }),
  achievements('gog-rejected', 'gog', [], {
    answers: { gog_achievements: { reject: 'gog_achievements:not-ready' } }
  }),
  ...OTHER_RUNNERS.map((runner) => achievements(runner, runner, [])),

  sync(
    'legendary-epic-offline',
    'legendary',
    { arg: '--skip-upload' },
    {
      online: true,
      answers: { [EPIC]: true }
    }
  ),
  sync(
    'legendary-epic-and-app-offline',
    'legendary',
    { arg: '--skip-upload' },
    { online: false, answers: { [EPIC]: true } }
  ),
  ...ALL_RUNNERS.map((runner) =>
    sync(
      `${runner}-app-offline`,
      runner,
      { arg: '--skip-upload' },
      { online: false, answers: up }
    )
  ),
  ...ALL_RUNNERS.map((runner) =>
    sync(
      `${runner}-online`,
      runner,
      { arg: '--force-download' },
      { online: true, answers: UP_AND_ANSWERING }
    )
  ),
  sync('legendary-no-arg', 'legendary', {}, { answers: UP_AND_ANSWERING }),
  sync('gog-no-arg', 'gog', {}, { answers: UP_AND_ANSWERING }),
  sync(
    'legendary-empty-path',
    'legendary',
    { arg: '--skip-download', path: '' },
    { answers: UP_AND_ANSWERING }
  ),
  sync(
    'legendary-rejected',
    'legendary',
    { arg: '--skip-upload' },
    {
      answers: {
        ...up,
        legendary_sync_saves: { reject: 'legendary_sync_saves:not-ready' }
      }
    }
  ),

  version('sample', printed(`${SAMPLE}\n`)),
  version(
    'among-other-lines',
    printed(`[cli] INFO: starting\n${SAMPLE}\n\ntrailing\n`)
  ),
  version('crlf', printed(`${SAMPLE}\r\n`)),
  version('empty-version', printed('legendary version "", codename "X"\n')),
  version('empty-codename', printed('legendary version "1.0", codename ""\n')),
  version(
    'lettered-version',
    printed('legendary version "1.0rc", codename "X"\n')
  ),
  version('one-quoted-word', printed('legendary version "1.0"\n')),
  version('text-after-codename', printed(`${SAMPLE} (snap)\n`)),
  version('unparsable', printed('command not found\n')),
  version('empty-output', printed('')),
  version('non-zero-exit', { code: 1, stdout: SAMPLE, timedOut: false }),
  version('timeout', { code: 0, stdout: SAMPLE, timedOut: true }),
  version('failed-start', { throws: true })
]

/**
 * Channels Rust serves: the TypeScript handler is gone, so their goldens are frozen and only the Rust replay reads them.
 * Listed by name, so a handler that goes missing for another reason still fails.
 */
const NATIVE: Channel[] = ['getPlaytimeFromRunner']

/** The fewest cases the family may hold: lowering the manifest's floor alone cannot weaken this. */
const FLOOR = 47

type Handler = (event: unknown, ...args: unknown[]) => unknown

/** `value` as the sidecar puts it on the wire: an `undefined` result is a reply with no value, `null` in the renderer. */
function onTheWire(value: unknown): unknown {
  const sent = JSON.parse(JSON.stringify({ value })) as { value?: unknown }
  return sent.value ?? null
}

/** Runs one case through the real handler and the real router games. */
async function record(testCase: Case): Promise<Record<string, unknown>> {
  const calls: unknown[][] = []
  const requestRustInvoke = async (op: string, args: unknown[]) => {
    calls.push([op, ...(onTheWire(args) as unknown[])])
    const answer = testCase.answers?.[op] as { reject?: string } | undefined
    if (answer === undefined && !(testCase.answers && op in testCase.answers)) {
      throw new Error(`unscripted op ${op}`)
    }
    if (answer && typeof answer === 'object' && answer.reject) {
      throw new Error(answer.reject)
    }
    return answer
  }
  let probeOptions: unknown
  const runner = {
    run: async (_bin: string, argv: string[], options: unknown) => {
      calls.push(['legendary_version'])
      probeOptions = { argv, options }
      const probe = testCase.probe
      if (!probe || 'throws' in probe) throw new Error('spawn ENOENT')
      return { ...probe, stderr: '' }
    }
  }
  const config = {
    getSettings: () => ({
      altLegendaryBin: '/opt/alt/legendary',
      ...testCase.settings
    })
  }
  const deps = {
    requestRustInvoke,
    runner,
    config,
    paths: { publicDir: '/nowhere' },
    onlineMonitor: { isOnline: () => testCase.online ?? true }
  }
  const game = (Game: new (app: string, deps: never) => unknown) => ({
    getGame: (appName: string) => new Game(appName, deps as never)
  })
  const handlers = new Map<string, Handler>()
  registerRunnerMiscFlows({
    ...deps,
    ipc: {
      handle: (channel: string, handler: Handler) =>
        handlers.set(channel, handler)
    },
    managers: {
      library: {
        gog: game(GogRouterGame),
        legendary: game(LegendaryRouterGame),
        nile: game(NileRouterGame),
        sideload: game(SideloadRouterGame),
        steam: {
          getGame: (appId: string) => ({
            syncSaves: (arg: string, path: string) =>
              steamSyncSaves({ appId } as never, arg, path)
          })
        }
      }
    }
  } as never)

  const handler = handlers.get(testCase.channel)
  if (!handler) throw new Error(`${testCase.channel} is not registered`)
  let outcome: Record<string, unknown>
  try {
    const reply = await handler(undefined, ...structuredClone(testCase.args))
    outcome = { reply: onTheWire(reply) }
  } catch (error) {
    outcome = { error: (error as Error).message }
  }
  return {
    channel: testCase.channel,
    args: testCase.args,
    settings: testCase.settings ?? {},
    online: testCase.online ?? true,
    answers: testCase.answers ?? {},
    ...(testCase.probe ? { probe: testCase.probe } : {}),
    ...(probeOptions ? { probed: probeOptions } : {}),
    calls,
    ...outcome,
    wire: validateInbound(testCase.channel, 'invoke', testCase.args).ok
      ? 'accepted'
      : 'refused'
  }
}

describe('runner handlers oracle (98.1-11)', () => {
  beforeEach(() => {
    for (const level of ['logInfo', 'logWarning', 'logError'] as const) {
      jest.spyOn(logger, level).mockImplementation(() => undefined)
    }
  })

  const live = CASES.filter((testCase) => !NATIVE.includes(testCase.channel))

  it.each(live.map((testCase) => [testCase.id, testCase] as const))(
    '%s',
    async (id, testCase) => {
      const golden = await record(testCase)
      writeOrCompareGolden(FAMILY, id, golden, OPTIONS)
    }
  )

  it('holds one golden per case, at or above the floor', () => {
    const ids = CASES.map((testCase) => testCase.id)
    syncManifest(FAMILY, ids, FLOOR, OPTIONS)
    assertManifest(FAMILY, ids, FLOOR, OPTIONS)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, FLOOR, OPTIONS)
  })
})
