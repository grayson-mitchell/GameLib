/**
 * The native helper's spawn, line handling, relay and registry oracle (Phase 96-03, D-02, SC2): the
 * `helper_spawn` golden family the Rust `helper/spawn.rs`, `helper/lines.rs` and `helper/registry.rs`
 * owners are held to (record before port, 95.3 Pitfall 1).
 *
 * Drives the real `ensureHelperSpawned`, `classifyInitFlatError` and `createBridgeHelperRegistry` over a
 * scripted long-lived runner (`helperRig.ts`): no process is spawned and no socket is opened, every stream
 * is a string the case wrote. Each step records the long-lived spawn in the step's `spawns` (argv with the
 * program first, then `reply` = id, cwd, sorted env KEYS and `replaceEnv`), and its result holds the entry
 * state (port, init outcome, init error, whether the map still holds it, and whether the port and init
 * promises have settled), the `backend/logger` lines the step produced with their level, and for the
 * registry operations the kills and unregisters each handle saw.
 *
 * The census attributes helper output through the relay text, so every relay line is held as recorded:
 * `bridge helper [<appId>]: <trimmed line>`, INFO for stdout and WARN for stderr, one log line per line.
 *
 * Values bound to the machine or to a run never reach a golden (T-96-05): the registry's `spawnEnv` is a
 * fixed synthetic object (never `process.env`), the env is recorded as KEYS only, and the per-spawn secret,
 * the helper path and the state dir are `<secret>`, `<HELPER>` and `<STATE>` wherever they appear.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte.
 */
import { BRIDGE_SECRET_ENV } from 'backend/storeManagers/steam/bridge/protocol'
import {
  classifyInitFlatError,
  ensureHelperSpawned
} from 'backend/storeManagers/steam/bridge/helperSpawn'
import {
  DEFAULT_STEAM_WAIT_SCHEDULE,
  createBridgeHelperRegistry,
  type BridgeHelperEntry
} from 'backend/storeManagers/steam/bridge/helperRegistry'
import {
  captureHelperLogs,
  createScriptedHelperRunner,
  normaliseHelperSpawn,
  peekSettled,
  runChunkTimeline,
  scrubHelperText,
  type HelperSpawnRecord,
  type ScriptedHelperHandle,
  type TimelineItem
} from 'backend/testUtils/steamBridgeOracle/helperRig'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

// Only the fixed synthetic state dir is faked; every other `mkdirSync` (the harness's fake HOME) is real.
const mockMkdirCalls: Array<{
  path: string
  recursive: boolean
  mode: string | null
}> = []
jest.mock('node:fs', () => {
  const actual = jest.requireActual<typeof import('node:fs')>('node:fs')
  return {
    ...actual,
    mkdirSync: (path: unknown, options: unknown) => {
      if (typeof path === 'string' && path.startsWith('/fixed/')) {
        const o = (options ?? {}) as { recursive?: boolean; mode?: number }
        mockMkdirCalls.push({
          path,
          recursive: o.recursive === true,
          mode: typeof o.mode === 'number' ? `0${o.mode.toString(8)}` : null
        })
        return undefined
      }
      return (actual.mkdirSync as (p: unknown, o: unknown) => unknown)(
        path,
        options
      )
    }
  }
})

const FAMILY = 'helper_spawn'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const HELPER_SPAWN_FLOOR = 1

const HELPER_PATH = '/fixed/bin/steam-bridge-helper'
const STATE_DIR = '/fixed/state/steam-bridge'
const PINNED_DYLIB = '/fixed/pin/libsteam_api.dylib'

const A = '206060'
const B = '1245620'
const STAMP = '[2026-10-17T00:00:00Z]'

/** The helper's own stderr lines, byte for byte (bridge_helper.c's `logts` format). */
const listen = (port: number, appId = A, mode = 'full'): string =>
  `${STAMP} LISTEN 127.0.0.1:${port} appid=${appId} mode=${mode}\n`
const ready = (init: string, appId = A): string =>
  `${STAMP} READY  init=${init} appid=${appId}\n`
const initFailed = (err: string, appId = A, newline = '\n'): string =>
  `${STAMP} INIT   InitFlat failed r=1 err=${err} appid=${appId} (is Steam running + signed in?) -- serving ...${newline}`

const STEAM_NOT_RUNNING = 'Could not determine Steam client install directory'
const NOT_SIGNED_IN = 'ConnectToGlobalUser failed'

