/**
 * The redist rig for the Phase 95.1 shared-redist oracles (95.1-01): the arrangement the `redist_run`
 * recorder drives the real `createSharedRedistInstaller().installSteamBridgeSharedRedists` through, on
 * a `withSteamBridgeOracleProfile` fake HOME.
 *
 * What it scripts, and what it leaves real:
 *  - `runWineCommand` is scripted per call, in arrival order: `{ code, stdout }`, a function of the
 *    command that returns one, `{ throws }`, or a hang (the promise never settles until the case calls
 *    `expireHung`, which moves the clock past the bound and fires the TS timer). Every call is recorded
 *    as a `wine_run_command` entry in the step's `rust` list, in true call order with the rustInvoke
 *    entries, carrying `{ command, timeoutMs }`. `command` is the exact WineCommandArgs object the TS
 *    passed; `timeoutMs` is the bound the TS armed for that call, read from the timer the TS started
 *    around it (REDIST_PROCESS_TIMEOUT_MS for an installer, REG_TIMEOUT_MS for a registry step),
 *    never typed by a case. A wine call with no queued reply and no default (`scriptWineDefault`) rejects
 *    and fails the case at `finish`.
 *  - the ledger gate channels (`store_version_gate`, `store_backup_file`) are answered by
 *    `createFakeBottleGateRust` over the real ledger file and are NOT recorded: their effects are the
 *    step's `files` (a backup it made) and the ledger bytes in the step's `result`.
 *  - every other rustInvoke channel goes to the profile's scripted Rust seam (`profile.scriptRust`) and
 *    is recorded there: `steaminstall_shared_redist`, `steaminstall_cancel` and the `engine_*` calls of
 *    a session end. The session end's `wineserver -k` is a helper run (`profile.scriptSpawn`, recorded
 *    in `spawns`).
 *  - the known-fix opt-in is a real profile file under the fake HOME (`seedKnownFix`), read by the
 *    production `readKnownFixProfile`; the ledger, the bottle directory and the status frames are the
 *    production code's.
 *
 * Time: the profile pins `Date`; the TS bound timers are real timers, so the rig watches the global
 * `setTimeout` (a passthrough spy) to read each bound, and `expireHung` fires the watched timer by
 * hand. Nothing is mocked at module level. The rig spawns nothing.
 */
import { existsSync, readFileSync } from 'fs'
import { join } from 'path'
import type { GameSettings } from 'common/types'
import {
  RUST_STORE_BACKUP_FILE,
  RUST_STORE_VERSION_GATE
} from 'common/types/sidecarTransport'
import type { RequestRustInvoke } from 'backend/host'
import {
  createFakeBottleGateRust,
  type FakeBottleGateOptions
} from 'backend/testUtils/fakeBottleGateRust'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
import { createTestSteamInstallRuntime } from 'backend/testUtils/testSteamInstallRuntime'
import type { SharedRedistInstaller } from 'backend/storeManagers/steam/bridge/sharedRedistInstall'
import type { InstallScriptEntry } from 'backend/storeManagers/steam/bridge/sharedRedists'
import {
  seedFiles,
  type RecordedRust,
  type SteamBridgeOracleProfile
} from './harness'

/** The deps type of the installer under test (the module keeps it private). */
export type RedistDeps = Parameters<
  SharedRedistInstaller['installSteamBridgeSharedRedists']
>[0]

/**
 * The recorded installscript entries the TS suite's fixtures hold, by file name
 * (`228983-vcredist-2010.vdf`, ...): what Rust's `steamfiles_read_installscript` answers for the
 * seven measured depots. Read from the fixture file, never typed.
 */
export function loadRedistEntryFixtures(): Record<
  string,
  InstallScriptEntry[]
> {
  return JSON.parse(
    readFileSync(
      join(
        __dirname,
        '..',
        '..',
        'storeManagers',
        'steam',
        'bridge',
        '__tests__',
        'fixtures',
        'sharedRedists',
        'entries.json'
      ),
      'utf8'
    )
  ) as Record<string, InstallScriptEntry[]>
}

/** The channel a wine call is recorded under. */
export const WINE_RUN_COMMAND = 'wine_run_command'

/** The argument of `runWineCommand`, as the TS passes it. */
type WineCommand = Parameters<RedistDeps['commandRunner']['runWineCommand']>[0]

/** What a scripted wine call answers. */
export type WineReply =
  | { code: number; stdout: string }
  | { throws: string }
  | { hangs: true }

/** A wine reply, or a function of the command the TS passed (it may return any reply). */
export type WineScript = WineReply | ((command: WineCommand) => WineReply)

/** A registry query that finds nothing. */
export const REG_ABSENT: WineReply = { code: 1, stdout: '' }
/** A call that exits 0 with no output. */
export const EXIT_OK: WineReply = { code: 0, stdout: '' }
/** A call that never settles until `expireHung`. */
export const HANGS: WineReply = { hangs: true }

