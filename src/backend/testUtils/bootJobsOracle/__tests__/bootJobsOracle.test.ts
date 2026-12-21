/**
 * The recorder of the Phase 98.4 `boot_jobs` goldens (98.4-02): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected or spied. `GAMELIB_WRITE_BOOT_JOBS_GOLDEN=1` writes the goldens, a plain run compares.
 */
import { EventEmitter } from 'events'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import os from 'os'
import { join } from 'path'
import i18next from 'i18next'
import * as bootstrap from 'backend/sidecar/bootstrap'
import * as logger from 'backend/logger'
import * as utils from 'backend/utils'
import * as wineListener from 'backend/sidecar/wineReleasesListener'
import { LogForwarder } from 'backend/logger/forwarder'
import {
  RUST_INFO_ANTICHEAT_DOWNLOAD,
  RUST_INFO_ANTICHEAT_STATUS,
  RUST_LEGENDARY_IS_LOGGED_IN,
  RUST_WINE_RELEASES_INFO_READY
} from 'common/types/sidecarTransport'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  FAMILY,
  goldenOptions,
  plain,
  renderLog,
  textToken,
  type AssetRootSpec,
  type FactsSpec,
  type Golden,
  type Platform,
  type ReconcileSpec,
  type ReleasesSpec,
  type RosettaSpec,
  type RustAnswer
} from '../harness'

/** The fewest cases the family may hold (the crate test carries the same number: `BOOT_JOBS_CASE_FLOOR`). */
const FLOOR = 64

type Loaded = {
  bootstrap: typeof bootstrap
  logger: typeof logger
  utils: typeof utils
  wineListener: typeof wineListener
  forwarder: typeof LogForwarder
  i18next: typeof i18next
}

/**
 * `isMac` (bootstrap) and `isWindows` (the releases fetch) are module constants read at import, so each platform loads the
 * modules under test in an isolated registry with `process.platform` set for that load and restored after.
 */
function loadFor(platform: Platform): Loaded {
  const original = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', {
    value: platform,
    configurable: true
  })
  try {
    let loaded: Loaded | undefined
    jest.isolateModules(() => {
      /* eslint-disable @typescript-eslint/no-require-imports */
      const i18nModule = require('i18next') as {
        default?: typeof i18next
      } & typeof i18next
      loaded = {
        bootstrap: require('backend/sidecar/bootstrap') as typeof bootstrap,
        logger: require('backend/logger') as typeof logger,
        utils: require('backend/utils') as typeof utils,
        wineListener:
          require('backend/sidecar/wineReleasesListener') as typeof wineListener,
        forwarder: (
          require('backend/logger/forwarder') as {
            LogForwarder: typeof LogForwarder
          }
        ).LogForwarder,
        i18next: i18nModule.default ?? i18nModule
      }
      /* eslint-enable @typescript-eslint/no-require-imports */
    })
    if (!loaded) throw new Error('the isolated registry did not load')
    return loaded
  } finally {
    if (original) Object.defineProperty(process, 'platform', original)
  }
}

const LOADED: Record<Platform, Loaded> = {
  linux: loadFor('linux'),
  darwin: loadFor('darwin'),
  win32: loadFor('win32')
}

type Effects = Record<string, unknown>[]

/** The spies every case installs: the four log levels (with the options the caller passed), the translator and the forwarder. */
function installSpies(loaded: Loaded, effects: Effects): jest.SpyInstance[] {
  const logLine =
    (level: string) =>
    (message: unknown, options?: unknown): void => {
      const entry: Record<string, unknown> = { level }
      if (typeof options === 'string') entry.prefix = options
      else if (typeof options === 'object' && options !== null) {
        const { prefix, forceLog } = options as {
          prefix?: unknown
          forceLog?: unknown
        }
        entry.prefix = prefix === undefined ? null : String(prefix)
        if (forceLog !== undefined) entry.forceLog = forceLog
      } else entry.prefix = null
      entry.message = renderLog(message)
      effects.push({ log: entry })
    }
  return [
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
    jest
      .spyOn(loaded.i18next, 't')
      .mockImplementation(((key: string, second: unknown) =>
        textToken(key, second)) as never)
  ]
}

