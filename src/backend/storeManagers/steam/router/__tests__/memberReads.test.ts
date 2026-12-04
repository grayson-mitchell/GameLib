/**
 * The sync member reads (Phase 90.2, 90.2-23, T-90.2-53).
 *
 * Parity: the TS bottle-eligibility rule (`isNativeFromMirror`, `isBottleEligibleFromMirror`) is a copy of Rust's one
 * rule, so it is replayed over every recorded `golden/route` case whose op is `is-native` or `bottle-eligible`: the
 * mirror is seeded from the case's `seed.metadata`, the host from its `platform`, and the TS answer must equal the
 * recorded one. A case whose recording changed the game's metadata drove a platform capture (the async path, not the
 * sync rule) and is compared only if it is not listed in `ASYNC_PATH_CASES`; an unlisted capture fails the test, so the
 * allowance can only grow by name. Each op keeps at least one compared case.
 *
 * The library mirror reads: `findSteamGameInfo` fires the enrichment in Rust on the same need test `findGameInfo` used,
 * never awaits it, and logs a miss once per appId.
 *
 * No module mocks (the backend DI ratchet): the host is `jest.replaceProperty` on the environment module, the logger a
 * `jest.spyOn`, and the install path a real temp directory that the availability test removes.
 */
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import type { ManagerDeps } from 'backend/services/types'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import { RUST_STEAMLAUNCH_ENRICH } from 'common/types/sidecarTransport'
import {
  findSteamGameInfo,
  isBottleEligibleFromMirror,
  isNativeFromMirror,
  isSteamGameAvailable,
  steamExtraInfo
} from '../memberReads'

let mockLogWarning: jest.SpyInstance

beforeEach(() => {
  jest.replaceProperty(environment, 'isMac', true)
  mockLogWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
})

afterEach(() => {
  jest.restoreAllMocks()
})

const GOLDEN_ROUTE = join(
  __dirname,
  '../../../../../../src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route'
)

interface GoldenStep {
  op: string
  input: { appId: string }
  result: { answer: unknown; metadata: unknown }
}
interface GoldenCase {
  case: string
  platform: string
  seed: { metadata: Record<string, Record<string, unknown>> }
  steps: GoldenStep[]
}

/** Recorded cases whose step drove a platform capture, by name. Empty: no recorded member read captures today. */
const ASYNC_PATH_CASES: ReadonlySet<string> = new Set<string>()

const PARITY_OPS = ['is-native', 'bottle-eligible'] as const

function loadCases(): GoldenCase[] {
  return readdirSync(GOLDEN_ROUTE)
    .filter((f) => f.startsWith('route--') && f.endsWith('.json'))
    .map(
      (f) =>
        JSON.parse(readFileSync(join(GOLDEN_ROUTE, f), 'utf8')) as GoldenCase
    )
    .filter((c) =>
      c.steps.some((s) => (PARITY_OPS as readonly string[]).includes(s.op))
    )
}

function mirrorDeps(metadata: Record<string, unknown>): ManagerDeps {
  return {
    stores: {
      steam: {
        steamMetadataStore: {
          get: (appId: string) => metadata[appId] as never
        }
      }
    }
  } as unknown as ManagerDeps
}

/** The recorded answer for a step: `is-native` records a boolean, `bottle-eligible` the verdict's `eligible`. */
function recordedAnswer(step: GoldenStep): boolean {
  if (step.op === 'is-native') return step.result.answer as boolean
  return (step.result.answer as { eligible: boolean }).eligible
}

function tsAnswer(step: GoldenStep, deps: ManagerDeps): boolean {
  return step.op === 'is-native'
    ? isNativeFromMirror(deps, step.input.appId)
    : isBottleEligibleFromMirror(deps, step.input.appId)
}

describe('the bottle-eligibility rule replays every recorded is-native and bottle-eligible case', () => {
  const cases = loadCases()
  const compared = cases.flatMap((c) =>
    c.steps
      .filter((s) => (PARITY_OPS as readonly string[]).includes(s.op))
      .map((step) => ({ c, step }))
  )

  it('finds a recorded case for each op (never an empty set)', () => {
    for (const op of PARITY_OPS) {
      const ofOp = compared.filter(
        ({ c, step }) => step.op === op && !ASYNC_PATH_CASES.has(c.case)
      )
      expect(ofOp.length).toBeGreaterThan(0)
    }
  })

  it('lists by name every case whose recording changed the metadata (a platform capture)', () => {
    const captured = compared
      .filter(
        ({ c, step }) =>
          JSON.stringify(step.result.metadata ?? null) !==
          JSON.stringify(c.seed.metadata[step.input.appId] ?? null)
      )
      .map(({ c }) => c.case)
    expect(captured.filter((name) => !ASYNC_PATH_CASES.has(name))).toEqual([])
  })

  it('lists no case that is not recorded', () => {
    const names = new Set(cases.map((c) => c.case))
    for (const name of ASYNC_PATH_CASES) expect(names.has(name)).toBe(true)
  })

  it.each(
    compared
      .filter(({ c }) => !ASYNC_PATH_CASES.has(c.case))
      .map(({ c, step }) => [c.case, step.op, c, step] as const)
  )('%s (%s): the TS answer equals the recorded one', (_name, _op, c, step) => {
    jest.replaceProperty(environment, 'isMac', c.platform === 'darwin')
    const deps = mirrorDeps(c.seed.metadata)
    expect(tsAnswer(step, deps)).toBe(recordedAnswer(step))
  })
})

