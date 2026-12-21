/**
 * The recorder of the Phase 98.4 `app_shell` goldens (98.4-02): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected or spied. `GAMELIB_WRITE_APP_SHELL_GOLDEN=1` writes the goldens, a plain run compares.
 */
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import i18next from 'i18next'
import * as logger from 'backend/logger'
import * as shell from 'backend/sidecar/appShellFlowRegistration'
import { RUST_STORE_READ_ONLY_NOTICE } from 'common/types/sidecarTransport'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  FAMILY,
  goldenOptions,
  messageOf,
  plain,
  renderLog,
  textToken,
  type Golden,
  type LoadKey,
  type RustAnswer,
  type ShellSpec
} from '../harness'

/** The fewest cases the family may hold (the crate test carries the same number: `APP_SHELL_CASE_FLOOR`). */
const FLOOR = 57

type Loaded = {
  shell: typeof shell
  logger: typeof logger
  i18next: typeof i18next
  i18nModule: typeof i18next
}

const LOADS: Record<
  LoadKey,
  { platform: NodeJS.Platform; snap: boolean; noGui: boolean }
> = {
  linux: { platform: 'linux', snap: false, noGui: false },
  'linux-nogui': { platform: 'linux', snap: false, noGui: true },
  'linux-snap': { platform: 'linux', snap: true, noGui: false },
  'linux-snap-nogui': { platform: 'linux', snap: true, noGui: true },
  win32: { platform: 'win32', snap: false, noGui: false },
  'win32-nogui': { platform: 'win32', snap: false, noGui: true },
  darwin: { platform: 'darwin', snap: false, noGui: false }
}

/**
 * `isMac`, `isWindows`, `isSnap` and `isCLINoGui` are module constants read at import, so each load of the module under
 * test is an isolated registry with `process.platform`, `SNAP` and `process.argv` set for that load and restored after.
 */
function loadFor(key: LoadKey): Loaded {
  const { platform, snap, noGui } = LOADS[key]
  const originalPlatform = Object.getOwnPropertyDescriptor(process, 'platform')
  const originalArgv = process.argv
  const originalSnap = process.env.SNAP
  Object.defineProperty(process, 'platform', {
    value: platform,
    configurable: true
  })
  if (snap) process.env.SNAP = '/snap/gamelib/current'
  else delete process.env.SNAP
  process.argv = noGui ? [...originalArgv, '--no-gui'] : originalArgv
  try {
    let loaded: Loaded | undefined
    jest.isolateModules(() => {
      /* eslint-disable @typescript-eslint/no-require-imports */
      const i18nModule = require('i18next') as {
        default?: typeof i18next
      } & typeof i18next
      loaded = {
        shell:
          require('backend/sidecar/appShellFlowRegistration') as typeof shell,
        logger: require('backend/logger') as typeof logger,
        i18next: i18nModule.default ?? i18nModule,
        i18nModule
      }
      /* eslint-enable @typescript-eslint/no-require-imports */
    })
    if (!loaded) throw new Error('the isolated registry did not load')
    return loaded
  } finally {
    if (originalPlatform) {
      Object.defineProperty(process, 'platform', originalPlatform)
    }
    process.argv = originalArgv
    if (originalSnap === undefined) delete process.env.SNAP
    else process.env.SNAP = originalSnap
  }
}

const LOADED: Record<LoadKey, Loaded> = {
  linux: loadFor('linux'),
  'linux-nogui': loadFor('linux-nogui'),
  'linux-snap': loadFor('linux-snap'),
  'linux-snap-nogui': loadFor('linux-snap-nogui'),
  win32: loadFor('win32'),
  'win32-nogui': loadFor('win32-nogui'),
  darwin: loadFor('darwin')
}

type Effects = Record<string, unknown>[]