export interface RedistRig {
  /** The deps handed to `installSteamBridgeSharedRedists`. */
  readonly deps: RedistDeps
  /** The gate-aware, recording `requestRustInvoke` the deps carry. */
  readonly requestRustInvoke: RequestRustInvoke
  /** Queues the replies of the next wine calls, in arrival order. */
  scriptWine(...replies: WineScript[]): void
  /**
   * Answers every wine call the queue has no reply left for, with `script` (replaces an earlier one;
   * `undefined` removes it). The TS suite's `defaultWine` shape: a case whose wine behaviour is a rule
   * (the registry is empty, one installer fails, the Graphics value is stateful) instead of a count.
   * Every call is recorded as it answers, so the golden carries each reply.
   */
  scriptWineDefault(script: WineScript | undefined): void
  /** `<HOME>/...` seed of a per-game bridge bottle directory (`cxbottle.conf`); returns the seed files. */
  seedBottle(appId: string): Record<string, string>
  /** Seeds `<appId>-steam.profile.json` in the local fixes layer; returns the seed files. */
  seedKnownFix(
    appId: string,
    profileJson: Record<string, unknown>
  ): Record<string, string>
  /**
   * The ledger's path relative to `<HOME>` (for a case that seeds a ledger of its own). The bottle is
   * the app's per-game bridge bottle unless `bottleName` names another (the shared bottle).
   */
  ledgerRel(appId: string, bottleName?: string): string
  /** The ledger file's bytes now, or null when there is none (see `ledgerRel` for `bottleName`). */
  readLedgerBytes(appId: string, bottleName?: string): string | null
  /** True once a wine call is waiting on a hang. */
  hungNow(): boolean
  /** Resolves once a wine call is waiting on a hang (bounded by real time). */
  untilHung(deadlineMs?: number): Promise<void>
  /**
   * Moves the clock past the hung call's bound, fires the TS timer so the call resolves as timed out,
   * and records the call's reply as `{ hangs: true }`. Only after this does the reply exist.
   */
  expireHung(): void
  /** Settings of the per-game bridge bottle of `appId` (the bottle name only). */
  bottleSettings(appId: string): GameSettings
  /** Restores the timer spy and fails the case on an unscripted call, an unused reply or an unexpired hang. */
  finish(): void
  /** Restores the timer spy only (safe to call after `finish`, for a case that failed before it). */
  dispose(): void
}

interface ArmedTimer {
  fn: () => void
  ms: number
  handle: ReturnType<typeof setTimeout>
}

const realNowSetTimeout = (): typeof setTimeout => setTimeout

/** A member-throwing stand-in for a dep the installer must not reach. */
function unreached<T extends object>(name: string): T {
  return new Proxy({} as T, {
    get(_target, prop) {
      throw new Error(`redist rig: unscripted ${name}.${String(prop)}`)
    }
  })
}

const bridgeBottleName = (appId: string): string =>
  `GameLibSteamBridge-${appId}`

/** What a case may change about the rig. */
export interface RedistRigOptions {
  /**
   * How Rust's ledger gate and backup answer (`newer` for every path, a gate that rejects, a backup
   * that cannot be written). Default: answer from the real ledger file.
   */
  gate?: Omit<FakeBottleGateOptions, 'base'>
}

