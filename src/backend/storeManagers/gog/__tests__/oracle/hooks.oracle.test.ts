/**
 * The GOG hooks oracle (92-10, D-13, D-18): what the deployed TypeScript answers when the Rust launch funnel calls
 * `launchManagerCall` with a GOG op, recorded as `golden/hooks/<case>.json` in the `gamelib-gog` fixtures. 92-26 replays the
 * goldens against its `GogHooks` in `cargo test -p gamelib-gog --test golden_hooks`.
 *
 * Every case calls the handler the real `registerLaunchManagerHooks` registers (over a recording ipc with only `handle`),
 * with `[op, payload]` as the shell sends it, so the frame is validated twice as it is in production and the op reaches the
 * real `answerFunnelHook`, the real `GOGGame`, the real `buildLaunchHooks` and the real GOG presence module. The runner
 * transport, the HTTP seam, the launcher, the process runner and the log spies are those of `gogOracle/launchRig.ts` (the
 * same rig `golden/launch` runs over). Nothing is spawned and no network is reached (D-18).
 *
 * Replies are built here and labelled synthetic (D-05); credentials come from a synthetic gogdl `auth` reply carrying two
 * sentinel tokens, which `guardTokens` writes as `<TOKEN>` in that reply (and throws on anywhere else, T-92-45).
 *
 * The golden shape is the one `golden/launch` documents (`launch.oracle.test.ts`), with `entry` `launchManagerCall <op>`,
 * `input` `{ op, payload, ... }` (the frame as sent, then what the profile was seeded with), `result.returned` the op's
 * answer and `threw` the refusal or error text. `http` carries the exchanges in the shape Rust's `Replay` reads, so a
 * presence or playtime POST is pinned with its body (the `game_id`, the session). Presence, playtime and save-sync
 * internals belong to 92-12's families; this one pins only what each op answers on the wire.
 *
 * `update_gog_playtime` has no path that rejects the call: a failed post is queued and logged, and the op answers `true`.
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
import type { HttpScriptStep } from 'backend/testUtils/gogOracle/scriptedHttp'
import {
  AUTH_REPLY_STDOUT,
  guardTokens,
  LAUNCH_APP,
  withGogLaunchRig,
  type LaunchRig,
  type LaunchRigOptions,
  type Outcome
} from 'backend/testUtils/gogOracle/launchRig'
import type { GameSettings, WineInstallation } from 'common/types'
import { RUST_ENGINE_LAUNCH_SETTINGS_GET } from 'common/types/sidecarTransport'

const FAMILY = 'hooks'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const HOOKS_FLOOR = 29

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

/** The sessions a playtime post is given: an instant and the one two and a half minutes later. */
const SESSION_START = '2026-12-11T11:50:00.000Z'
const SESSION_END = '2026-12-11T11:52:30.000Z'

const CROSSOVER = {
  bin: '/opt/oracle-wine/crossover/bin/wine',
  name: 'CrossOver 24',
  type: 'crossover'
} as WineInstallation

const WINDOWS_SETTINGS: Partial<GameSettings> = { wineVersion: CROSSOVER }

type RustScript = Readonly<Record<string, (args: unknown[]) => unknown>>

interface HookCase {
  /** `<op>--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  op: string
  /** The op the frame carries (a `refusal` case carries a forged one) and its payload. */
  payload: unknown
  replyNote: string
  rig: Omit<LaunchRigOptions, 'platform'>
  runner?: readonly RunnerScriptStep[]
  http?: readonly HttpScriptStep[]
  rust?: RustScript
  /** Runs after the rig is scripted and before the call. */
  prepare?: (rig: LaunchRig) => void
  /** A case with a flow of its own; the default is the one `launchManagerCall`. */
  run?: (rig: LaunchRig) => Promise<Outcome>
  /** What the profile's presence module was left holding, for the golden's `input`. */
  note?: Record<string, unknown>
}

// ---------------------------------------------------------------------------------------------
// Payloads and replies
// ---------------------------------------------------------------------------------------------

const game = { runner: 'gog', appName: LAUNCH_APP }

const launchPayload = (log: { disabled: boolean; rotate: boolean }) => ({
  ...game,
  log: {
    target: { kind: 'game', ...game, type: 'launch' },
    ...log
  }
})

const NOTE_NONE = 'no gogdl or HTTP answer: the op answers from the library'
const NOTE_AUTH =
  'synthetic gogdl auth answer (credentials with sentinel tokens, D-05)'