/** The spies every case installs: the four log levels, the translator and `console.warn`, each recorded as an effect. */
function installSpies(loaded: Loaded, effects: Effects): jest.SpyInstance[] {
  const logLine =
    (level: string) =>
    (message: unknown, prefix?: unknown): void => {
      effects.push({
        log: {
          level,
          prefix: typeof prefix === 'string' ? prefix : null,
          message: renderLog(message)
        }
      })
      // 98.4-08: the TS handler no longer writes the renderer-ready flag (it is Rust's, `frontend_ready_native`; the TS link path
      // that read it is deleted). The goldens keep the Rust twin's contract, which marks the flag straight after this line, so the
      // recorder writes that effect here. The whole recorder goes with the TS handler in 98.4-09.
      if (level === 'info' && message === 'Frontend Ready') {
        effects.push({ markFrontendReady: true })
      }
    }
  const token = ((key: string, second: unknown) =>
    textToken(key, second)) as never
  const spies: jest.SpyInstance[] = [
    jest
      .spyOn(loaded.logger, 'logDebug')
      .mockImplementation(logLine('debug') as typeof loaded.logger.logDebug),
    jest
      .spyOn(loaded.logger, 'logInfo')
      .mockImplementation(logLine('info') as typeof loaded.logger.logInfo),
    jest
      .spyOn(loaded.logger, 'logWarning')
      .mockImplementation(
        logLine('warning') as typeof loaded.logger.logWarning
      ),
    jest
      .spyOn(loaded.logger, 'logError')
      .mockImplementation(logLine('error') as typeof loaded.logger.logError),
    jest.spyOn(loaded.i18next, 't').mockImplementation(token),
    jest.spyOn(console, 'warn').mockImplementation((...args: unknown[]) => {
      effects.push({ consoleWarn: args.map(renderLog) })
    })
  ]
  if (loaded.i18nModule !== loaded.i18next) {
    try {
      spies.push(jest.spyOn(loaded.i18nModule, 't').mockImplementation(token))
    } catch {
      // the named `t` export is not replaceable on this build: the default instance's `t` is the one in use
    }
  }
  return spies
}

const flush = async (): Promise<void> => {
  for (let i = 0; i < 4; i += 1) {
    await new Promise<void>((done) => setImmediate(done))
  }
}

/** One scripted answer of a Rust request. */
function answerRust(answer: RustAnswer): Promise<unknown> {
  if ('throws' in answer) throw new Error(answer.throws)
  if ('reject' in answer) return Promise.reject(new Error(answer.reject))
  return Promise.resolve(answer.resolve)
}

/** The fake `ipc`: it keeps each registered handler by channel. */
function makeIpc() {
  const handles = new Map<string, (...args: unknown[]) => unknown>()
  const listeners = new Map<string, (...args: unknown[]) => unknown>()
  return {
    handles,
    listeners,
    ipc: {
      handle: (channel: string, fn: (...args: unknown[]) => unknown) =>
        void handles.set(channel, fn),
      on: (channel: string, fn: (...args: unknown[]) => unknown) =>
        void listeners.set(channel, fn)
    }
  }
}

interface FakeConfig {
  loginBackgroundPath?: string | null
  checkForUpdatesOnStartup?: boolean
  publicDir?: string
}

function makeDeps(
  loaded: Loaded,
  effects: Effects,
  ipc: ReturnType<typeof makeIpc>['ipc'],
  options: {
    kvs?: Record<string, unknown>
    config?: FakeConfig
    announce?: RustAnswer
    notice?: RustAnswer
    sendThrows?: string
    vc?: ShellSpec['vc']
  } = {}
): Parameters<typeof shell.registerAppShellFlows>[0] {
  const vc = options.vc ?? {}
  return {
    ipc,
    appShell: loaded.shell.createAppShellState(),
    stores: {
      kvs: {
        configStore: {
          get: (key: string, fallback: unknown) => {
            effects.push({ kvsGet: [key, fallback] })
            return key in (options.kvs ?? {})
              ? (options.kvs as Record<string, unknown>)[key]
              : fallback
          }
        }
      }
    },
    config: {
      getSettings: () => ({
        ...(options.config?.loginBackgroundPath === undefined
          ? {}
          : { loginBackgroundPath: options.config.loginBackgroundPath }),
        ...(options.config?.checkForUpdatesOnStartup === undefined
          ? {}
          : {
              checkForUpdatesOnStartup: options.config.checkForUpdatesOnStartup
            })
      })
    },
    paths: { publicDir: options.config?.publicDir ?? '' },
    appState: {
      raiseMainWindowForInAppDialog: () =>
        void effects.push({ raiseMainWindow: true })
    },
    dialogs: {
      showMessageBox: (messageBox: unknown) => {
        effects.push({ messageBox: plain(messageBox) })
        return Promise.resolve({ response: 0 })
      },
      showErrorBox: (title: string, message: string) => {
        effects.push({ errorBox: [title, message] })
        return Promise.resolve()
      }
    },
    sendFrontendMessage: (...args: unknown[]) => {
      effects.push({ send: plain(args) })
      if (options.sendThrows) throw new Error(options.sendThrows)
      return true
    },
    requestRustInvoke: (channel: string, args: unknown[]) => {
      effects.push({ rustInvoke: { channel, args: plain(args) } })
      return answerRust(
        channel === RUST_STORE_READ_ONLY_NOTICE
          ? (options.notice ?? { resolve: null })
          : (options.announce ?? { resolve: 3 })
      )
    },
    storeMirrors: { flushStores: () => Promise.resolve() },
    quit: { handleExit: () => Promise.resolve() },
    runner: {
      run: (cmd: string, argv: readonly string[], opts: unknown) => {
        effects.push({ run: { cmd, argv: [...argv], opts: plain(opts) } })
        if (vc.throws) return Promise.reject(new Error(vc.throws))
        jest.setSystemTime(Date.now() + (vc.probeMs ?? 1234))
        const stdout = [
          'DisplayName',
          '-----------',
          ...Array.from(
            { length: vc.matching ?? 0 },
            (_, i) => `Microsoft Visual C++ 2022 X64 Fixture Runtime ${i}`
          ),
          ...Array.from(
            { length: vc.other ?? 0 },
            (_, i) => `Fixture Other Product ${i}`
          ),
          ''
        ].join('\n')
        return Promise.resolve({
          code: vc.code === undefined ? 0 : vc.code,
          stdout,
          stderr: vc.stderr ?? '',
          timedOut: vc.timedOut === true
        })
      }
    }
  } as unknown as Parameters<typeof shell.registerAppShellFlows>[0]
}

