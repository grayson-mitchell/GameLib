/**
 * The install form's two bridge-and-bottle writes, `persistInstallFormWineVersion` (D-14) and
 * `handleSetSteamBridgeUserRoute` (D-51-10/11), moved unchanged with their cases out of `installFormIpc.test.ts` when
 * 90.2-25 deleted `installFormIpc.ts` (the verdict read, `getSteamBottleEligibilityVerdict`, is Rust's since 90.2-22).
 *
 * The real (unmocked) `bridge/bridgeVerdict.ts` writers run against a backing Map, and the real `readBridgeVerdict`
 * proves the write persisted.
 */
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'

// 34.13 review A-04/A-15: the seam cross-checks the submitted `bin` against the engines GameLib itself detected, so
// the detector is part of this trust boundary and must be drivable per-test.
const mockGetAlternativeWine = jest.fn()

import * as logger from 'backend/logger'
import { readBridgeVerdict } from '../bridgeVerdict'
import {
  persistInstallFormWineVersion,
  handleSetSteamBridgeUserRoute
} from '../bridgeInstallForm'
import type { WineInstallation } from 'common/types'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { createScriptedRunner } from 'backend/testUtils/scriptedRunner'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'

const steamBottleConfigStore = {
  get: jest.fn(),
  get_nodefault: jest.fn(),
  set: jest.fn()
}
const steamMetadataStore = { get: jest.fn(), set: jest.fn() }

// 66.3-15: the bottle helpers are read through the deps slice, so they are plain mocks here.
const mockedPersistBottleWineVersion = jest.fn()
const steamBottle = {
  persistBottleWineVersion: mockedPersistBottleWineVersion,
  getSteamBottleSettings: jest.fn()
} as never

const steamTestDeps = createTestManagerDeps({
  steamBottle,
  stores: createTestStores({
    steam: { steamBottleConfigStore, steamMetadataStore } as never
  })
})

const wineDeps = {
  sendFrontendMessage: jest.fn(),
  steamBottle,
  paths: createTestAppPaths('/fake/root'),
  runner: createScriptedRunner([]),
  config: {
    getAlternativeWine: (...a: unknown[]) => mockGetAlternativeWine(...a)
  } as never,
  stores: createTestStores()
}

const mockedMetadataGet = steamMetadataStore.get

const persistedEngine: WineInstallation = {
  bin: '/opt/crossover/bin/wine',
  name: 'CrossOver 24',
  type: 'crossover'
}

// A second detected engine, distinct from persistedEngine.
const sentinelGlobalEngine: WineInstallation = {
  bin: '/sentinel/global/bin/wine',
  name: 'SentinelGlobalEngine',
  type: 'toolkit'
}

let logWarning: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
  mockedMetadataGet.mockReturnValue(undefined)
  // Default: the engine the persist specs submit IS detected.
  mockGetAlternativeWine.mockResolvedValue([
    persistedEngine,
    sentinelGlobalEngine
  ])
})