const flush = async (): Promise<void> => {
  for (let i = 0; i < 6; i += 1) {
    await new Promise<void>((done) => setImmediate(done))
  }
}

/** One scripted answer of a Rust request. */
function answerRust(answer: RustAnswer): Promise<unknown> {
  if ('throws' in answer) throw new Error(answer.throws)
  if ('reject' in answer) return Promise.reject(new Error(answer.reject))
  return Promise.resolve(answer.resolve)
}

/**
 * The fake online monitor: a callback runs at once while online, else it waits for `goOnline`, after which every later call
 * runs at once (the real monitor's `runOnceWhenOnline` behaves so).
 */
function makeMonitor(
  effects: Effects,
  mode: 'immediate' | 'deferred',
  throwsMessage?: string
) {
  const waiting: Array<() => unknown> = []
  let online = mode === 'immediate'
  return {
    runOnceWhenOnline: (callback: () => unknown) => {
      effects.push({ runOnceWhenOnline: online ? 'immediate' : 'deferred' })
      if (throwsMessage) throw new Error(throwsMessage)
      if (online) void callback()
      else waiting.push(callback)
    },
    goOnline: () => {
      effects.push({ online: true })
      online = true
      for (const callback of waiting.splice(0)) void callback()
    }
  }
}

const ANSWER_CHANNELS = {
  status: RUST_INFO_ANTICHEAT_STATUS,
  download: RUST_INFO_ANTICHEAT_DOWNLOAD,
  wine: RUST_WINE_RELEASES_INFO_READY
} as const

// ----- the releases fetch and its two listeners --------------------------------------------------------------------------

const RELEASES_FILE = {
  anticheatFiles: {
    shaMac: 'fixture-sha-mac',
    shaLinux: 'fixture-sha-linux'
  },
  wine: { fixture: true }
}

const RELEASES_CASES: ReleasesSpec[] = [
  // ----- the platform decides the fetch and the hash -----
  { name: 'releases-windows-skips-the-fetch', load: 'win32' },
  {
    name: 'releases-linux-fetches-and-asks-with-the-linux-hash',
    load: 'linux'
  },
  { name: 'releases-mac-fetches-and-asks-with-the-mac-hash', load: 'darwin' },
  // ----- the anticheat decision -----
  {
    name: 'releases-anticheat-not-needed-downloads-nothing',
    load: 'linux',
    status: { resolve: { needed: false } }
  },
  {
    name: 'releases-anticheat-needed-online-downloads',
    load: 'linux',
    status: { resolve: { needed: true } }
  },
  {
    name: 'releases-anticheat-needed-on-mac-downloads',
    load: 'darwin',
    status: { resolve: { needed: true } }
  },
  {
    name: 'releases-anticheat-needed-offline-waits-for-the-network',
    load: 'linux',
    online: 'deferred',
    status: { resolve: { needed: true } },
    goOnline: true
  },
  {
    name: 'releases-anticheat-needed-offline-never-online-downloads-nothing',
    load: 'linux',
    online: 'deferred',
    status: { resolve: { needed: true } }
  },
  {
    name: 'releases-anticheat-not-needed-offline-waits-for-nothing',
    load: 'linux',
    online: 'deferred',
    status: { resolve: { needed: false } },
    goOnline: true
  },
  {
    name: 'releases-anticheat-answer-without-needed-downloads-nothing',
    load: 'linux',
    status: { resolve: {} }
  },
  {
    name: 'releases-anticheat-written-logs-nothing',
    load: 'linux',
    status: { resolve: { needed: true } },
    download: { resolve: { written: true } }
  },
  {
    name: 'releases-anticheat-written-with-a-warning-logs-nothing',
    load: 'linux',
    status: { resolve: { needed: true } },
    download: { resolve: { written: true, warning: 'fixture warning' } }
  },
  {
    name: 'releases-anticheat-not-written-warns',
    load: 'linux',
    status: { resolve: { needed: true } },
    download: { resolve: { written: false, warning: 'fixture write warning' } }
  },
  {
    name: 'releases-anticheat-not-written-without-a-warning-logs-nothing',
    load: 'linux',
    status: { resolve: { needed: true } },
    download: { resolve: { written: false } }
  },
  {
    name: 'releases-anticheat-download-rejects-warns',
    load: 'linux',
    status: { resolve: { needed: true } },
    download: { reject: 'download frame lost' }
  },
  {
    name: 'releases-anticheat-download-throws-warns',
    load: 'linux',
    status: { resolve: { needed: true } },
    download: { throws: 'download not sent' }
  },
  {
    name: 'releases-anticheat-status-rejects-warns',
    load: 'linux',
    status: { reject: 'status frame lost' }
  },
  // ----- the fetch itself -----
  {
    name: 'releases-fetch-fails-warns-and-emits-nothing',
    load: 'linux',
    get: { reject: 'getaddrinfo ENOTFOUND fixture.invalid' }
  },
  {
    name: 'releases-fetch-offline-waits-for-the-network',
    load: 'linux',
    online: 'deferred',
    goOnline: true
  },
  {
    name: 'releases-fetch-offline-never-online-fetches-nothing',
    load: 'linux',
    online: 'deferred'
  },
  {
    name: 'releases-monitor-throws-is-a-boot-warning',
    load: 'linux',
    monitorThrows: 'monitor not started'
  },
  // ----- the wine listener -----
  {
    name: 'releases-wine-call-rejects-logs-an-error',
    load: 'linux',
    wine: { reject: 'wine call lost' }
  },
  {
    name: 'releases-wine-call-throws-logs-an-error',
    load: 'linux',
    wine: { throws: 'wine call not sent' }
  },
  {
    name: 'releases-file-with-no-hashes-asks-with-none',
    load: 'linux',
    get: { data: { anticheatFiles: {} } }
  }
]