// ----- the frontendReady cases ------------------------------------------------------------------------------------------

const SHELL_CASES: ShellSpec[] = [
  // ----- the one-shot boot work and the announce that repeats -----
  { name: 'frontend-ready-first-call', load: 'linux' },
  { name: 'frontend-ready-first-call-darwin', load: 'darwin' },
  { name: 'frontend-ready-repeated-call', load: 'linux', calls: 2 },
  { name: 'frontend-ready-three-calls', load: 'linux', calls: 3 },
  {
    name: 'frontend-ready-announce-rejects',
    load: 'linux',
    announce: { reject: 'rust unavailable' }
  },
  {
    name: 'frontend-ready-announce-throws',
    load: 'linux',
    announce: { throws: 'rust unavailable' }
  },
  {
    name: 'frontend-ready-announce-rejects-then-boot-work-still-runs',
    load: 'win32',
    announce: { reject: 'rust unavailable' },
    vc: { matching: 4 }
  },
  {
    name: 'frontend-ready-notice-rejects',
    load: 'linux',
    notice: { reject: 'notice unavailable' }
  },
  {
    name: 'frontend-ready-notice-throws',
    load: 'linux',
    notice: { throws: 'notice unavailable' }
  },
  {
    name: 'frontend-ready-both-rust-calls-fail',
    load: 'linux',
    announce: { reject: 'a' },
    notice: { reject: 'n' }
  },
  // ----- the Snap warning -----
  { name: 'snap-warning-shown', load: 'linux-snap' },
  {
    name: 'snap-warning-shown-when-set-true',
    load: 'linux-snap',
    showSnapWarning: true
  },
  {
    name: 'snap-warning-suppressed',
    load: 'linux-snap',
    showSnapWarning: false
  },
  { name: 'snap-warning-repeats-on-every-call', load: 'linux-snap', calls: 2 },
  {
    name: 'snap-warning-send-throws-falls-back-to-a-message-box',
    load: 'linux-snap',
    sendThrows: 'no renderer listening'
  },
  { name: 'snap-warning-not-shown-off-snap', load: 'linux' },
  // ----- --no-gui -----
  { name: 'no-gui-returns-before-the-boot-work', load: 'linux-nogui' },
  { name: 'no-gui-repeated-call', load: 'linux-nogui', calls: 2 },
  {
    name: 'no-gui-windows-skips-the-probe',
    load: 'win32-nogui',
    vc: { matching: 0 }
  },
  { name: 'no-gui-snap-warns-then-returns', load: 'linux-snap-nogui' },
  // ----- the Windows VC redist probe -----
  {
    name: 'vc-skip-set',
    load: 'win32',
    skipVcRuntime: true,
    vc: { matching: 0 }
  },
  { name: 'vc-skip-unset-reads-false', load: 'win32', vc: { matching: 4 } },
  {
    name: 'vc-three-entries-shows-the-dialog',
    load: 'win32',
    vc: { matching: 3 }
  },
  {
    name: 'vc-zero-entries-shows-the-dialog',
    load: 'win32',
    vc: { matching: 0 }
  },
  {
    name: 'vc-only-counts-the-2022-lines',
    load: 'win32',
    vc: { matching: 3, other: 5 }
  },
  { name: 'vc-four-entries-is-installed', load: 'win32', vc: { matching: 4 } },
  {
    name: 'vc-six-entries-is-installed',
    load: 'win32',
    vc: { matching: 6, other: 2, probeMs: 87 }
  },
  {
    name: 'vc-timed-out-shows-no-dialog',
    load: 'win32',
    vc: { matching: 0, timedOut: true, code: null }
  },
  {
    name: 'vc-non-zero-exit-logs-and-shows-no-dialog',
    load: 'win32',
    vc: { matching: 0, code: 1, stderr: 'fixture stderr' }
  },
  {
    name: 'vc-runner-throws-logs-and-shows-no-dialog',
    load: 'win32',
    vc: { throws: 'spawn failed' }
  },
  {
    name: 'vc-probe-runs-once-across-repeated-calls',
    load: 'win32',
    calls: 2,
    vc: { matching: 4 }
  },
  {
    name: 'vc-dialog-send-throws-falls-back-to-a-message-box',
    load: 'win32',
    vc: { matching: 1 },
    sendThrows: 'no renderer listening'
  },
  { name: 'vc-not-probed-on-macos', load: 'darwin', vc: { matching: 0 } },
  { name: 'vc-not-probed-on-linux', load: 'linux', vc: { matching: 0 } }
]