export function createRedistRig(
  profile: SteamBridgeOracleProfile,
  options: RedistRigOptions = {}
): RedistRig {
  const gate = createFakeBottleGateRust(options.gate)
  const queue: WineScript[] = []
  let fallback: WineScript | undefined
  const unscriptedCalls: string[] = []
  const hung: { entry: RecordedRust; timer: ArmedTimer; ms: number }[] = []
  const armed: ArmedTimer[] = []

  // Passthrough spy on the global timer: every bound the TS arms is read from here.
  const realSetTimeout = realNowSetTimeout()
  const spy = jest.spyOn(globalThis, 'setTimeout').mockImplementation(((
    fn: () => void,
    ms?: number,
    ...rest: unknown[]
  ) => {
    const handle = (
      realSetTimeout as unknown as (
        ...a: unknown[]
      ) => ReturnType<typeof setTimeout>
    )(fn, ms, ...rest)
    armed.push({ fn, ms: ms ?? 0, handle })
    return handle
  }) as unknown as typeof setTimeout)

  const runWineCommand: RedistDeps['commandRunner']['runWineCommand'] = ((
    command: WineCommand
  ) => {
    // runBounded arms its timer and calls runWineCommand in the same synchronous turn, so the timer
    // armed last is this call's bound.
    const timer = armed.at(-1)
    if (!timer || !(timer.ms > 0)) {
      throw new Error(
        'redist rig: a wine call arrived with no bound timer armed before it'
      )
    }
    const entry = profile.recordRust(WINE_RUN_COMMAND, [
      { command, timeoutMs: timer.ms }
    ])
    const next = queue.shift() ?? fallback
    if (next === undefined) {
      const message = `unscripted wine call: ${(command.commandParts ?? []).join(' ')}`
      entry.reject = message
      unscriptedCalls.push(message)
      return Promise.reject(new Error(message))
    }
    const reply = typeof next === 'function' ? next(command) : next
    if ('hangs' in reply) {
      hung.push({ entry, timer, ms: timer.ms })
      return new Promise<never>(() => undefined)
    }
    if ('throws' in reply) {
      entry.reject = reply.throws
      return Promise.reject(new Error(reply.throws))
    }
    entry.reply = JSON.parse(JSON.stringify(reply)) as unknown
    return Promise.resolve(reply)
  }) as unknown as RedistDeps['commandRunner']['runWineCommand']

  const requestRustInvoke = ((channel: string, args: unknown[]) =>
    channel === RUST_STORE_VERSION_GATE || channel === RUST_STORE_BACKUP_FILE
      ? gate.requestRustInvoke(channel, args as never)
      : profile.requestRustInvoke(
          channel as never,
          args as never
        )) as unknown as RequestRustInvoke

  const { home, userData } = profile
  const paths = createTestAppPaths(home, {
    userHome: home,
    userData,
    steamSupportPath: join(userData, 'steam_store'),
    fixesPath: join(userData, 'fixes'),
    localFixesPath: join(userData, 'fixes', 'local'),
    bundledFixesPath: join(userData, 'bundled-fixes')
  })
  const config = createTestGlobalConfig({})

  const deps = {
    commandRunner: { runWineCommand },
    spawnAsync: (
      command: string,
      args: string[],
      options?: { timeout?: number }
    ) => profile.runHelper([command, ...args], options?.timeout),
    runner: unreached('runner'),
    config,
    steamBottle: createTestSteamBottle({
      stores: profile.stores,
      config,
      paths
    }),
    steamUser: unreached('steamUser'),
    paths,
    steamLaunchRuntime: createTestSteamLaunchRuntime({ clock: profile.clock }),
    steamInstallRuntime: createTestSteamInstallRuntime(),
    requestRustInvoke,
    sendFrontendMessage: (channel: string, ...args: unknown[]) =>
      profile.sendFrontendMessage(channel, ...args),
    appRuntime: { events: profile.events }
  } as unknown as RedistDeps

  const ledgerRel = (
    appId: string,
    bottleName: string = bridgeBottleName(appId)
  ): string =>
    `Library/Application Support/CrossOver/Bottles/${bottleName}/gamelib-shared-redists.json`

  return {
    deps,
    requestRustInvoke,
    scriptWine: (...replies) => {
      queue.push(...replies)
    },
    scriptWineDefault: (script) => {
      fallback = script
    },
    seedBottle: (appId) =>
      seedFiles(profile, {
        [`Library/Application Support/CrossOver/Bottles/${bridgeBottleName(appId)}/cxbottle.conf`]:
          '[Bottle]\n'
      }),
    seedKnownFix: (appId, profileJson) =>
      seedFiles(profile, {
        [`Library/Application Support/GameLib/fixes/local/${appId}-steam.profile.json`]: `${JSON.stringify(profileJson, null, 2)}\n`
      }),
    ledgerRel,
    readLedgerBytes: (appId, bottleName) => {
      const file = join(home, ...ledgerRel(appId, bottleName).split('/'))
      return existsSync(file) ? readFileSync(file, 'utf8') : null
    },
    hungNow: () => hung.length > 0,
    untilHung: async (deadlineMs = 15_000) => {
      const start = performance.now()
      while (hung.length === 0 && performance.now() - start < deadlineMs) {
        await new Promise((resolve) => setImmediate(resolve))
      }
      if (hung.length === 0) {
        throw new Error('redist rig: no wine call hung within the deadline')
      }
    },
    expireHung: () => {
      const one = hung.shift()
      if (!one) throw new Error('redist rig: expireHung with no hung call')
      profile.advance(one.ms)
      clearTimeout(one.timer.handle)
      one.entry.reply = { hangs: true }
      one.timer.fn()
    },
    bottleSettings: (appId) =>
      ({ wineCrossoverBottle: bridgeBottleName(appId) }) as GameSettings,
    dispose: () => {
      spy.mockRestore()
    },
    finish: () => {
      spy.mockRestore()
      const problems: string[] = []
      if (unscriptedCalls.length > 0) {
        problems.push(`unscripted wine calls: ${unscriptedCalls.join(' | ')}`)
      }
      if (queue.length > 0) {
        problems.push(`${queue.length} scripted wine replies were never used`)
      }
      if (hung.length > 0) {
        problems.push(`${hung.length} hung wine calls were never expired`)
      }
      if (problems.length > 0) {
        throw new Error(`redist rig: ${problems.join('; ')}`)
      }
    }
  }
}
