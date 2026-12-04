/**
 * `refreshThroughRust` and `buildRefreshRoots` (Phase 90, 90-18, SC1, P-02, P-03, P-04): the manager side of a Steam
 * Refresh. The Refresh itself is Rust's and is pinned there by the `refresh` goldens; what lives here is what the TS adds:
 * the roots and the in-flight set it sends, the one `steamsvc_refresh` call, the reply it returns, and the bridge
 * launch-target backfill it runs after (the `leg: 'backfill'` calls of `refresh--bridge-bottle-backfill`, replayed).
 */
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { RUST_STEAMSVC_REFRESH } from 'common/types/sidecarTransport'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestSteamUser } from 'backend/testUtils/testSteamUser'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { nextSteamLibraryTestRev } from 'backend/testUtils/steamLibrarySeed'
import * as logger from 'backend/logger'
import * as environment from 'backend/constants/environment'
import * as bottle from '../../bottle'
import * as bridgeBottle from '../../bridgeBottle'
import * as installRoot from '../../library/installRoot'
import { readBridgeVerdict } from '../../bridge/bridgeVerdict'
import { refreshThroughRust } from '../refreshShim'

type Call = { channel: string; args: unknown[] }
/** A reply is the value the channel answers, or a function of the call's args (it may throw, which rejects). */
type Reply = unknown

/** A rustInvoke that answers per channel and records every call; a function reply may throw (it rejects). */
function scripted(replies: Record<string, Reply>) {
  const calls: Call[] = []
  const requestRustInvoke = (channel: string, args: unknown[]) => {
    calls.push({ channel, args })
    const reply = replies[channel]
    try {
      return Promise.resolve(
        typeof reply === 'function'
          ? (reply as (a: unknown[]) => unknown)(args)
          : reply
      )
    } catch (err) {
      return Promise.reject(err instanceof Error ? err : new Error(String(err)))
    }
  }
  return { calls, requestRustInvoke }
}

const game = (appId: string) =>
  steamGameInfoFixture({ app_name: appId, title: `Game ${appId}` })

function setup(replies: Record<string, Reply>, libraryIds: string[] = []) {
  const s = scripted(replies)
  const stores = createTestStores()
  const deps = createTestManagerDeps({
    stores,
    config: createTestGlobalConfig({ defaultSteamPath: '/steam' }),
    requestRustInvoke: s.requestRustInvoke as never,
    steamUser: createTestSteamUser({
      stores,
      rustInvoke: { requestRustInvoke: s.requestRustInvoke as never }
    })
  })
  for (const id of libraryIds) {
    deps.steamSession.libraryState.library.applyReply(
      nextSteamLibraryTestRev(),
      id,
      game(id)
    )
  }
  return { ...s, deps }
}

let isMac: jest.ReplaceProperty<boolean>
let logWarning: jest.SpyInstance
let listReady: jest.SpyInstance
let tmpRoot: string

beforeEach(() => {
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  isMac = jest.replaceProperty(environment, 'isMac', false)
  listReady = jest.spyOn(bridgeBottle, 'listReadyBridgeBottleNames')
  listReady.mockReturnValue([])
  tmpRoot = mkdtempSync(join(tmpdir(), 'refresh-shim-'))
})

afterEach(() => {
  jest.restoreAllMocks()
  rmSync(tmpRoot, { recursive: true, force: true })
})

/** The roots one Refresh sends: what the manager builds, read off the one `steamsvc_refresh` call. */
async function sentRoots(
  deps: Parameters<typeof refreshThroughRust>[0],
  calls: Call[]
): Promise<Record<string, unknown>> {
  calls.length = 0
  await refreshThroughRust(deps)
  const call = calls.find((c) => c.channel === RUST_STEAMSVC_REFRESH)
  return (call?.args[0] as { roots: Record<string, unknown> }).roots
}

const NOOP_REPLY = {
  [RUST_STEAMSVC_REFRESH]: {
    exec: { stdout: '', stderr: 'deferred' },
    bridgeAppIds: []
  }
}