describe('persistInstallFormWineVersion — D-14', () => {
  it('D-14: a valid CrossOver engine is persisted and returns done', async () => {
    const result = await persistInstallFormWineVersion(
      wineDeps,
      persistedEngine
    )

    expect(result).toEqual({ status: 'done' })
    expect(mockedPersistBottleWineVersion).toHaveBeenCalledTimes(1)
    expect(mockedPersistBottleWineVersion).toHaveBeenCalledWith({
      bin: persistedEngine.bin,
      name: persistedEngine.name,
      type: persistedEngine.type
    })
  })

  it('D-14 containment: the renderer object is NOT persisted by reference and unknown keys are dropped', async () => {
    const polluted = { ...persistedEngine, polluted: 'yes' }

    await persistInstallFormWineVersion(wineDeps, polluted)

    const persistedArg = mockedPersistBottleWineVersion.mock.calls[0][0]
    expect(persistedArg).not.toBe(polluted)
    expect(Object.keys(persistedArg)).not.toContain('polluted')
  })

  it.each([
    null,
    undefined,
    'crossover',
    42,
    {},
    { bin: '', name: 'X', type: 'crossover' },
    { bin: '/x', name: '', type: 'crossover' },
    { bin: '/x', name: 'X', type: 'evil' },
    { bin: '/x', name: 'X', type: 'crossover', lib: 7 }
  ])(
    'T-34.13-07-02: structurally invalid payload %p is rejected before the store write',
    async (badPayload) => {
      const result = await persistInstallFormWineVersion(wineDeps, badPayload)

      expect(result.status).toBe('error')
      expect(mockedPersistBottleWineVersion).not.toHaveBeenCalled()
    }
  )

  it('Deferred-idea guard: a toolkit (GPTK) engine is ACCEPTED by the backend', async () => {
    const result = await persistInstallFormWineVersion(
      wineDeps,
      sentinelGlobalEngine
    )

    expect(result).toEqual({ status: 'done' })
    expect(mockedPersistBottleWineVersion).toHaveBeenCalledTimes(1)
  })

  // ── 34.13 review A-04 / A-15: PROVENANCE ────────────────────────────────
  //
  // Everything above validates SHAPE. The end of this chain is a SPAWN:
  // getSteamBottleSettings() hands the persisted value to runWineCommand,
  // launcher.ts does `wineVersion.bin.replaceAll("'", '')` and executes it,
  // and wineserver is spawned with no existence check at all. validWine()
  // is purely existsSync(bin) — it proves the file is THERE, never that
  // GameLib discovered it. 539bc979c's `type === 'crossover'` fast-path
  // does not help: a payload DECLARING that type bypasses it entirely.
  //
  // The known-bad is the review's own literal:
  //   { bin: '/Users/x/Downloads/anything', name: 'X', type: 'crossover' }
  const ATTACKER_PAYLOAD: WineInstallation = {
    bin: '/Users/x/Downloads/anything',
    name: 'X',
    type: 'crossover'
  }

  it('A-15: a well-SHAPED payload whose bin is not among the detected engines is refused', async () => {
    mockGetAlternativeWine.mockResolvedValue([persistedEngine])

    const result = await persistInstallFormWineVersion(
      wineDeps,
      ATTACKER_PAYLOAD
    )

    expect(result).toEqual({ status: 'error', error: 'unknown-bin' })
    expect(mockedPersistBottleWineVersion).not.toHaveBeenCalled()
  })

  it('A-15: declaring type "crossover" does not buy a bypass — the SHAPE guards all pass and it is still refused', async () => {
    mockGetAlternativeWine.mockResolvedValue([persistedEngine])

    // Prove the payload is structurally valid: every field the pre-A-15
    // seam checked is well-formed, so the ONLY thing rejecting it is
    // provenance.
    expect(typeof ATTACKER_PAYLOAD.bin).toBe('string')
    expect(ATTACKER_PAYLOAD.bin.length).toBeGreaterThan(0)
    expect(typeof ATTACKER_PAYLOAD.name).toBe('string')
    expect(ATTACKER_PAYLOAD.type).toBe('crossover')

    const result = await persistInstallFormWineVersion(
      wineDeps,
      ATTACKER_PAYLOAD
    )

    expect(result.error).toBe('unknown-bin')
  })

  it('A-15 DISCRIMINATOR: a DETECTED engine is still persisted — the gate cannot pass by refusing everything', async () => {
    mockGetAlternativeWine.mockResolvedValue([
      persistedEngine,
      ATTACKER_PAYLOAD
    ])

    const result = await persistInstallFormWineVersion(
      wineDeps,
      persistedEngine
    )

    expect(result).toEqual({ status: 'done' })
    expect(mockedPersistBottleWineVersion).toHaveBeenCalledTimes(1)
  })

  it('A-15: fails CLOSED when the detector rejects — an unavailable detector cannot vouch for anything', async () => {
    mockGetAlternativeWine.mockRejectedValue(new Error('detector exploded'))

    const result = await persistInstallFormWineVersion(
      wineDeps,
      persistedEngine
    )

    expect(result).toEqual({ status: 'error', error: 'unknown-bin' })
    expect(mockedPersistBottleWineVersion).not.toHaveBeenCalled()
  })

  it('A-15: fails CLOSED when the detector returns an empty list', async () => {
    mockGetAlternativeWine.mockResolvedValue([])

    const result = await persistInstallFormWineVersion(
      wineDeps,
      persistedEngine
    )

    expect(result.status).toBe('error')
    expect(mockedPersistBottleWineVersion).not.toHaveBeenCalled()
  })

  it('A-15: the rejection never echoes the submitted bin path', async () => {
    mockGetAlternativeWine.mockResolvedValue([persistedEngine])
    logWarning.mockClear()

    await persistInstallFormWineVersion(wineDeps, ATTACKER_PAYLOAD)

    const logged = logWarning.mock.calls.flat().map(String).join(' ')
    expect(logged).toContain('provenance half')
    expect(logged).not.toContain(ATTACKER_PAYLOAD.bin)
    expect(logged).not.toContain('Downloads')
  })
})