const err = (chunk: string): TimelineItem => ({ pipe: 'stderr', chunk })
const out = (chunk: string): TimelineItem => ({ pipe: 'stdout', chunk })
const exitWith = (code: number | null): TimelineItem => ({
  exit: { code, signal: null }
})
const CLOSE: TimelineItem = { close: true }

type Step =
  | {
      op: 'spawn'
      appId: string
      identityOnly?: boolean
      steamApiDylib?: string | null
    }
  | { op: 'chunks'; appId: string; handle?: number; timeline: TimelineItem[] }
  | { op: 'stop'; appId: string }
  | { op: 'hasLive' }
  | { op: 'shutdownAll' }
  | { op: 'getConnection'; appId: string }
  | { op: 'classifyInitFlatError' }

interface SpawnCase {
  id: string
  tag: GateTag
  steps: Step[]
}

const ID = (name: string): string => `helper_spawn--${name}`

const spawn = (
  appId: string,
  options: { identityOnly?: boolean; steamApiDylib?: string | null } = {}
): Step => ({ op: 'spawn', appId, ...options })
const chunks = (
  appId: string,
  timeline: TimelineItem[],
  handle?: number
): Step => ({
  op: 'chunks',
  appId,
  ...(handle === undefined ? {} : { handle }),
  timeline
})
const stop = (appId: string): Step => ({ op: 'stop', appId })

/** A spawn followed by the LISTEN and READY lines of a healthy full-mode helper. */
const healthyStart = (appId = A, port = 64321): Step[] => [
  spawn(appId),
  chunks(appId, [err(listen(port, appId))]),
  chunks(appId, [err(ready('ok', appId))])
]

const CLASSIFY_VECTORS: Array<string | null> = [
  null,
  '',
  STEAM_NOT_RUNNING,
  NOT_SIGNED_IN,
  'Something else entirely',
  `${STEAM_NOT_RUNNING} and ${NOT_SIGNED_IN}`
]

