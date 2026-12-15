/**
 * The install form's remaining bridge write, `handleSetSteamBridgeUserRoute` (D-51-10/11), moved unchanged with its cases
 * out of `installFormIpc.test.ts` when 90.2-25 deleted `installFormIpc.ts` (the verdict read,
 * `getSteamBottleEligibilityVerdict`, is Rust's since 90.2-22, and the engine write, `persistBottleWineVersion`, since
 * 96.3-09: its cases are the Rust tests of `steamlaunch_dispatch.rs`).
 *
 * The real (unmocked) `bridge/bridgeVerdict.ts` writers run against a backing Map, and the real `readBridgeVerdict`
 * proves the write persisted.
 */
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'

import * as logger from 'backend/logger'
import { readBridgeVerdict } from '../bridgeVerdict'
import { handleSetSteamBridgeUserRoute } from '../bridgeInstallForm'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const steamBottleConfigStore = {
  get: jest.fn(),
  get_nodefault: jest.fn(),
  set: jest.fn()
}
const steamMetadataStore = { get: jest.fn(), set: jest.fn() }

// 66.3-15: the bottle helpers are read through the deps slice, so they are plain mocks here.
const steamBottle = {
  getSteamBottleSettings: jest.fn()
} as never

const steamTestDeps = createTestManagerDeps({
  steamBottle,
  stores: createTestStores({
    steam: { steamBottleConfigStore, steamMetadataStore } as never
  })
})

const mockedMetadataGet = steamMetadataStore.get

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  mockedMetadataGet.mockReturnValue(undefined)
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

  // 96.3-09: the bottled setup's three renderer channels are native too, and the provisioned read is retired.
  it('the sidecar channel-list gate: steamAuthFlowRegistration.ts registers none of the bottled setup channels', () => {
    const sidecarSource = readFileSync(
      join(__dirname, '../../../../sidecar/steamAuthFlowRegistration.ts'),
      'utf8'
    )
    const stripped = stripSourceComments(sidecarSource)

    for (const channel of [
      'steamBottleProvision',
      'steamBottleStatus',
      'persistBottleWineVersion',
      'isSteamBottleProvisioned'
    ]) {
      expect(stripped).not.toContain(`'${channel}'`)
    }
  })
})

afterEach(() => {
  jest.restoreAllMocks()
})
