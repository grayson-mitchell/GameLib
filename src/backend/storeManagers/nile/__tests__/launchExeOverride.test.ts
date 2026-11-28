/**
 * An Amazon launch never passes nile an executable (quick 261128-r52, DECISION r52-D1), closing
 * `.planning/todos/pending/2026-11-28-nile-has-no-override-exe-so-an-amazon-exe-override-launches-nothing.md`.
 *
 * Live failure: a known fix's `exeOverride` (`CaravanSandWitch.exe`) was composed into the nile argv as an
 * option pair. nile 1.2.0's `launch` has no such option, so argparse `parse_known_args` dropped the option
 * name, took the exe path as the positional game id, and nile reported `No game match` and ended the launch
 * at once (the after script ran immediately).
 *
 * This suite drives `NileGameManager.launch()` itself and parses the argv it hands to
 * `libraryManagers.nile.runRunnerCommand` against the option set nile actually has.
 *
 * Mock strategy follows gog/__tests__/gogImportGame.test.ts: `resetMocks: true` in this project's jest config
 * means every mock implementation is set up again in beforeEach. Modules that pull process, fs or IPC graphs
 * are mocked; `runnerLaunchArgv`, `shlex`, `compatibility_layers`, the known-fix shims and the engine twin stay
 * real, so the composition under test is the shipped one.
 */

jest.mock('backend/logger', () => ({
  LogPrefix: { Nile: 'Nile', Backend: 'Backend' },
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  createGameLogWriter: jest.fn()
}))
jest.mock('backend/dialog/dialog', () => ({
  showDialogBoxModalAuto: jest.fn()
}))
jest.mock('i18next', () => ({
  t: (_key: string, fallback: string) => fallback
}))
jest.mock('backend/utils', () => ({
  sendGameStatusUpdate: jest.fn(),
  sendProgressUpdate: jest.fn(),
  moveOnUnix: jest.fn(),
  moveOnWindows: jest.fn(),
  shutdownWine: jest.fn()
}))
jest.mock('backend/humbleshortcuts/shortcuts', () => ({
  addShortcuts: jest.fn(),
  removeShortcuts: jest.fn(),
  removeNonSteamGame: jest.fn()
}))
jest.mock('../setup', () => ({ __esModule: true, default: jest.fn() }))
jest.mock('backend/storeManagers/storeManagerCommon/umuGameId', () => ({
  resolveLaunchUmuId: jest.fn()
}))
jest.mock('backend/launchrust/runner', () => ({ trackedKill: jest.fn() }))
jest.mock('backend/storeManagers/storeManagerCommon/bestEffortKill', () => ({
  bestEffortTrackedKill: jest.fn()
}))
jest.mock('backend/constants/environment', () => ({
  isLinux: false,
  isMac: false,
  isWindows: false
}))

import NileGameManager from '../games'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import type { GameSettings, LaunchOption, WineInstallation } from 'common/types'
import type LogWriter from 'backend/logger/targetWriter'
import {
  RUST_ENGINE_LAUNCH_SETTINGS_GET,
  RUST_KNOWNFIX_LAUNCH_OVERRIDES
} from 'common/types/sidecarTransport'

/**
 * Every option `nile launch --help` lists in nile 1.2.0, captured 2026-11-28 by running the bundled
 * `public/bin/x64/win32/nile.exe launch --help` under a scratch HOME. The todo quotes the same list for
 * `public/bin/arm64/darwin/nile/nile`. There is no executable option.
 */
const NILE_1_2_0_LAUNCH_OPTIONS = new Set([
  '-h',
  '--help',
  '--bottle',
  '-b',
  '--wine-prefix',
  '--wine',
  '--json',
  '-j',
  '--no-wine',
  '--wrapper'
])
/** The subset of those options that consume the next argv token as their value. */
const VALUE_TAKING = new Set([
  '--bottle',
  '-b',
  '--wine-prefix',
  '--wine',
  '--wrapper'
])

const GAME_ID = 'amzn1.adg.product.test'
const SETTING_EXE = 'Setting.exe'
const ALT_EXE = 'Alt.exe'
const FIX_EXE = 'Fix.exe'

/**
 * Walks a nile `launch` argv the way argparse would: every `-` token must be an option nile has, a
 * value-taking option consumes the next token, and the first non-option token is the positional game id.
 */
function parseNileLaunchArgv(argv: string[]): {
  options: string[]
  positional: string | undefined
  rest: string[]
} {
  expect(argv[0]).toBe('launch')
  const options: string[] = []
  let i = 1
  for (; i < argv.length; i++) {
    const token = argv[i] ?? ''
    if (!token.startsWith('-')) break
    expect(NILE_1_2_0_LAUNCH_OPTIONS.has(token)).toBe(true)
    options.push(token)
    if (VALUE_TAKING.has(token)) i++
  }
  return { options, positional: argv[i], rest: argv.slice(i + 1) }
}

type HarnessOpts = {
  exeOverride?: string
  launchArgs?: string[]
  targetExe?: string
  launchOption?: LaunchOption
  native?: boolean
  wrappers?: string[]
  wine?: WineInstallation
  disableUMU?: boolean
}

const WINE: WineInstallation = { type: 'wine', bin: '/usr/bin/wine', name: 'w' }