const CASES: SpawnCase[] = [
  // ---- spawns ----
  {
    id: ID('full-unpinned-listen-ready-relay'),
    tag: 'none',
    steps: [
      spawn(A),
      chunks(A, [err(listen(64321))]),
      chunks(A, [err(ready('ok')), out('serving requests\n')])
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** A plain, JSON-safe copy (`undefined` becomes `null`). */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

async function runCase(
  p: SteamBridgeOracleProfile,
  def: SpawnCase
): Promise<GoldenStep[]> {
  const logs = captureHelperLogs()
  mockMkdirCalls.length = 0

  const secrets = new Set<string>()
  const scrub = <T>(value: T): T => {
    let text = JSON.stringify(value) ?? 'null'
    for (const secret of secrets) {
      text = scrubHelperText(text, {
        helperPath: HELPER_PATH,
        stateDir: STATE_DIR,
        secret
      })
    }
    text = scrubHelperText(text, {
      helperPath: HELPER_PATH,
      stateDir: STATE_DIR,
      secret: ''
    })
    return JSON.parse(text) as T
  }

  const rig = createScriptedHelperRunner((record: HelperSpawnRecord) => {
    const secret = record.env[BRIDGE_SECRET_ENV]
    if (secret) secrets.add(secret)
    const normalised = normaliseHelperSpawn(record, {
      helperPath: HELPER_PATH,
      stateDir: STATE_DIR,
      secret: secret ?? ''
    })
    p.scriptSpawn(normalised.reply)
    void p.runHelper(normalised.argv)
  })

  const registry = createBridgeHelperRegistry({
    steamWaitSchedule: DEFAULT_STEAM_WAIT_SCHEDULE,
    helperPath: () => HELPER_PATH,
    // A fixed synthetic env, never `process.env` (T-96-05).
    spawnEnv: () => ({ PATH: '/usr/bin' })
  })
  const deps = {
    runner: rig.runner,
    openExternal: { openExternal: () => Promise.resolve() },
    bridgeHelpers: registry,
    paths: { steamBridgeHelperStateDir: STATE_DIR }
  }

  // Every entry a spawn created, per appId, in spawn order.
  const entries = new Map<string, BridgeHelperEntry[]>()
  const entryOf = (appId: string, handle?: number): BridgeHelperEntry => {
    const list = entries.get(appId) ?? []
    const entry = list[handle ?? list.length - 1]
    if (!entry) throw new Error(`no spawned entry for ${appId} #${handle}`)
    return entry
  }

  const entryState = async (entry: BridgeHelperEntry) => ({
    appId: entry.appId,
    port: entry.port,
    initOutcome: entry.initOutcome,
    initError: entry.initError,
    identityOnly: entry.identityOnly,
    inMap: registry.helpers.get(entry.appId) === entry,
    portReady: await peekSettled(entry.portReady),
    initReady: await peekSettled(entry.initReady)
  })

  const takeLogs = () => scrub(logs.take())
  const takeMkdirs = () =>
    scrub(
      mockMkdirCalls.splice(0).map((c) => ({
        path: c.path,
        recursive: c.recursive,
        mode: c.mode
      }))
    )
  const handleStates = () =>
    rig.handles.map((h, index) => ({
      index,
      id: h.id,
      kills: h.kills,
      unregisters: h.unregisters()
    }))

  const steps: GoldenStep[] = []
  for (const step of def.steps) {
    switch (step.op) {
      case 'spawn': {
        const before = registry.helpers.get(step.appId)
        const options: {
          identityOnly?: boolean
          steamApiDylib?: string | null
        } = {}
        if (step.identityOnly !== undefined)
          options.identityOnly = step.identityOnly
        if (step.steamApiDylib !== undefined)
          options.steamApiDylib = step.steamApiDylib
        const entry = ensureHelperSpawned(deps, step.appId, options)
        const list = entries.get(step.appId) ?? []
        if (!list.includes(entry)) list.push(entry)
        entries.set(step.appId, list)
        const result = {
          entry: await entryState(entry),
          reusedLiveEntry: before === entry,
          spawnCount: rig.spawns.length,
          mkdirs: takeMkdirs(),
          logs: takeLogs()
        }
        steps.push(
          recordStep(
            p,
            'spawn',
            {
              appId: step.appId,
              identityOnly: step.identityOnly ?? null,
              steamApiDylib: step.steamApiDylib ?? null
            },
            result
          )
        )
        break
      }
      case 'chunks': {
        const entry = entryOf(step.appId, step.handle)
        await runChunkTimeline(
          entry.child as ScriptedHelperHandle,
          step.timeline
        )
        const held = registry.helpers.get(step.appId)
        const result = {
          entry: await entryState(entry),
          mapHoldsSpawn: held
            ? (entries.get(step.appId) ?? []).indexOf(held)
            : null,
          logs: takeLogs()
        }
        steps.push(
          recordStep(
            p,
            'chunks',
            {
              appId: step.appId,
              handle: step.handle ?? null,
              timeline: step.timeline
            },
            result
          )
        )
        break
      }
      case 'stop': {
        registry.stop(step.appId)
        steps.push(
          recordStep(
            p,
            'stop',
            { appId: step.appId },
            { handles: handleStates(), logs: takeLogs() }
          )
        )
        break
      }
      case 'shutdownAll': {
        registry.shutdownAll()
        steps.push(
          recordStep(
            p,
            'shutdownAll',
            {},
            { handles: handleStates(), logs: takeLogs() }
          )
        )
        break
      }
      case 'hasLive': {
        steps.push(recordStep(p, 'hasLive', {}, { value: registry.hasLive() }))
        break
      }
      case 'getConnection': {
        steps.push(
          recordStep(
            p,
            'getConnection',
            { appId: step.appId },
            { connection: scrub(registry.getConnection(step.appId)) }
          )
        )
        break
      }
      case 'classifyInitFlatError': {
        steps.push(
          recordStep(
            p,
            'classifyInitFlatError',
            { vectors: CLASSIFY_VECTORS },
            {
              outcomes: CLASSIFY_VECTORS.map((input) => ({
                input,
                answer: classifyInitFlatError(input)
              }))
            }
          )
        )
        break
      }
    }
  }
  // T-96-05: the secret is 64 lowercase hex, and no recorded byte holds it.
  const recorded = JSON.stringify(steps)
  for (const secret of secrets) {
    expect(secret).toMatch(/^[0-9a-f]{64}$/)
    expect(recorded).not.toContain(secret)
  }
  expect(recorded).not.toContain(STATE_DIR)
  expect(recorded).not.toContain(HELPER_PATH)
  return steps.map((s) => plain(s) as GoldenStep)
}

describe('steam bridge oracle: helper_spawn', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const steps = await runCase(p, def)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, { family: FAMILY, case: def.id, tag: def.tag, steps }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, HELPER_SPAWN_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, HELPER_SPAWN_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_SPAWN_FLOOR)
  })
})
