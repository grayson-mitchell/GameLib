/**
 * detectSteamUpdates after 89-19 (D-03 group 3, D-24, D-31): the TS keeps the I/O (the ACF read, the one batched anonymous
 * PICS call with its timeout, the Steam-process probe) and sends the owner one observation per app per pass. What the
 * owner decides from an observation (stale, current, unknown, the TTL reuse, a failure keeping the prior state) is pinned
 * by the Rust goldens (`golden/updates`), so these tests script the owner's answers and assert what the TS sent and what
 * the mirror holds when the pass resolves.
 */
import {
  createTestSteamLibraryState,
  nextSteamLibraryTestRev,
  seedSteamUpdateState,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import {
  createSteamLibShimFake,
  routeSteamLib,
  type SteamLibShimFake
} from 'backend/testUtils/steamLibShimFake'
import {
  RUST_STEAMLIB_UPDATE_INVALIDATE,
  RUST_STEAMLIB_UPDATE_NEEDS_PICS,
  RUST_STEAMLIB_UPDATE_OBSERVE,
  RUST_STEAMLIB_UPDATE_SET_ESTIMATE
} from 'common/types/sidecarTransport'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import {
  detectSteamUpdates,
  getLastKnownSteamUpdateState,
  invalidateSteamUpdateState,
  recordSteamUpdateEstimate,
  type SteamUpdateDeps,
  type SteamUpdateState
} from '../updateDetection'
import type { SteamUpdateObservation } from '../mirror/updateShims'
import { fsBackedSteamFiles } from '../localFiles/__tests__/fixtures/stubRustSteamFiles'
import { findBridgeInstallBottle } from '../bridgeBottle'
import { listSteamClientPids } from '../steamClientProcess'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logError: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))
jest.mock('../bridgeBottle', () => ({ findBridgeInstallBottle: jest.fn() }))
jest.mock('../bottle', () => ({
  getBottleSteamappsDir: (_p: unknown, name: string) =>
    (globalThis as { __bottleDirs?: Record<string, string> }).__bottleDirs?.[
      name
    ] ?? '/nonexistent'
}))
jest.mock('../steamClientProcess', () => ({ listSteamClientPids: jest.fn() }))

const mockedBottle = findBridgeInstallBottle as jest.Mock
const mockedPids = listSteamClientPids as jest.Mock

const acf = (appId: string, build: string, extra = '', flags = 4) =>
  `"AppState"\n{\n"appid" "${appId}"\n"StateFlags" "${flags}"\n"buildid" "${build}"\n${extra}\n}\n`

/** The state the scripted owner answers for an observation: a stale one at build `target`. */
const staleAt =
  (target: string) =>
  (obs: SteamUpdateObservation): SteamUpdateState => ({
    appId: obs.appId,
    kind: obs.kind,
    state: 'stale',
    installedBuild: obs.candidate?.buildid ?? '',
    targetBuild: target,
    branch: obs.candidate?.betaKey ?? 'public',
    checkedAt: obs.nowMs
  })

/** The state the owner decides for a bridge app whose ACF did not read (`candidate: null`). */
const unreadableAt = (obs: SteamUpdateObservation): SteamUpdateState => ({
  appId: obs.appId,
  kind: obs.kind,
  state: 'unknown',
  installedBuild: '',
  branch: 'public',
  reason: 'acf-unreadable',
  checkedAt: obs.nowMs
})