const NOTE_LAUNCH =
  'synthetic gogdl launch answer: the game exits cleanly (D-05)'

const authStep = (): RunnerScriptStep => ({
  subcommand: 'auth',
  reply: {
    source: 'synthetic',
    chunks: [{ pipe: 'stdout', text: AUTH_REPLY_STDOUT }],
    exit: { code: 0, signal: null }
  }
})

const exited = (subcommand: string, stdout = ''): RunnerScriptStep => ({
  subcommand,
  reply: {
    source: 'synthetic',
    chunks: stdout === '' ? [] : [{ pipe: 'stdout', text: stdout }],
    exit: { code: 0, signal: null }
  }
})

const PRESENCE_URL = 'https://presence.gog.com/users/%3CUSER_ID%3E/status'
const SESSIONS_URL = `https://gameplay.gog.com/games/${LAUNCH_APP}/users/%3CGALAXY_USER_ID%3E/sessions`

const post = (url: string, status: number): HttpScriptStep => ({
  method: 'POST',
  url,
  status,
  headers: { 'content-type': 'application/json' },
  body: '',
  synthetic: true
})

const hookCase = (
  op: string,
  platform: OraclePlatform,
  variant: string,
  body: Partial<HookCase> & Pick<HookCase, 'rig'>
): HookCase => ({
  id: `${op}--${platform}--${variant}`,
  platform,
  op,
  payload: game,
  replyNote: NOTE_NONE,
  ...body
})

const NATIVE_MAC = { platform: 'osx' } as const
const WINDOWS = { platform: 'windows' } as const