function launchHarness(opts: HarnessOpts = {}) {
  const runRunnerCommand = jest.fn(async (_argv: string[], _opts: unknown) => ({
    stdout: '',
    stderr: ''
  }))
  const deps = createTestManagerDeps({
    requestRustInvoke: (async (channel: string, args: unknown[]) => {
      if (channel === RUST_KNOWNFIX_LAUNCH_OVERRIDES) {
        return {
          launchArgs: opts.launchArgs ?? [],
          exeOverride: opts.exeOverride ?? null
        }
      }
      if (channel === RUST_ENGINE_LAUNCH_SETTINGS_GET) {
        return (args[0] as { stored: unknown }).stored
      }
      return undefined
    }) as never,
    launcher: {
      prepareLaunch: jest.fn(async () => ({ success: true })),
      setupWrapperEnvVars: jest.fn(async () => ({})),
      setupEnvVars: jest.fn(async () => ({})),
      getKnownFixesEnvVariables: jest.fn(async () => ({})),
      setupWrappers: jest.fn(async () => opts.wrappers ?? []),
      prepareWineLaunch: jest.fn(async () => ({
        success: true,
        envVars: {}
      }))
    } as never,
    libraryManagers: { nile: { runRunnerCommand } } as never
  })
  const game = new NileGameManager(GAME_ID, deps as never)
  jest.spyOn(game, 'getGameInfo').mockReturnValue({
    app_name: GAME_ID,
    runner: 'nile',
    title: 'Caravan Sand Witch',
    install: { install_path: '/games/Caravan' }
  } as never)
  jest.spyOn(game, 'getSettings').mockResolvedValue({
    wineVersion: opts.wine ?? WINE,
    winePrefix: '/prefix',
    launcherArgs: '',
    targetExe: opts.targetExe ?? '',
    disableUMU: opts.disableUMU ?? false
  } as unknown as GameSettings)
  jest.spyOn(game, 'isNative').mockReturnValue(opts.native ?? false)
  const logWriter = {
    logInfo: jest.fn(),
    logWarning: jest.fn(),
    logError: jest.fn(),
    logDebug: jest.fn()
  }
  const launch = (args: string[] = []) =>
    game.launch(logWriter as unknown as LogWriter, opts.launchOption, args)
  const argv = () => runRunnerCommand.mock.calls[0]?.[0] as string[]
  const phraseLines = () =>
    logWriter.logWarning.mock.calls
      .map((call) => JSON.stringify(call[0]))
      .filter((line) =>
        line.includes('nile cannot launch a different executable')
      )
  return { launch, argv, logWriter, phraseLines }
}

const ALL_THREE: HarnessOpts = {
  targetExe: SETTING_EXE,
  launchOption: {
    type: 'altExe',
    executable: ALT_EXE
  } as unknown as LaunchOption,
  exeOverride: FIX_EXE
}

function expectNoExeInArgv(argv: string[]) {
  expect(argv).not.toContain('--override-exe')
  for (const exe of [SETTING_EXE, ALT_EXE, FIX_EXE]) {
    expect(argv).not.toContain(exe)
  }
}

describe('NileGameManager.launch: no exe override reaches nile (r52-D1)', () => {
  it('none set: argv is launch, the options, the id (the harness proof)', async () => {
    const h = launchHarness()
    expect(await h.launch()).toBe(true)
    expect(h.argv()).toEqual([
      'launch',
      '--wine',
      '/usr/bin/wine',
      '--wine-prefix',
      '/prefix',
      GAME_ID
    ])
    expect(h.phraseLines()).toHaveLength(0)
  })

  describe.each<[string, HarnessOpts]>([
    ['native with a wrapper', { native: true, wrappers: ['wrap-a'] }],
    ['wine', { wine: WINE }],
    [
      'crossover with a wrapper',
      {
        wine: { type: 'crossover', bin: '/cx/bin/wine', name: 'cx' },
        wrappers: ['wrap-a']
      }
    ],
    [
      'toolkit',
      { wine: { type: 'toolkit', bin: '/gptk/bin/wine64', name: 'tk' } }
    ],
    [
      'proton without UMU',
      {
        wine: { type: 'proton', bin: '/proton/proton', name: 'p' },
        disableUMU: true
      }
    ]
  ])('%s', (_label, extra) => {
    it('all three exe sources set: only nile options, the id positional, no exe anywhere', async () => {
      const h = launchHarness({ ...ALL_THREE, ...extra })
      expect(await h.launch()).toBe(true)
      const parsed = parseNileLaunchArgv(h.argv())
      expect(parsed.positional).toBe(GAME_ID)
      expect(parsed.rest).toEqual([])
      expectNoExeInArgv(h.argv())
    })
  })

  it("the todo's live case: only the known fix's exeOverride set", async () => {
    const h = launchHarness({ exeOverride: 'CaravanSandWitch.exe' })
    await h.launch()
    expect(h.argv()).toEqual([
      'launch',
      '--wine',
      '/usr/bin/wine',
      '--wine-prefix',
      '/prefix',
      GAME_ID
    ])
    const lines = h.phraseLines()
    expect(lines).toHaveLength(1)
    expect(lines[0]).toContain('CaravanSandWitch.exe')
  })

  it('all three set: exactly one line, naming every value', async () => {
    const h = launchHarness(ALL_THREE)
    await h.launch()
    const lines = h.phraseLines()
    expect(lines).toHaveLength(1)
    for (const exe of [SETTING_EXE, ALT_EXE, FIX_EXE]) {
      expect(lines[0]).toContain(exe)
    }
  })

  it('known-fix launchArgs still land after `--`, behind the id', async () => {
    const h = launchHarness({ launchArgs: ['-fixarg'], exeOverride: FIX_EXE })
    await h.launch(['-foo'])
    const argv = h.argv()
    const parsed = parseNileLaunchArgv(argv)
    expect(parsed.positional).toBe(GAME_ID)
    expect(parsed.rest).toEqual(['--', '-fixarg', '-foo'])
    expectNoExeInArgv(argv)
  })
})