describe('handleSetSteamBridgeUserRoute — D-51-10/11', () => {
  // Plan 13: the REAL (unmocked) bridge/bridgeVerdict.ts writers run
  // against this backing Map via the steamMetadataStore get/set mocks, so
  // readBridgeVerdict (also real/unmocked) proves the write actually
  // persisted -- matching this plan's own Behavior row wording exactly.
  let backingStore: Map<string, Record<string, unknown>>

  beforeEach(() => {
    backingStore = new Map()
    mockedMetadataGet.mockImplementation((appId: string) =>
      backingStore.get(appId)
    )
    steamMetadataStore.set.mockImplementation(
      (appId: string, value: Record<string, unknown>) => {
        backingStore.set(appId, value)
      }
    )
  })

  it("persists userRoute 'bottle' and readBridgeVerdict reflects it", async () => {
    const result = await handleSetSteamBridgeUserRoute(steamTestDeps, {
      appId: '63000',
      userRoute: 'bottle'
    })

    expect(result).toEqual({ ok: true })
    expect(readBridgeVerdict(steamTestDeps, '63000')?.userRoute).toBe('bottle')
  })

  it('userRoute null REMOVES a previously persisted override', async () => {
    await handleSetSteamBridgeUserRoute(steamTestDeps, {
      appId: '63000',
      userRoute: 'bottle'
    })
    expect(readBridgeVerdict(steamTestDeps, '63000')?.userRoute).toBe('bottle')

    const result = await handleSetSteamBridgeUserRoute(steamTestDeps, {
      appId: '63000',
      userRoute: null
    })

    expect(result).toEqual({ ok: true })
    expect(readBridgeVerdict(steamTestDeps, '63000')?.userRoute).toBeUndefined()
  })

  it("{ appId: '63000', userRoute: null, acknowledgeReason: 'known-bad' } records noticeAcknowledgedFor 'known-bad'", async () => {
    const result = await handleSetSteamBridgeUserRoute(steamTestDeps, {
      appId: '63000',
      userRoute: null,
      acknowledgeReason: 'known-bad'
    })

    expect(result).toEqual({ ok: true })
    expect(
      readBridgeVerdict(steamTestDeps, '63000')?.noticeAcknowledgedFor
    ).toBe('known-bad')
    expect(readBridgeVerdict(steamTestDeps, '63000')?.userRoute).toBeUndefined()
  })

  it.each([
    [{ appId: 123, userRoute: 'bottle' }, 'invalid-appId'],
    [{ appId: '../x', userRoute: 'bottle' }, 'invalid-appId'],
    [{ appId: '63000', userRoute: 'bridge2' }, 'invalid-userRoute'],
    [
      { appId: '63000', userRoute: null, acknowledgeReason: 'seed' },
      'invalid-acknowledgeReason'
    ],
    [null, 'invalid-payload'],
    ['63000', 'invalid-payload']
  ])(
    'T-51-30: an invalid payload %p is rejected with %p and writes NOTHING',
    async (payload, expectedError) => {
      const result = await handleSetSteamBridgeUserRoute(steamTestDeps, payload)

      expect(result).toEqual({ ok: false, error: expectedError })
      expect(steamMetadataStore.set).not.toHaveBeenCalled()
    }
  )

  // 90.2-22 (2026-12-05): getSteamBridgeRoute and isSteamBottleEligible are native invokes of the Rust
  // `steamlaunch` slice, so the sidecar keeps only the bridge write, setSteamBridgeUserRoute.
  it('the sidecar channel-list gate: steamAuthFlowRegistration.ts registers setSteamBridgeUserRoute and neither native verdict read', () => {
    const sidecarSource = readFileSync(
      join(__dirname, '../../../../sidecar/steamAuthFlowRegistration.ts'),
      'utf8'
    )
    const stripped = stripSourceComments(sidecarSource)

    expect(stripped).toMatch(/deps\.ipc\.handle\(\s*'setSteamBridgeUserRoute'/)
    expect(stripped).not.toMatch(/'getSteamBridgeRoute'/)
    expect(stripped).not.toMatch(/'isSteamBottleEligible'/)
  })
})

afterEach(() => {
  jest.restoreAllMocks()
})