/** `runRunnerCommand` rejecting for the one subcommand `reject`, and answering every other call as it was scripted. */
async function withRunnerRejecting<T>(
  rig: LaunchRig,
  reject: string,
  run: () => Promise<T>
): Promise<T> {
  const { gog } = rig.profile
  const original = gog.runRunnerCommand.bind(gog)
  const spy = jest
    .spyOn(gog, 'runRunnerCommand')
    .mockImplementation((parts, options) =>
      parts[0] === reject
        ? Promise.reject(new Error(`synthetic ${reject} rejection`))
        : original(parts, options)
    )
  try {
    return await run()
  } finally {
    spy.mockRestore()
  }
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const FACTS_CASES: HookCase[] = [
  hookCase('launch_facts', 'darwin', 'osx-native', {
    rig: { game: NATIVE_MAC, gameSettings: { verboseLogs: true } }
  }),
  hookCase('launch_facts', 'darwin', 'windows-install', {
    rig: { game: WINDOWS, gameSettings: WINDOWS_SETTINGS }
  }),
  hookCase('launch_facts', 'linux', 'linux-native', {
    rig: { game: { platform: 'linux' } }
  }),
  hookCase('launch_facts', 'linux', 'windows-install', {
    rig: { game: WINDOWS, gameSettings: WINDOWS_SETTINGS }
  }),
  hookCase('launch_facts', 'win32', 'windows-install', {
    rig: { game: WINDOWS }
  }),
  hookCase('launch_facts', 'darwin', 'global-flags-on', {
    rig: {
      game: NATIVE_MAC,
      settings: {
        minimizeOnLaunch: true,
        noTrayIcon: true,
        disableLogs: true,
        disablePlaytimeSync: true
      }
    }
  }),
  hookCase('launch_facts', 'darwin', 'cli-no-gui', {
    rig: { game: NATIVE_MAC, cliNoGui: true }
  })
]

const TITLE_CASES: HookCase[] = [
  hookCase('game_title', 'darwin', 'installed', {
    rig: { game: NATIVE_MAC }
  }),
  hookCase('game_title', 'darwin', 'unknown-app', {
    // The library holds no such game: the manager answers an empty title and the app name is the fallback.
    rig: { game: NATIVE_MAC },
    payload: { runner: 'gog', appName: '9999999999' }
  })
]

const LAUNCH_CASES: HookCase[] = [
  hookCase('launch', 'darwin', 'launched', {
    rig: { game: NATIVE_MAC },
    payload: launchPayload({ disabled: false, rotate: true }),
    replyNote: NOTE_LAUNCH,
    runner: [exited('launch')]
  }),
  hookCase('launch', 'darwin', 'log-handed-off', {
    // The funnel already rotated the log: the facade owes nothing, so `rotated` is false.
    rig: { game: NATIVE_MAC },
    payload: launchPayload({ disabled: false, rotate: false }),
    replyNote: NOTE_LAUNCH,
    runner: [exited('launch')]
  }),
  hookCase('launch', 'darwin', 'exception', {
    // The engine-settings reply rejects, so `launch()` throws: the Backend line, two writer lines and `launched: false`.
    rig: { game: NATIVE_MAC },
    payload: launchPayload({ disabled: false, rotate: true }),
    replyNote:
      'synthetic Rust answer: engine_launch_settings_get rejects (D-05); no gogdl call is made',
    rust: {
      [RUST_ENGINE_LAUNCH_SETTINGS_GET]: () => {
        throw new Error('synthetic engine settings failure')
      }
    }
  })
]

const SAVE = (name: string): { name: string; location: string } => ({
  name,
  location: `/opt/oracle/saves/${name}`
})

const syncPayload = (
  direction: '--skip-upload' | '--skip-download',
  gogSaves: Array<{ name: string; location: string }>
) => ({ ...game, direction, savesPath: null, gogSaves })

const SYNC_RIG = { game: NATIVE_MAC, user: true } as const

const SYNC_CASES: HookCase[] = [
  hookCase('sync_saves', 'darwin', 'no-gog-saves', {
    rig: SYNC_RIG,
    payload: syncPayload('--skip-upload', []),
    replyNote: NOTE_AUTH,
    runner: [authStep()]
  }),
  hookCase('sync_saves', 'darwin', 'download', {
    rig: SYNC_RIG,
    payload: syncPayload('--skip-upload', [SAVE('slot1')]),
    replyNote: `${NOTE_AUTH}; synthetic save-sync answer (the new timestamp)`,
    runner: [authStep(), exited('save-sync', '1700000001')]
  }),
  hookCase('sync_saves', 'darwin', 'upload', {
    rig: SYNC_RIG,
    payload: syncPayload('--skip-download', [SAVE('slot1'), SAVE('slot2')]),
    replyNote: `${NOTE_AUTH}; synthetic save-sync answers (the new timestamps)`,
    runner: [
      authStep(),
      exited('save-sync', '1700000002'),
      exited('save-sync', '1700000003')
    ]
  }),
  hookCase('sync_saves', 'darwin', 'throws-download', {
    rig: SYNC_RIG,
    payload: syncPayload('--skip-upload', [SAVE('slot1')]),
    replyNote: `${NOTE_AUTH}; the save-sync call rejects (D-05)`,
    runner: [authStep()],
    run: (rig) =>
      withRunnerRejecting(rig, 'save-sync', () =>
        rig.hook('sync_saves', syncPayload('--skip-upload', [SAVE('slot1')]))
      )
  }),
  hookCase('sync_saves', 'darwin', 'throws-upload', {
    rig: SYNC_RIG,
    payload: syncPayload('--skip-download', [SAVE('slot1')]),
    replyNote: `${NOTE_AUTH}; the save-sync call rejects (D-05)`,
    runner: [authStep()],
    run: (rig) =>
      withRunnerRejecting(rig, 'save-sync', () =>
        rig.hook('sync_saves', syncPayload('--skip-download', [SAVE('slot1')]))
      )
  })
]

const PRESENCE_CASES: HookCase[] = [
  hookCase('set_presence', 'darwin', 'posted', {
    rig: { game: NATIVE_MAC, user: true },
    replyNote: `${NOTE_AUTH}; synthetic presence.gog.com 204`,
    runner: [authStep()],
    http: [post(PRESENCE_URL, 204)]
  }),
  hookCase('set_presence', 'darwin', 'presence-disabled', {
    rig: {
      game: NATIVE_MAC,
      user: true,
      settings: { disableGOGPresence: true }
    }
  }),
  hookCase('clear_presence', 'darwin', 'posted', {
    // The current game was set before, so a POST without `game_id` is what clearing it sends.
    rig: { game: NATIVE_MAC, user: true },
    payload: { runner: 'gog' },
    replyNote: `${NOTE_AUTH}; synthetic presence.gog.com 204`,
    runner: [authStep()],
    http: [post(PRESENCE_URL, 204)],
    prepare: (rig) =>
      rig.profile.deps.gogRuntime.presence.setCurrentGame(LAUNCH_APP),
    note: { presenceCurrentGame: LAUNCH_APP }
  })
]

const playtime = (start: string, end: string) => ({
  appName: LAUNCH_APP,
  start,
  end
})

const PLAYTIME_CASES: HookCase[] = [
  hookCase('update_gog_playtime', 'darwin', 'posted', {
    rig: { game: NATIVE_MAC, user: true },
    payload: playtime(SESSION_START, SESSION_END),
    replyNote: `${NOTE_AUTH}; synthetic gameplay.gog.com 201`,
    runner: [authStep()],
    http: [post(SESSIONS_URL, 201)]
  }),
  hookCase('update_gog_playtime', 'darwin', 'under-a-minute', {
    rig: { game: NATIVE_MAC, user: true },
    payload: playtime(SESSION_START, '2026-12-11T11:50:30.000Z')
  }),
  hookCase('update_gog_playtime', 'darwin', 'offline-queued', {
    rig: { game: NATIVE_MAC, user: true, online: false },
    payload: playtime(SESSION_START, SESSION_END)
  }),
  hookCase('update_gog_playtime', 'darwin', 'post-failed-queued', {
    rig: { game: NATIVE_MAC, user: true },
    payload: playtime(SESSION_START, SESSION_END),
    replyNote: `${NOTE_AUTH}; synthetic gameplay.gog.com 500`,
    runner: [authStep()],
    http: [post(SESSIONS_URL, 500)]
  }),
  hookCase('update_gog_playtime', 'darwin', 'no-user-data', {
    rig: { game: NATIVE_MAC },
    payload: playtime(SESSION_START, SESSION_END)
  })
]

const OTHER_CASES: HookCase[] = [
  hookCase('force_uninstall', 'darwin', 'installed', {
    rig: { game: NATIVE_MAC }
  }),
  hookCase('persist_bottle_wine_version', 'darwin', 'gog-has-none', {
    rig: { game: WINDOWS, gameSettings: WINDOWS_SETTINGS },
    payload: { ...game, wine: CROSSOVER }
  }),
  hookCase('refusal', 'darwin', 'forged-payload', {
    // A known op with a key it does not take: refused at the boundary, before any manager is touched.
    rig: { game: NATIVE_MAC },
    op: 'launch_facts',
    payload: { ...game, unexpected: 'x' }
  }),
  hookCase('refusal', 'darwin', 'unknown-op', {
    rig: { game: NATIVE_MAC },
    op: 'format_disk',
    payload: game
  })
]

const CASES: HookCase[] = [
  ...FACTS_CASES,
  ...TITLE_CASES,
  ...LAUNCH_CASES,
  ...SYNC_CASES,
  ...PRESENCE_CASES,
  ...PLAYTIME_CASES,
  ...OTHER_CASES
]

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

async function recordCase(c: HookCase): Promise<void> {
  await withGogLaunchRig(
    async (rig) => {
      try {
        rig.script(c.runner ?? [])
        rig.scriptHttp(c.http ?? [])
        if (c.rust) rig.scriptRust(c.rust)
        c.prepare?.(rig)
        const outcome = c.run
          ? await c.run(rig)
          : await rig.hook(c.op, c.payload)
        await rig.settle()
        const { profile } = rig
        profile.rust.expectAllConsumed()
        profile.http.expectAllConsumed()
        const body = rig.golden({
          family: FAMILY,
          id: c.id,
          platform: c.platform,
          entry: `launchManagerCall ${c.op}`,
          input: {
            op: c.op,
            payload: c.payload,
            game: c.rig.game ?? {},
            gameSettings: c.rig.gameSettings ?? {},
            settings: c.rig.settings ?? {},
            user: c.rig.user ?? false,
            ...(c.rig.cliNoGui ? { cliNoGui: true } : {}),
            ...(c.rig.online === false ? { online: false } : {}),
            ...(c.note ?? {})
          },
          outcome,
          replyNote: c.replyNote
        })
        writeOrCompareGolden(FAMILY, c.id, guardTokens(body))
      } finally {
        // The presence keep-alive is armed on the fake clock; it must not outlive the case.
        rig.profile.deps.gogRuntime.presence.clearKeepAlive()
      }
    },
    { ...c.rig, platform: c.platform }
  )
}

describe('golden/hooks: what each GOG op answers on the launchManagerCall wire', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, HOOKS_FLOOR)
    assertManifest(FAMILY, ids, HOOKS_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, HOOKS_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })

  it('every GOG op of the wire has a case', () => {
    const ops = new Set(CASES.map((c) => c.id.split('--')[0] ?? ''))
    for (const op of [
      'launch_facts',
      'game_title',
      'launch',
      'sync_saves',
      'set_presence',
      'clear_presence',
      'update_gog_playtime',
      'force_uninstall',
      'persist_bottle_wine_version',
      'refusal'
    ]) {
      expect(ops).toContain(op)
    }
  })
})