describe('the roots a Refresh sends (buildRefreshRoots)', () => {
  test('off macOS, or with no ready bridge bottle: the native root alone, no bridge fields', async () => {
    const { deps, calls } = setup(NOOP_REPLY, ['10'])
    expect(await sentRoots(deps, calls)).toEqual({
      steamRoot: '/steam',
      bottleSteamappsRoot: null
    })
    isMac.replaceValue(true)
    deps.steamBottle.isSteamBottleProvisioned = () => false
    expect(await sentRoots(deps, calls)).toEqual({
      steamRoot: '/steam',
      bottleSteamappsRoot: null
    })
  })

  test('a provisioned Phase 17 bottle names its steamapps; one the resolver cannot name is null', async () => {
    isMac.replaceValue(true)
    const { deps, calls } = setup(NOOP_REPLY)
    deps.steamBottle.isSteamBottleProvisioned = () => true
    const root = jest
      .spyOn(installRoot, 'getBottleSteamappsRoot')
      .mockReturnValue('/bottle/steamapps')
    expect((await sentRoots(deps, calls)).bottleSteamappsRoot).toBe(
      '/bottle/steamapps'
    )
    root.mockImplementation(() => {
      throw new Error('not provisioned')
    })
    expect((await sentRoots(deps, calls)).bottleSteamappsRoot).toBeNull()
  })

  test('ready bridge bottles: each with its steamapps, and a root per library app, per per-game bottle and per manifest a bottle holds', async () => {
    isMac.replaceValue(true)
    const legacyDir = join(tmpRoot, 'legacy-steamapps')
    mkdirSync(legacyDir)
    writeFileSync(join(legacyDir, 'appmanifest_77.acf'), '')
    writeFileSync(join(legacyDir, 'appmanifest_notes.txt'), '')
    listReady.mockReturnValue(['GameLibSteamBridge', 'GameLibSteamBridge-30'])
    jest
      .spyOn(bottle, 'getBottleSteamappsDir')
      .mockImplementation((_p, name) =>
        name === 'GameLibSteamBridge' ? legacyDir : join(tmpRoot, 'missing')
      )
    jest
      .spyOn(installRoot, 'getBridgeBottleSteamappsRoot')
      .mockImplementation((_d, id) => {
        if (id === '20') throw new Error('unresolvable')
        return `/bottles/${id}/steamapps`
      })
    const { deps, calls } = setup(NOOP_REPLY, ['10', '20'])
    deps.steamBottle.isSteamBottleProvisioned = () => false

    const roots = await sentRoots(deps, calls)

    expect(roots.bridgeBottles).toEqual([
      { name: 'GameLibSteamBridge', steamappsDir: legacyDir },
      { name: 'GameLibSteamBridge-30', steamappsDir: join(tmpRoot, 'missing') }
    ])
    expect(roots.bridgeRootByApp).toEqual({
      '10': '/bottles/10/steamapps',
      '20': null,
      '30': '/bottles/30/steamapps',
      '77': '/bottles/77/steamapps'
    })
  })
})

describe('refreshThroughRust', () => {
  test('one steamsvc_refresh call with the roots and the in-flight installs; the reply is returned and nothing else is called', async () => {
    const { deps, calls } = setup({
      [RUST_STEAMSVC_REFRESH]: {
        exec: { stdout: '2 games synced', stderr: '' },
        bridgeAppIds: []
      }
    })
    deps.steamSession.gameSession.nativeInstallsInFlight.set('20', {} as never)

    const out = await refreshThroughRust(deps)

    expect(out).toEqual({ stdout: '2 games synced', stderr: '' })
    expect(calls).toEqual([
      {
        channel: RUST_STEAMSVC_REFRESH,
        args: [
          {
            roots: { steamRoot: '/steam', bottleSteamappsRoot: null },
            inFlight: ['20']
          }
        ]
      }
    ])
  })

  test('a Refresh that did not sync answers its reason word in stderr', async () => {
    for (const stderr of [
      'deferred',
      'logon-rejected',
      'owned-apps-failed: ownedFailed',
      'sync-failed: steamlib apply refused'
    ]) {
      const exec = { stdout: '', stderr }
      const { deps } = setup({
        [RUST_STEAMSVC_REFRESH]: { exec, bridgeAppIds: [] }
      })
      await expect(refreshThroughRust(deps)).resolves.toEqual(exec)
    }
  })

  test('a rejection from Rust propagates, and a malformed reply throws', async () => {
    const failing = setup({
      [RUST_STEAMSVC_REFRESH]: () => {
        throw new Error('steamsvc_refresh:bad-args')
      }
    })
    await expect(refreshThroughRust(failing.deps)).rejects.toThrow(
      'steamsvc_refresh:bad-args'
    )
    for (const reply of [
      undefined,
      {},
      { exec: 'x', bridgeAppIds: [] },
      { exec: null, bridgeAppIds: [] },
      { exec: { stdout: '' }, bridgeAppIds: [] },
      { exec: { stdout: '', stderr: '' }, bridgeAppIds: [1] }
    ]) {
      const { deps } = setup({ [RUST_STEAMSVC_REFRESH]: reply })
      await expect(refreshThroughRust(deps)).rejects.toThrow('malformed reply')
    }
  })
})