async function recordShell(spec: ShellSpec): Promise<Golden> {
  const loaded = LOADED[spec.load]
  jest.useFakeTimers({
    doNotFake: ['setImmediate', 'nextTick', 'queueMicrotask']
  })
  jest.setSystemTime(1_000_000)
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  const { ipc, listeners } = makeIpc()
  const kvs: Record<string, unknown> = {}
  if (spec.showSnapWarning !== undefined) {
    kvs.showSnapWarning = spec.showSnapWarning
  }
  if (spec.skipVcRuntime !== undefined) kvs.skipVcRuntime = spec.skipVcRuntime
  try {
    loaded.shell.registerAppShellFlows(
      makeDeps(loaded, effects, ipc, {
        kvs,
        announce: spec.announce,
        notice: spec.notice,
        sendThrows: spec.sendThrows,
        vc: spec.vc
      })
    )
    const handler = listeners.get('frontendReady')
    if (!handler) throw new Error('frontendReady was not registered')
    const calls = spec.calls ?? 1
    for (let call = 1; call <= calls; call += 1) {
      effects.push({ deliver: call })
      handler({})
      await flush()
    }
    return {
      case: spec.name,
      input: plain({ ...spec, calls }),
      effects: plain(effects),
      returned: null
    }
  } finally {
    jest.useRealTimers()
    for (const spy of spies) spy.mockRestore()
  }
}

// ----- the three invoke handles -----------------------------------------------------------------------------------------

const TINY = Buffer.from([1, 2, 3])

interface BackgroundSpec {
  name: string
  /** `''` or `null` set the setting to that; a name is a file (or directory) the recorder makes under a temp directory. */
  setting: string | null | undefined
  made?: 'file' | 'directory' | 'nothing'
}

const BACKGROUND_CASES: BackgroundSpec[] = [
  { name: 'login-background-setting-empty', setting: '' },
  { name: 'login-background-setting-absent', setting: undefined },
  { name: 'login-background-setting-null', setting: null },
  {
    name: 'login-background-missing-file',
    setting: 'missing.png',
    made: 'nothing'
  },
  {
    name: 'login-background-unknown-extension',
    setting: 'tiny.bmp',
    made: 'file'
  },
  { name: 'login-background-no-extension', setting: 'tiny', made: 'file' },
  {
    name: 'login-background-unreadable-directory',
    setting: 'folder.png',
    made: 'directory'
  },
  { name: 'login-background-avif', setting: 'tiny.avif', made: 'file' },
  { name: 'login-background-gif', setting: 'tiny.gif', made: 'file' },
  { name: 'login-background-jpeg', setting: 'tiny.jpeg', made: 'file' },
  { name: 'login-background-jpg', setting: 'tiny.jpg', made: 'file' },
  { name: 'login-background-png', setting: 'tiny.png', made: 'file' },
  { name: 'login-background-webp', setting: 'tiny.webp', made: 'file' },
  {
    name: 'login-background-uppercase-extension',
    setting: 'tiny.PNG',
    made: 'file'
  },
  {
    name: 'login-background-mixed-case-extension',
    setting: 'tiny.JpG',
    made: 'file'
  }
]