async function recordReleases(spec: ReleasesSpec): Promise<Golden> {
  const loaded = LOADED[spec.load]
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  const monitor = makeMonitor(
    effects,
    spec.online ?? 'immediate',
    spec.monitorThrows
  )
  const events = new EventEmitter()
  const answers: Record<string, RustAnswer> = {
    [ANSWER_CHANNELS.status]: spec.status ?? { resolve: { needed: false } },
    [ANSWER_CHANNELS.download]: spec.download ?? {
      resolve: { written: true }
    },
    [ANSWER_CHANNELS.wine]: spec.wine ?? { resolve: null }
  }
  const requestRustInvoke = (channel: string, args: unknown[]) => {
    effects.push({ rustInvoke: { channel, args: plain(args) } })
    return answerRust(answers[channel] ?? { resolve: null })
  }
  spies.push(
    jest.spyOn(loaded.utils.axiosClient, 'get').mockImplementation(((
      url: string,
      config?: unknown
    ) => {
      effects.push({ httpGet: { url, config: plain(config) } })
      const get = spec.get ?? { data: RELEASES_FILE }
      return 'reject' in get
        ? Promise.reject(new Error(get.reject))
        : Promise.resolve({ data: get.data })
    }) as never)
  )
  try {
    // The listeners register in the order the boot does: the wine listener (handlers.ts), then the anticheat step.
    loaded.wineListener.registerWineReleasesListener({
      appRuntime: { events },
      requestRustInvoke
    } as unknown as Parameters<
      typeof wineListener.registerWineReleasesListener
    >[0])
    const state = makeState({ events, monitor, requestRustInvoke })
    const steps = loaded.bootstrap.buildBootSteps({})
    runStep(steps, 'anticheat-listener', state)
    effects.push({ listeners: events.listenerCount('releasesInfoReady') })
    runStep(steps, 'releases-fetch', state)
    await flush()
    if (spec.goOnline) {
      monitor.goOnline()
      await flush()
    }
    return {
      case: spec.name,
      input: plain({ ...spec, releasesFile: RELEASES_FILE }),
      effects: plain(effects),
      returned: null
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

// ----- the fake boot state --------------------------------------------------------------------------------------------------

/** Every service `requireServices` insists on: placeholders, except the three the steps under test read. */
const SERVICE_NAMES = [
  'stores',
  'storeRegistry',
  'storeRoot',
  'managers',
  'launcher',
  'commandRunner',
  'runnerStreams',
  'runner',
  'clock',
  'spawnAsync',
  'quit',
  'host',
  'config',
  'gameConfigs',
  'paths',
  'appInfo',
  'onlineMonitor',
  'steamLaunchRuntime',
  'steamInstallRuntime',
  'gogRuntime',
  'legendaryRuntime',
  'nileRuntime',
  'infoCaches',
  'aborts',
  'appRuntime',
  'windowRaiser',
  'steamSession',
  'steamBottle',
  'steamUser',
  'loginWindowSeam'
] as const

type Step = {
  name: string
  run: (ctx: unknown, io: unknown, state: unknown) => void
}

function makeState(parts: {
  events: EventEmitter
  monitor: { runOnceWhenOnline: (callback: () => unknown) => void }
  requestRustInvoke: (channel: string, args: unknown[]) => Promise<unknown>
}) {
  const services: Record<string, unknown> = {}
  for (const name of SERVICE_NAMES) services[name] = {}
  services.onlineMonitor = {
    runOnceWhenOnline: parts.monitor.runOnceWhenOnline
  }
  services.appRuntime = { events: parts.events }
  services.host = { requestRustInvoke: parts.requestRustInvoke }
  return { i18nReady: Promise.resolve(), services }
}

function runStep(
  steps: readonly Step[] | unknown[],
  name: string,
  state: unknown,
  ctx: unknown = {}
): void {
  const step = (steps as Step[]).find((entry) => entry.name === name)
  if (!step) throw new Error(`no boot step named ${name}`)
  step.run(ctx, {}, state)
}

// ----- the store-user reconcile ---------------------------------------------------------------------------------------------

const RECONCILE_CASES: ReconcileSpec[] = [
  // ----- only an exact `false` deletes -----
  {
    name: 'reconcile-false-deletes-the-stored-user',
    answer: { resolve: false }
  },
  { name: 'reconcile-true-deletes-nothing', answer: { resolve: true } },
  { name: 'reconcile-null-deletes-nothing', answer: { resolve: null } },
  {
    name: 'reconcile-undefined-deletes-nothing',
    answer: { resolve: undefined }
  },
  { name: 'reconcile-zero-deletes-nothing', answer: { resolve: 0 } },
  { name: 'reconcile-empty-string-deletes-nothing', answer: { resolve: '' } },
  {
    name: 'reconcile-string-false-deletes-nothing',
    answer: { resolve: 'false' }
  },
  { name: 'reconcile-object-deletes-nothing', answer: { resolve: {} } },
  // ----- failures never delete and never fail boot -----
  {
    name: 'reconcile-rejection-deletes-nothing-and-warns',
    answer: { reject: 'shell not ready' }
  },
  {
    name: 'reconcile-request-throws-deletes-nothing-and-warns',
    answer: { throws: 'request not sent' }
  },
  {
    name: 'reconcile-delete-throws-warns',
    answer: { resolve: false },
    deleteThrows: 'store is read-only'
  },
  {
    name: 'reconcile-monitor-throws-is-a-boot-warning',
    answer: { resolve: false },
    monitorThrows: 'monitor not started'
  },
  // ----- online or not -----
  {
    name: 'reconcile-offline-waits-for-the-network-then-deletes',
    answer: { resolve: false },
    online: 'deferred',
    goOnline: true
  },
  {
    name: 'reconcile-offline-never-online-asks-nothing',
    answer: { resolve: false },
    online: 'deferred'
  },
  {
    name: 'reconcile-offline-waits-then-true-deletes-nothing',
    answer: { resolve: true },
    online: 'deferred',
    goOnline: true
  }
]

async function recordReconcile(spec: ReconcileSpec): Promise<Golden> {
  const loaded = LOADED.linux
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  const monitor = makeMonitor(
    effects,
    spec.online ?? 'immediate',
    spec.monitorThrows
  )
  try {
    loaded.bootstrap.reconcileStoreUsersWhenOnline({
      kvs: {
        configStore: {
          delete: (key: string) => {
            effects.push({ configStoreDelete: key })
            if (spec.deleteThrows) throw new Error(spec.deleteThrows)
          }
        }
      },
      onlineMonitor: { runOnceWhenOnline: monitor.runOnceWhenOnline },
      requestRustInvoke: (channel: string, args: unknown[]) => {
        effects.push({ rustInvoke: { channel, args: plain(args) } })
        if (channel !== RUST_LEGENDARY_IS_LOGGED_IN) {
          return Promise.reject(new Error(`unscripted channel ${channel}`))
        }
        return answerRust(spec.answer)
      }
    } as unknown as Parameters<
      typeof bootstrap.reconcileStoreUsersWhenOnline
    >[0])
    await flush()
    if (spec.goOnline) {
      monitor.goOnline()
      await flush()
    }
    return {
      case: spec.name,
      input: plain({ ...spec, answer: describeAnswer(spec.answer) }),
      effects: plain(effects),
      returned: null
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

/** A scripted answer as JSON-safe data (`undefined` has no JSON form). */
function describeAnswer(answer: RustAnswer): unknown {
  if ('resolve' in answer && answer.resolve === undefined) {
    return { resolve: 'undefined' }
  }
  return answer
}

// ----- the Rosetta probe ------------------------------------------------------------------------------------------------------

const ICON = '/fixture/icon.png'

const RosettaOk = { code: 0 } as const

const ROSETTA_CASES: RosettaSpec[] = [
  {
    name: 'rosetta-mac-available-shows-no-dialog',
    load: 'darwin',
    probe: RosettaOk
  },
  {
    name: 'rosetta-mac-absent-the-probe-spawn-fails',
    load: 'darwin',
    probe: { throws: 'bad CPU type in executable' }
  },
  {
    name: 'rosetta-mac-absent-the-probe-exits-non-zero',
    load: 'darwin',
    probe: { code: 1 }
  },
  {
    name: 'rosetta-mac-absent-the-probe-times-out',
    load: 'darwin',
    probe: { code: null, timedOut: true }
  },
  {
    name: 'rosetta-mac-timed-out-with-a-zero-code-counts-as-absent',
    load: 'darwin',
    probe: { code: 0, timedOut: true }
  },
  {
    name: 'rosetta-mac-absent-the-dialog-rejects-warns',
    load: 'darwin',
    probe: { code: 1 },
    dialogRejects: 'dialog frame lost'
  },
  {
    name: 'rosetta-mac-waits-for-the-i18n-init-and-warns-when-it-rejects',
    load: 'darwin',
    probe: RosettaOk,
    i18nRejects: 'catalogue failed'
  },
  { name: 'rosetta-linux-never-probes', load: 'linux', probe: { code: 1 } },
  { name: 'rosetta-windows-never-probes', load: 'win32', probe: { code: 1 } }
]

async function recordRosetta(spec: RosettaSpec): Promise<Golden> {
  const loaded = LOADED[spec.load]
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  try {
    const i18nReady = spec.i18nRejects
      ? Promise.reject(new Error(spec.i18nRejects))
      : (async () => {
          await flush()
          effects.push({ i18nReady: 'resolved' })
        })()
    loaded.bootstrap.checkRosettaWhenMac(i18nReady, {
      runner: {
        run: (cmd: string, argv: readonly string[], opts: unknown) => {
          effects.push({ run: { cmd, argv: [...argv], opts: plain(opts) } })
          if ('throws' in spec.probe) {
            return Promise.reject(new Error(spec.probe.throws))
          }
          return Promise.resolve({
            code: spec.probe.code,
            stdout: '',
            stderr: '',
            timedOut: spec.probe.timedOut === true
          })
        }
      },
      paths: { windowIcon: ICON },
      dialogs: {
        showMessageBox: (options: unknown) => {
          effects.push({ messageBox: plain(options) })
          return spec.dialogRejects
            ? Promise.reject(new Error(spec.dialogRejects))
            : Promise.resolve({ response: 0 })
        }
      }
    } as unknown as Parameters<typeof bootstrap.checkRosettaWhenMac>[1])
    await flush()
    return {
      case: spec.name,
      input: plain({ ...spec, icon: ICON }),
      effects: plain(effects),
      returned: null
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

// ----- the boot facts line ------------------------------------------------------------------------------------------------------

const GIB = 1024 ** 3

const FACTS_CASES: FactsSpec[] = [
  {
    name: 'boot-facts-linux-x64',
    load: 'linux',
    arch: 'x64',
    release: '6.1.0-fixture',
    cpus: ['Fixture CPU', 'Fixture CPU', 'Fixture CPU', 'Fixture CPU'],
    memoryBytes: 16 * GIB
  },
  {
    name: 'boot-facts-macos-arm64',
    load: 'darwin',
    arch: 'arm64',
    release: '25.0.0',
    cpus: Array.from({ length: 10 }, () => 'Fixture Apple Silicon'),
    memoryBytes: 32 * GIB
  },
  {
    name: 'boot-facts-windows-x64',
    load: 'win32',
    arch: 'x64',
    release: '10.0.26100',
    cpus: ['Fixture Core', 'Fixture Core'],
    memoryBytes: 8 * GIB
  },
  {
    name: 'boot-facts-no-cpu-reported',
    load: 'linux',
    arch: 'x64',
    release: '6.1.0-fixture',
    cpus: [],
    memoryBytes: 4 * GIB
  },
  {
    name: 'boot-facts-memory-rounds-to-the-nearest-gib',
    load: 'linux',
    arch: 'x64',
    release: '6.1.0-fixture',
    cpus: ['Fixture CPU'],
    memoryBytes: Math.round(15.6 * GIB)
  },
  {
    name: 'boot-facts-memory-under-half-a-gib-rounds-to-zero',
    load: 'linux',
    arch: 'arm64',
    release: '6.1.0-fixture',
    cpus: ['Fixture CPU'],
    memoryBytes: Math.round(0.4 * GIB)
  }
]

/** Pins `process.platform` and `process.arch` for the length of `body`. */
async function withProcessFacts<T>(
  platform: string,
  arch: string,
  body: () => Promise<T> | T
): Promise<T> {
  const originalPlatform = Object.getOwnPropertyDescriptor(process, 'platform')
  const originalArch = Object.getOwnPropertyDescriptor(process, 'arch')
  Object.defineProperty(process, 'platform', {
    value: platform,
    configurable: true
  })
  Object.defineProperty(process, 'arch', { value: arch, configurable: true })
  try {
    return await body()
  } finally {
    if (originalPlatform) {
      Object.defineProperty(process, 'platform', originalPlatform)
    }
    if (originalArch) Object.defineProperty(process, 'arch', originalArch)
  }
}

async function recordFacts(spec: FactsSpec): Promise<Golden> {
  const loaded = LOADED[spec.load]
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  // `logBootFacts` logs through the logger's own binding, below the export spies: take the line where the forwarder gets it.
  spies.push(
    jest.spyOn(loaded.forwarder.prototype, 'logLine').mockImplementation(((
      _target: unknown,
      _rotate: boolean,
      level: string,
      prefix: string,
      message: unknown
    ) => {
      effects.push({
        log: { level: level.toLowerCase(), prefix, message: renderLog(message) }
      })
    }) as never),
    jest.spyOn(os, 'release').mockReturnValue(spec.release),
    jest.spyOn(os, 'totalmem').mockReturnValue(spec.memoryBytes),
    jest
      .spyOn(os, 'cpus')
      .mockReturnValue(spec.cpus.map((model) => ({ model })) as never)
  )
  try {
    await withProcessFacts(spec.load, spec.arch, () => {
      const steps = loaded.bootstrap.buildBootSteps({})
      runStep(steps, 'boot-facts', {})
    })
    return {
      case: spec.name,
      input: plain({ ...spec }),
      effects: plain(effects),
      returned: null
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

// ----- the asset-root check -----------------------------------------------------------------------------------------------------

const RUNNERS = ['legendary', 'gogdl', 'nile', 'comet']

const ASSET_ROOT_CASES: AssetRootSpec[] = [
  { name: 'asset-root-all-present-linux', load: 'linux' },
  { name: 'asset-root-all-present-macos', load: 'darwin' },
  { name: 'asset-root-all-present-windows', load: 'win32' },
  {
    name: 'asset-root-app-root-from-the-environment',
    load: 'linux',
    appRootEnv: true
  },
  {
    name: 'asset-root-public-dir-missing-is-a-defect',
    load: 'linux',
    publicDir: false,
    present: []
  },
  {
    name: 'asset-root-one-runner-missing-is-a-defect',
    load: 'linux',
    present: ['legendary', 'gogdl', 'nile']
  },
  {
    name: 'asset-root-no-runner-present-is-a-defect',
    load: 'linux',
    present: []
  },
  {
    name: 'asset-root-native-arch-binary-is-preferred',
    load: 'darwin',
    arch: 'arm64',
    present: ['gogdl', 'nile', 'comet'],
    presentNative: ['legendary']
  },
  {
    name: 'asset-root-native-arch-falls-back-to-x64',
    load: 'darwin',
    arch: 'arm64',
    present: RUNNERS,
    presentNative: []
  },
  {
    name: 'asset-root-native-arch-present-without-an-x64-copy',
    load: 'darwin',
    arch: 'arm64',
    present: [],
    presentNative: RUNNERS
  }
]

async function recordAssetRoot(spec: AssetRootSpec): Promise<Golden> {
  const loaded = LOADED[spec.load]
  const arch = spec.arch ?? 'x64'
  const tmp = mkdtempSync(join(os.tmpdir(), 'gamelib-bootjobs-oracle-'))
  const appRoot = join(tmp, 'app')
  const publicDir = join(appRoot, 'public')
  const effects: Effects = []
  const spies = installSpies(loaded, effects)
  const savedAppRoot = process.env.GAMELIB_APP_ROOT
  try {
    if (spec.publicDir !== false) mkdirSync(publicDir, { recursive: true })
    const lay = (archDir: string, names: string[]) => {
      for (const name of names) {
        const dir = join(publicDir, 'bin', archDir, spec.load)
        mkdirSync(dir, { recursive: true })
        writeFileSync(join(dir, name), '')
      }
    }
    lay('x64', spec.present ?? RUNNERS)
    if (arch !== 'x64') lay(arch, spec.presentNative ?? [])
    if (spec.appRootEnv) process.env.GAMELIB_APP_ROOT = appRoot
    else delete process.env.GAMELIB_APP_ROOT
    await withProcessFacts(spec.load, arch, () => {
      const steps = loaded.bootstrap.buildBootSteps({})
      runStep(steps, 'asset-root-check', {}, { paths: { appRoot, publicDir } })
    })
    const masked = JSON.parse(
      JSON.stringify(effects).split(tmp).join('<tmp>')
    ) as Effects
    return {
      case: spec.name,
      input: plain({ ...spec, arch }),
      effects: masked,
      returned: null
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
    if (savedAppRoot === undefined) delete process.env.GAMELIB_APP_ROOT
    else process.env.GAMELIB_APP_ROOT = savedAppRoot
    rmSync(tmp, { recursive: true, force: true })
  }
}

// ----- the family ---------------------------------------------------------------------------------------------------------------

type Case = { name: string; record: () => Promise<Golden> }

const CASES: Case[] = [
  ...RELEASES_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordReleases(spec)
  })),
  ...RECONCILE_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordReconcile(spec)
  })),
  ...ROSETTA_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordRosetta(spec)
  })),
  ...FACTS_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordFacts(spec)
  })),
  ...ASSET_ROOT_CASES.map((spec) => ({
    name: spec.name,
    record: () => recordAssetRoot(spec)
  }))
]

describe('the boot_jobs goldens', () => {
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