describe('detectSteamUpdates', () => {
  let root: string
  let bridgeDir: string
  let getProductInfo: jest.Mock
  let deps: SteamUpdateDeps
  let fake: SteamLibShimFake

  const addBridge = (appId: string, build: string, beta?: string) => {
    writeFileSync(
      join(bridgeDir, `appmanifest_${appId}.acf`),
      acf(appId, build, beta ? `"UserConfig"\n{\n"BetaKey" "${beta}"\n}` : '')
    )
  }
  const addNative = (appId: string, build: string, extra = '', flags = 4) =>
    writeFileSync(
      join(root, 'steamapps', `appmanifest_${appId}.acf`),
      acf(appId, build, extra, flags)
    )
  const lib = (...ids: string[]) =>
    ids.forEach((id) =>
      steamLibraryTestHandle(deps.steamSession.libraryState).set(id, {
        is_installed: true
      } as never)
    )
  const pics = (m: Record<string, Record<string, unknown>>) =>
    getProductInfo.mockResolvedValue({
      apps: Object.fromEntries(
        Object.entries(m).map(([id, branches]) => [
          id,
          { appinfo: { depots: { branches } } }
        ])
      )
    })
  /** Script the owner: which apps need PICS, and the state it answers for an observation. */
  const owner = (
    needs: (obs: SteamUpdateObservation) => boolean,
    decide: (obs: SteamUpdateObservation) => SteamUpdateState | null
  ) => {
    fake.reply(RUST_STEAMLIB_UPDATE_NEEDS_PICS, ([obs]) => ({
      needsPics: needs(obs as SteamUpdateObservation)
    }))
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, ([obs]) => {
      const o = obs as SteamUpdateObservation
      return {
        rev: nextSteamLibraryTestRev(),
        appId: o.appId,
        state: decide(o)
      }
    })
  }
  const observed = () =>
    fake
      .callsOn(RUST_STEAMLIB_UPDATE_OBSERVE)
      .map((c) => c.args[0] as SteamUpdateObservation)

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'upd-'))
    mkdirSync(join(root, 'steamapps'))
    bridgeDir = join(root, 'bridge')
    mkdirSync(bridgeDir)
    ;(globalThis as { __bottleDirs?: unknown }).__bottleDirs = {
      b: bridgeDir
    }
    writeFileSync(
      join(root, 'steamapps', 'libraryfolders.vdf'),
      `"libraryfolders"\n{\n"0"\n{\n"path" "${root}"\n}\n}\n`
    )
    getProductInfo = jest.fn()
    mockedBottle.mockReset()
    mockedBottle.mockImplementation((_p: unknown, id: string) =>
      id.startsWith('1') ? 'b' : null
    )
    mockedPids.mockReset()
    mockedPids.mockResolvedValue([1])
    fake = createSteamLibShimFake()
    const files = fsBackedSteamFiles()
    deps = {
      config: { getSettings: () => ({ defaultSteamPath: root }) },
      paths: { userHome: root },
      steamSession: { libraryState: createTestSteamLibraryState() },
      anonymousClient: {
        get: jest.fn().mockResolvedValue({ getProductInfo })
      },
      runner: { run: jest.fn() },
      ...files,
      requestRustInvoke: routeSteamLib(fake, files.requestRustInvoke as never)
    } as unknown as SteamUpdateDeps
  })
  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('sends one observation per app per pass and reads the reply from the mirror when the pass resolves', async () => {
    addBridge('101', '100')
    addBridge('102', '200')
    lib('101', '102')
    pics({
      '101': { public: { buildid: '200' } },
      '102': { public: { buildid: '200' } }
    })
    owner(() => true, staleAt('200'))

    const r = await detectSteamUpdates(deps)

    expect(observed().map((o) => o.appId)).toEqual(['101', '102'])
    expect(r.map((s) => s.appId)).toEqual(['101', '102'])
    expect(getLastKnownSteamUpdateState(deps, '101')).toMatchObject({
      kind: 'bridge',
      state: 'stale',
      targetBuild: '200'
    })
    expect(getLastKnownSteamUpdateState(deps, '102')?.installedBuild).toBe(
      '200'
    )
    expect(getProductInfo).toHaveBeenCalledTimes(1)
    expect(getProductInfo.mock.calls[0]?.[0]).toEqual([101, 102])
  })

  it('an observation carries the ACF fields, the kind, the probes and the pass clock', async () => {
    addBridge('101', '100', 'beta')
    lib('101')
    pics({ '101': { beta: { buildid: '300' } } })
    owner(() => true, staleAt('300'))
    const before = Date.now()

    await detectSteamUpdates(deps, { force: true })

    const [obs] = observed()
    expect(obs).toMatchObject({
      appId: '101',
      kind: 'bridge',
      candidate: {
        steamappsDir: bridgeDir,
        buildid: '100',
        stateFlags: 4,
        bytesToDownload: 0,
        bytesDownloaded: 0,
        scheduledAutoUpdate: 0,
        betaKey: 'beta'
      },
      pics: {
        outcome: 'answer',
        branches: { beta: { buildid: '300' } }
      },
      steamNotRunning: false,
      force: true
    })
    expect(obs?.nowMs).toBeGreaterThanOrEqual(before)
  })

  it('names only the apps the owner says need PICS in the one batched call', async () => {
    addBridge('101', '1')
    addBridge('102', '1')
    addBridge('103', '1')
    lib('101', '102', '103')
    pics({
      '102': { public: { buildid: '2' } }
    })
    owner((o) => o.appId === '102', staleAt('2'))

    await detectSteamUpdates(deps)

    expect(getProductInfo).toHaveBeenCalledTimes(1)
    expect(getProductInfo.mock.calls[0]?.[0]).toEqual([102])
    expect(observed().map((o) => [o.appId, o.pics.outcome])).toEqual([
      ['101', 'notAsked'],
      ['102', 'answer'],
      ['103', 'notAsked']
    ])
  })

  it('makes no PICS call when the owner says no app needs one', async () => {
    addBridge('101', '1')
    lib('101')
    owner(() => false, staleAt('2'))

    await detectSteamUpdates(deps)

    expect(getProductInfo).not.toHaveBeenCalled()
    expect(deps.anonymousClient.get).not.toHaveBeenCalled()
    expect(observed().map((o) => o.pics)).toEqual([{ outcome: 'notAsked' }])
  })

  it('an app the PICS answer has no entry for is observed as an answer with no branches', async () => {
    addBridge('101', '1')
    lib('101')
    getProductInfo.mockResolvedValue({ apps: {} })
    owner(() => true, staleAt('2'))

    await detectSteamUpdates(deps)

    const [obs] = observed()
    expect(obs?.pics.outcome).toBe('answer')
    expect(obs?.pics.branches).toBeUndefined()
  })

  it('a timeout, a rejection and a missing client are observed as timeout, failed and failed', async () => {
    addBridge('101', '100')
    lib('101')
    owner(() => true, staleAt('2'))

    getProductInfo.mockReturnValue(new Promise(() => undefined))
    await detectSteamUpdates(deps, { timeoutMs: 20 })
    getProductInfo.mockRejectedValue(new Error('boom'))
    await detectSteamUpdates(deps, { force: true })
    ;(deps.anonymousClient.get as jest.Mock).mockResolvedValue(null)
    await detectSteamUpdates(deps, { force: true })

    expect(observed().map((o) => o.pics.outcome)).toEqual([
      'timeout',
      'failed',
      'failed'
    ])
  })

  it('bounds a hung anonymous connect at timeoutMs and observes a timeout', async () => {
    addBridge('101', '100')
    lib('101')
    owner(() => true, staleAt('2'))
    let rejectGet: (e: Error) => void = () => undefined
    ;(deps.anonymousClient.get as jest.Mock).mockReturnValue(
      new Promise((_resolve, reject) => {
        rejectGet = reject
      })
    )
    jest.useFakeTimers({ doNotFake: ['nextTick', 'setImmediate'] })
    try {
      const pending = detectSteamUpdates(deps, { force: true, timeoutMs: 3000 })
      await jest.advanceTimersByTimeAsync(3000)
      await pending
      expect(observed().map((o) => o.pics.outcome)).toEqual(['timeout'])
      // a late rejection after the timeout must not surface as unhandled
      rejectGet(new Error('late'))
      await jest.advanceTimersByTimeAsync(10)
    } finally {
      jest.useRealTimers()
    }
  })

  it('probes Steam only for registered installs and reports whether it is definitely not running', async () => {
    addNative('201', '100', '"TargetBuildID" "300"', 6)
    addNative('202', '100')
    lib('201', '202')
    owner(() => false, staleAt('300'))

    mockedPids.mockResolvedValue([1])
    await detectSteamUpdates(deps)
    mockedPids.mockResolvedValue([])
    await detectSteamUpdates(deps)
    mockedPids.mockResolvedValue(undefined)
    await detectSteamUpdates(deps)

    expect(observed().map((o) => [o.kind, o.steamNotRunning])).toEqual([
      ['registered', false],
      ['registered', false],
      ['registered', true],
      ['registered', true],
      ['registered', false],
      ['registered', false]
    ])
    expect(observed()[0]?.candidate).toMatchObject({
      buildid: '100',
      targetBuildId: '300',
      stateFlags: 6
    })

    mockedPids.mockClear()
    addBridge('101', '1')
    lib('101')
    await detectSteamUpdates(deps, { appIds: ['101'] })
    expect(mockedPids).not.toHaveBeenCalled()
  })

  it('skips installs that are neither bridge nor native-registered', async () => {
    lib('301')
    owner(() => false, staleAt('2'))
    expect(await detectSteamUpdates(deps)).toEqual([])
    expect(fake.calls).toEqual([])
  })

  it('a bridge app whose ACF does not read is observed with a null candidate, asks no PICS, and its unknown reaches the mirror', async () => {
    // The bridge mock puts 101 in bottle `b`, but no appmanifest_101.acf is written there.
    lib('101')
    // The scripted owner would say yes: the TS must not ask it for an app with no candidate.
    owner(() => true, unreadableAt)

    const r = await detectSteamUpdates(deps)

    const obs = observed()
    expect(obs).toHaveLength(1)
    expect(obs[0]).toMatchObject({
      appId: '101',
      kind: 'bridge',
      candidate: null,
      pics: { outcome: 'notAsked' }
    })
    expect(
      fake
        .callsOn(RUST_STEAMLIB_UPDATE_NEEDS_PICS)
        .filter((c) => (c.args[0] as SteamUpdateObservation).appId === '101')
    ).toEqual([])
    expect(getProductInfo).not.toHaveBeenCalled()
    const expected: SteamUpdateState = {
      appId: '101',
      kind: 'bridge',
      state: 'unknown',
      installedBuild: '',
      branch: 'public',
      reason: 'acf-unreadable',
      checkedAt: obs[0]?.nowMs ?? -1
    }
    expect(r).toEqual([expected])
    expect(getLastKnownSteamUpdateState(deps, '101')).toEqual(expected)
  })

  it('an unreadable bridge app beside a readable one: PICS names only the readable one, observations go out in library order', async () => {
    addBridge('102', '1')
    lib('101', '102')
    pics({ '102': { public: { buildid: '2' } } })
    owner(
      (o) => o.appId === '102',
      (o) => (o.candidate === null ? unreadableAt(o) : staleAt('2')(o))
    )

    const r = await detectSteamUpdates(deps)

    expect(getProductInfo).toHaveBeenCalledTimes(1)
    expect(getProductInfo.mock.calls[0]?.[0]).toEqual([102])
    const obs = observed()
    expect(obs.map((o) => [o.appId, o.pics.outcome])).toEqual([
      ['101', 'notAsked'],
      ['102', 'answer']
    ])
    expect(obs[0]?.candidate).toBeNull()
    expect(obs[1]?.candidate).toMatchObject({
      steamappsDir: bridgeDir,
      buildid: '1'
    })
    expect(r.map((s) => [s.appId, s.state])).toEqual([
      ['101', 'unknown'],
      ['102', 'stale']
    ])
  })

  it('an observe the owner answers with no state is left out of the results', async () => {
    addBridge('101', '1')
    lib('101')
    owner(
      () => false,
      () => null
    )
    expect(await detectSteamUpdates(deps)).toEqual([])
    expect(getLastKnownSteamUpdateState(deps, '101')).toBeUndefined()
  })

  it('a rejection from the owner ends the pass with what it has, never throwing', async () => {
    addBridge('101', '1')
    addBridge('102', '1')
    lib('101', '102')
    owner(() => false, staleAt('2'))
    let n = 0
    fake.reply(RUST_STEAMLIB_UPDATE_OBSERVE, ([obs]) => {
      const o = obs as SteamUpdateObservation
      if (++n === 2) return Promise.reject(new Error('owner down'))
      return {
        rev: nextSteamLibraryTestRev(),
        appId: o.appId,
        state: staleAt('2')(o)
      }
    })

    const r = await detectSteamUpdates(deps)

    expect(r.map((s) => s.appId)).toEqual(['101'])
  })

  it('the state last read is the one in the mirror: a seeded frame is what the reader sees', () => {
    seedSteamUpdateState(deps.steamSession.libraryState, {
      appId: '101',
      kind: 'bridge',
      state: 'current',
      installedBuild: '1',
      branch: 'public',
      checkedAt: 0
    })
    expect(getLastKnownSteamUpdateState(deps, '101')?.state).toBe('current')
    seedSteamUpdateState(deps.steamSession.libraryState, {
      appId: '101',
      state: null
    })
    expect(getLastKnownSteamUpdateState(deps, '101')).toBeUndefined()
  })

  describe('invalidate and the estimate', () => {
    const seed = () =>
      seedSteamUpdateState(deps.steamSession.libraryState, {
        appId: '101',
        kind: 'bridge',
        state: 'stale',
        installedBuild: '1',
        targetBuild: '2',
        branch: 'public',
        checkedAt: 0
      })

    it('invalidate sends the app, and the mirror no longer holds the state when it resolves', async () => {
      seed()
      fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () => ({
        rev: nextSteamLibraryTestRev(),
        appId: '101',
        state: null
      }))
      await invalidateSteamUpdateState(deps, '101')
      expect(fake.callsOn(RUST_STEAMLIB_UPDATE_INVALIDATE)).toEqual([
        { channel: RUST_STEAMLIB_UPDATE_INVALIDATE, args: [{ appId: '101' }] }
      ])
      expect(getLastKnownSteamUpdateState(deps, '101')).toBeUndefined()
    })

    it('an estimate is sent and the mirror holds the state the owner answers with it', async () => {
      seed()
      const estimate = {
        targetBuild: '2',
        downloadBytes: 1,
        peakBytes: 2,
        oldManifestAvailable: true,
        computedAt: 0
      }
      fake.reply(RUST_STEAMLIB_UPDATE_SET_ESTIMATE, ([a]) => ({
        rev: nextSteamLibraryTestRev(),
        appId: '101',
        state: {
          appId: '101',
          kind: 'bridge',
          state: 'stale',
          installedBuild: '1',
          targetBuild: '2',
          branch: 'public',
          checkedAt: 0,
          estimate: (a as { estimate: unknown }).estimate
        }
      }))
      await recordSteamUpdateEstimate(deps, '101', estimate)
      expect(fake.callsOn(RUST_STEAMLIB_UPDATE_SET_ESTIMATE)[0]?.args).toEqual([
        { appId: '101', estimate }
      ])
      expect(
        getLastKnownSteamUpdateState(deps, '101')?.estimate?.downloadBytes
      ).toBe(1)
    })

    it('a rejection from the owner is swallowed by both and leaves the mirror as it was', async () => {
      seed()
      fake.reply(RUST_STEAMLIB_UPDATE_INVALIDATE, () =>
        Promise.reject(new Error('down'))
      )
      fake.reply(RUST_STEAMLIB_UPDATE_SET_ESTIMATE, () =>
        Promise.reject(new Error('down'))
      )
      await expect(
        invalidateSteamUpdateState(deps, '101')
      ).resolves.toBeUndefined()
      await expect(
        recordSteamUpdateEstimate(deps, '101', {
          targetBuild: '2',
          downloadBytes: 1,
          peakBytes: 2,
          oldManifestAvailable: true,
          computedAt: 0
        })
      ).resolves.toBeUndefined()
      expect(getLastKnownSteamUpdateState(deps, '101')?.state).toBe('stale')
    })
  })
})