describe('findSteamGameInfo', () => {
  const ENTRY = {
    app_name: '400',
    runner: 'steam',
    art_cover: 'cover.jpg',
    is_installed: true,
    install: { install_path: '/g/Portal' }
  }

  function libraryDeps(
    library: Record<string, object>,
    metadata: Record<string, object>,
    enrichReply: () => Promise<unknown> = () => Promise.resolve('settled')
  ) {
    const calls: Array<{ channel: string; args: unknown[] }> = []
    const noteSteamAuthTrigger = jest.fn()
    const deps = {
      steamSession: {
        libraryState: { library: { get: (id: string) => library[id] } },
        gameSession: { loggedEmptyGameInfoMisses: new Set<string>() },
        authTrigger: { noteSteamAuthTrigger }
      },
      stores: {
        steam: { steamMetadataStore: { get: (id: string) => metadata[id] } }
      },
      requestRustInvoke: (channel: string, args: unknown[]) => {
        calls.push({ channel, args })
        return enrichReply()
      }
    } as unknown as ManagerDeps
    return { deps, calls, noteSteamAuthTrigger }
  }

  const CAPTURED = { platformsCaptured: true, steamDepotSignal: 'windows' }

  it('answers the mirror entry and sends no enrichment when art and platforms are captured', () => {
    const { deps, calls } = libraryDeps(
      { '400': ENTRY },
      {
        '400': { ...CAPTURED, is_windows_native: true, is_mac_native: false }
      }
    )
    expect(findSteamGameInfo(deps, '400')).toBe(ENTRY)
    expect(calls).toEqual([])
  })

  it('fires one steamlaunch_enrich, unawaited, when the art was never fetched', () => {
    const entry = { ...ENTRY, art_cover: '' }
    const { deps, calls } = libraryDeps(
      { '400': entry },
      { '400': { platformsCaptured: true, is_windows_native: true } }
    )
    expect(findSteamGameInfo(deps, '400')).toBe(entry)
    expect(calls).toEqual([
      { channel: RUST_STEAMLAUNCH_ENRICH, args: [{ appId: '400' }] }
    ])
  })

  it('fires the enrichment when the platforms were never captured', () => {
    const { deps, calls } = libraryDeps({ '400': ENTRY }, {})
    findSteamGameInfo(deps, '400')
    expect(calls).toHaveLength(1)
  })

  it('never fires for a delisted game (no re-fetch loop)', () => {
    const { deps, calls } = libraryDeps(
      { '400': { ...ENTRY, art_cover: '', is_delisted: true } },
      {}
    )
    findSteamGameInfo(deps, '400')
    expect(calls).toEqual([])
  })

  it('catches a rejected enrichment and logs it, never an unhandled rejection', async () => {
    const { deps } = libraryDeps({ '400': ENTRY }, {}, () =>
      Promise.reject(new Error('steamlaunch:not-ready'))
    )
    findSteamGameInfo(deps, '400')
    await new Promise((resolve) => setImmediate(resolve))
    expect(mockLogWarning).toHaveBeenCalledTimes(1)
    expect(String(mockLogWarning.mock.calls[0][0][0])).toContain(
      'background metadata fetch for appId 400'
    )
  })

  it('answers undefined on a miss and logs it once per appId', () => {
    const { deps, calls } = libraryDeps({}, {})
    expect(findSteamGameInfo(deps, '7')).toBeUndefined()
    expect(findSteamGameInfo(deps, '7')).toBeUndefined()
    expect(mockLogWarning).toHaveBeenCalledTimes(1)
    expect(calls).toEqual([])
  })

  it('steamExtraInfo labels the game-page trigger and answers the extra or the default', async () => {
    const extra = {
      reqs: [],
      about: { description: 'd', shortDescription: 's' }
    }
    const { deps, noteSteamAuthTrigger } = libraryDeps(
      { '400': { ...ENTRY, extra }, '401': ENTRY },
      { '400': CAPTURED, '401': CAPTURED }
    )
    await expect(steamExtraInfo(deps, '400')).resolves.toBe(extra)
    await expect(steamExtraInfo(deps, '401')).resolves.toEqual({
      reqs: [],
      about: { description: '', shortDescription: '' }
    })
    expect(noteSteamAuthTrigger).toHaveBeenCalledWith('game-page')
  })

  it('isSteamGameAvailable answers installed-and-on-disk only', async () => {
    const installPath = mkdtempSync(join(tmpdir(), 'gamelib-member-reads-'))
    const onDisk = { ...ENTRY, install: { install_path: installPath } }
    try {
      const { deps } = libraryDeps(
        { '400': onDisk, '401': { ...onDisk, is_installed: false } },
        { '400': CAPTURED, '401': CAPTURED }
      )
      await expect(isSteamGameAvailable(deps, '400')).resolves.toBe(true)
      await expect(isSteamGameAvailable(deps, '401')).resolves.toBe(false)
      await expect(isSteamGameAvailable(deps, '402')).resolves.toBe(false)
      rmSync(installPath, { recursive: true, force: true })
      await expect(isSteamGameAvailable(deps, '400')).resolves.toBe(false)
    } finally {
      rmSync(installPath, { recursive: true, force: true })
    }
  })
})