describe('refreshThroughRust: the bridge backfill (refresh--bridge-bottle-backfill)', () => {
  type GoldenLeg = {
    channel: string
    args: unknown[]
    leg: string
    reply: unknown
  }
  const golden = JSON.parse(
    readFileSync(
      join(
        __dirname,
        '../../../../../../src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--bridge-bottle-backfill.json'
      ),
      'utf-8'
    )
  ) as { steps: Array<{ rust: GoldenLeg[] }> }
  const backfillLeg = golden.steps[0]?.rust.find((l) => l.leg === 'backfill')
  if (!backfillLeg) throw new Error('the golden has no backfill leg')

  const lease = { ok: true, leaseId: 1, steamId: '76561190000000001' }
  const refreshReply = {
    exec: { stdout: '2 games synced', stderr: '' },
    bridgeAppIds: ['10']
  }

  test('the lease is acquired open, the PICS read is the golden backfill leg, the launch target is recorded and the lease released', async () => {
    isMac.replaceValue(true)
    listReady.mockReturnValue(['GameLibSteamBridge-10'])
    jest
      .spyOn(bottle, 'getBottleSteamappsDir')
      .mockReturnValue(join(tmpRoot, 'steamapps'))
    jest
      .spyOn(installRoot, 'getBridgeBottleSteamappsRoot')
      .mockReturnValue(join(tmpRoot, 'steamapps'))
    const { deps, calls } = setup(
      {
        [RUST_STEAMSVC_REFRESH]: refreshReply,
        steamsvc_session_acquire_open: lease,
        [backfillLeg.channel]: backfillLeg.reply,
        steamcm_session_release: { ok: true }
      },
      ['10']
    )
    deps.steamBottle.isSteamBottleProvisioned = () => false

    const out = await refreshThroughRust(deps)

    expect(out).toEqual(refreshReply.exec)
    expect(calls.map((c) => c.channel)).toEqual([
      RUST_STEAMSVC_REFRESH,
      'steamsvc_session_acquire_open',
      backfillLeg.channel,
      'steamcm_session_release'
    ])
    expect(calls[2]?.args).toEqual(backfillLeg.args)
    expect(calls[3]?.args).toEqual([{ leaseId: 1 }])
    expect(readBridgeVerdict(deps, '10')?.launchTarget).toEqual({
      executable: 'game.exe',
      installdir: 'SyntheticGame10'
    })
  })

  test('no open session: no backfill, the exec is still returned', async () => {
    const { deps, calls } = setup({
      [RUST_STEAMSVC_REFRESH]: refreshReply,
      steamsvc_session_acquire_open: { ok: false }
    })
    await expect(refreshThroughRust(deps)).resolves.toEqual(refreshReply.exec)
    expect(calls.map((c) => c.channel)).toEqual([
      RUST_STEAMSVC_REFRESH,
      'steamsvc_session_acquire_open'
    ])
  })

  test('a failing PICS read is fail-soft: a warning, the lease released, the exec returned', async () => {
    const { deps, calls } = setup({
      // a fresh app id: the store the test deps share may already hold app 10's recorded target
      [RUST_STEAMSVC_REFRESH]: { ...refreshReply, bridgeAppIds: ['11'] },
      steamsvc_session_acquire_open: lease,
      [backfillLeg.channel]: () => {
        throw new Error('pics down')
      },
      steamcm_session_release: { ok: true }
    })

    await expect(refreshThroughRust(deps)).resolves.toEqual(refreshReply.exec)

    expect(calls.map((c) => c.channel).at(-1)).toBe('steamcm_session_release')
    expect(logWarning).toHaveBeenCalled()
  })
})