interface ChangelogSpec {
  name: string
  /** The `changelog.json` text the recorder writes, or `null` to write none. */
  text: string | null
}

const CHANGELOG_CASES: ChangelogSpec[] = [
  {
    name: 'changelog-present',
    text: JSON.stringify({ version: '1.2.3', body: 'fixture notes' })
  },
  { name: 'changelog-missing', text: null },
  { name: 'changelog-malformed', text: '{not json' },
  { name: 'changelog-empty-file', text: '' },
  { name: 'changelog-json-null', text: 'null' }
]

interface ReleasesSpec {
  name: string
  checkForUpdatesOnStartup: boolean | undefined
}

const RELEASES_CASES: ReleasesSpec[] = [
  { name: 'releases-startup-check-on', checkForUpdatesOnStartup: true },
  { name: 'releases-startup-check-off', checkForUpdatesOnStartup: false },
  { name: 'releases-startup-check-unset', checkForUpdatesOnStartup: undefined }
]

/** Runs one invoke handle of the registration, in a fresh temp directory removed after. */
async function recordInvoke(
  name: string,
  channel: string,
  input: Record<string, unknown>,
  setup: (dir: string) => FakeConfig
): Promise<Golden> {
  const loaded = LOADED.linux
  const dir = mkdtempSync(join(tmpdir(), 'gamelib-appshell-oracle-'))
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  const { ipc, handles } = makeIpc()
  try {
    const config = setup(dir)
    loaded.shell.registerAppShellFlows(
      makeDeps(loaded, effects, ipc, { config })
    )
    const handler = handles.get(channel)
    if (!handler) throw new Error(`${channel} was not registered`)
    let returned: unknown
    let rejected: string | null = null
    try {
      returned = await handler({})
    } catch (error) {
      rejected = messageOf(error)
    }
    return {
      case: name,
      input: plain({ channel, ...input }),
      effects: plain(effects),
      returned: plain(returned),
      rejected
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
    rmSync(dir, { recursive: true, force: true })
  }
}

const recordBackground = (spec: BackgroundSpec): Promise<Golden> =>
  recordInvoke(
    spec.name,
    'getLoginBackground',
    { loginBackgroundPath: spec.setting ?? null, made: spec.made ?? null },
    (dir) => {
      if (
        spec.setting === undefined ||
        spec.setting === null ||
        spec.setting === ''
      ) {
        return { loginBackgroundPath: spec.setting }
      }
      const path = join(dir, spec.setting)
      if (spec.made === 'file') writeFileSync(path, TINY)
      if (spec.made === 'directory') mkdirSync(path)
      return { loginBackgroundPath: path }
    }
  )

const recordChangelog = (spec: ChangelogSpec): Promise<Golden> =>
  recordInvoke(
    spec.name,
    'getCurrentChangelog',
    { changelogText: spec.text },
    (dir) => {
      if (spec.text !== null) {
        writeFileSync(join(dir, 'changelog.json'), spec.text)
      }
      if (existsSync(join(dir, 'changelog.json')) === (spec.text === null)) {
        throw new Error('the changelog fixture does not match its case')
      }
      return { publicDir: dir }
    }
  )

const recordReleases = (spec: ReleasesSpec): Promise<Golden> =>
  recordInvoke(
    spec.name,
    'getLatestReleases',
    { checkForUpdatesOnStartup: spec.checkForUpdatesOnStartup ?? null },
    () => ({ checkForUpdatesOnStartup: spec.checkForUpdatesOnStartup })
  )

// ----- the family -------------------------------------------------------------------------------------------------------

type Case = { name: string; record: () => Promise<Golden> }

const CASES: Case[] = [
  ...SHELL_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordShell(spec)
  })),
  ...BACKGROUND_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordBackground(spec)
  })),
  ...CHANGELOG_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordChangelog(spec)
  })),
  ...RELEASES_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordReleases(spec)
  }))
]

describe('the app_shell goldens', () => {
  const ids = CASES.map((entry) => entry.name)

  it('holds every case the recorder has', () => {
    syncManifest(FAMILY, ids, FLOOR, goldenOptions())
    assertManifest(FAMILY, ids, FLOOR, goldenOptions())
    expectEmptyCasesToFail(FAMILY, FLOOR, goldenOptions())
  })

  it.each(CASES)('$name', async (entry) => {
    writeOrCompareGolden(
      FAMILY,
      entry.name,
      await entry.record(),
      goldenOptions()
    )
  })
})
