/**
 * quick 261027-bqe: knownFixSaysMac32 / seedMacArchFromKnownFix /
 * formatMacArch32KnownFixEntry.
 *
 * 89-19 (D-04, D-28): the seed and its retraction are the owner's (`golden/mac_arch` pins what it writes), so
 * `seedMacArchFromKnownFix` is tested as what it still is: the TS reads the curated catalogue, sends
 * `steamlib_mac_arch { op: 'seedKnownFix', saysMac32 }` and awaits the reply into the mirror. The one branch that stays TS
 * (a verified verdict that disagrees with the catalogue) only logs and sends nothing.
 */

import {
  nextSteamLibraryTestRev,
  steamLibraryTestHandle
} from 'backend/testUtils/steamLibrarySeed'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { RUST_STEAMLIB_MAC_ARCH } from 'common/types/sidecarTransport'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import type { KnownFixPathsDeps } from 'backend/launchrust/knownFixTwins'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))

jest.mock('backend/launchrust/knownFixTwins', () => ({
  readKnownFixes: jest.fn()
}))

const env = { isMac: true, isAppleSiliconMac: true }
jest.mock('backend/constants/environment', () => ({
  get isMac() {
    return env.isMac
  },
  get isAppleSiliconMac() {
    return env.isAppleSiliconMac
  }
}))

const metaStore = new Map<string, Record<string, unknown>>()
const steamMetadataStore = { get: jest.fn(), set: jest.fn() }
// The boot-owned Steam library state the seed propagates into (D-66.3-13): one instance for this file.
const steamSession = createTestSteamSession()
const library = steamLibraryTestHandle(steamSession.libraryState)
const owner = createSteamLibShimFake()
const deps = {
  requestRustInvoke: owner.requestRustInvoke,
  steamSession,
  // The reader is mocked, so the layer directories only have to satisfy the type.
  paths: createTestAppPaths('/test-gamelib'),
  stores: {
    steam: {
      steamMetadataStore,
      steamLibraryStore: { get: jest.fn(), set: jest.fn() }
    }
  }
} as unknown as SteamStoresDeps &
  SteamLibraryStateDeps &
  RustInvokeDeps &
  KnownFixPathsDeps

import { readKnownFixes } from 'backend/launchrust/knownFixTwins'
import { logWarning, logInfo } from 'backend/logger'
import type { SteamStoresDeps } from '../library/installRoot'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import {
  formatMacArch32KnownFixEntry,
  knownFixSaysMac32,
  seedMacArchFromKnownFix
} from '../macArchKnownFix'

const readFixes = readKnownFixes as jest.Mock

const setMock = steamMetadataStore.set

const baseEntry = () => ({
  platformsCaptured: true,
  is_mac_native: true,
  mac_arch: 'unknown',
  mac_arch_source: 'minos',
  art_cover: 'x',
  bridge: { userRoute: 'bottle' }
})

beforeEach(() => {
  metaStore.clear()
  library.clear()
  env.isMac = true
  env.isAppleSiliconMac = true
  readFixes.mockReset()
  setMock.mockReset()
  steamMetadataStore.get.mockImplementation((id: string) => metaStore.get(id))
  setMock.mockImplementation((id: string, v: Record<string, unknown>) => {
    metaStore.set(id, v)
  })
  owner.calls.length = 0
  owner.reply(RUST_STEAMLIB_MAC_ARCH, () => ({
    rev: nextSteamLibraryTestRev(),
    entry: null
  }))
  ;(logWarning as jest.Mock).mockClear()
  ;(logInfo as jest.Mock).mockClear()
})

describe('knownFixSaysMac32', () => {
  test('true on Apple silicon with the hint', () => {
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    expect(knownFixSaysMac32(deps, '63000', undefined)).toBe(true)
  })

  test('false on Intel and never reads the file', () => {
    env.isAppleSiliconMac = false
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    expect(knownFixSaysMac32(deps, '63000', undefined)).toBe(false)
    expect(readFixes).not.toHaveBeenCalled()
  })

  test('false when Mach-O verified', () => {
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    expect(
      knownFixSaysMac32(deps, '63000', { mac_arch_verified: true } as never)
    ).toBe(false)
  })

  test('throwing reader yields false', () => {
    readFixes.mockImplementation(() => {
      throw new Error('boom')
    })
    expect(knownFixSaysMac32(deps, '63000', undefined)).toBe(false)
  })
})

describe('seedMacArchFromKnownFix', () => {
  const seedCalls = () => owner.callsOn(RUST_STEAMLIB_MAC_ARCH)

  test('a curated hint sends saysMac32 true and the mirror holds the entry the owner answers', async () => {
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    metaStore.set('63000', baseEntry())
    library.set('63000', { app_name: '63000', title: 'H' } as never)
    owner.reply(RUST_STEAMLIB_MAC_ARCH, () => ({
      rev: nextSteamLibraryTestRev(),
      entry: steamGameInfoFixture({
        app_name: '63000',
        title: 'H',
        mac_arch: '32'
      })
    }))

    await seedMacArchFromKnownFix(deps, '63000')

    expect(seedCalls()).toEqual([
      {
        channel: RUST_STEAMLIB_MAC_ARCH,
        args: [{ appId: '63000', op: 'seedKnownFix', saysMac32: true }]
      }
    ])
    expect(library.get('63000')?.mac_arch).toBe('32')
    // The TS writes neither the metadata entry nor the library store any more.
    expect(setMock).not.toHaveBeenCalled()
    expect(deps.stores.steam.steamLibraryStore.set).not.toHaveBeenCalled()
  })

  test('Intel host: the hint is false, so the owner is told there is none', async () => {
    env.isAppleSiliconMac = false
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    metaStore.set('63000', baseEntry())
    await seedMacArchFromKnownFix(deps, '63000')
    expect(seedCalls()[0]?.args).toEqual([
      { appId: '63000', op: 'seedKnownFix', saysMac32: false }
    ])
    expect(readFixes).not.toHaveBeenCalled()
  })

  test('no hint in the catalogue sends saysMac32 false (the owner retracts a stale seed)', async () => {
    readFixes.mockReturnValue({ title: 'H' })
    metaStore.set('63000', {
      ...baseEntry(),
      mac_arch: '32',
      mac_arch_source: 'known-fix'
    })
    await seedMacArchFromKnownFix(deps, '63000')
    expect(seedCalls()[0]?.args).toEqual([
      { appId: '63000', op: 'seedKnownFix', saysMac32: false }
    ])
  })

  test('a verified Mach-O verdict wins: a warning is logged and nothing is sent', async () => {
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    metaStore.set('63000', {
      ...baseEntry(),
      mac_arch: '64',
      mac_arch_source: 'macho',
      mac_arch_verified: true
    })
    await seedMacArchFromKnownFix(deps, '63000')
    expect(seedCalls()).toEqual([])
    expect(String((logWarning as jest.Mock).mock.calls[0][0])).toContain(
      'Mach-O'
    )
  })

  test('a verified macho 32 with no hint sends no warning (the catalogue agrees there is none)', async () => {
    readFixes.mockReturnValue({ title: 'H' })
    metaStore.set('63000', {
      ...baseEntry(),
      mac_arch: '32',
      mac_arch_source: 'macho',
      mac_arch_verified: true
    })
    await seedMacArchFromKnownFix(deps, '63000')
    expect(logWarning).not.toHaveBeenCalled()
  })

  test('a rejection from the owner is logged and never thrown', async () => {
    readFixes.mockReturnValue({ title: 'H', macArch: '32' })
    owner.reply(RUST_STEAMLIB_MAC_ARCH, () => Promise.reject(new Error('down')))
    await expect(
      seedMacArchFromKnownFix(deps, '63000')
    ).resolves.toBeUndefined()
    expect(String((logWarning as jest.Mock).mock.calls[0][0])).toContain(
      'seedMacArchFromKnownFix failed'
    )
  })
})

describe('formatMacArch32KnownFixEntry', () => {
  test('names the file and carries the JSON', () => {
    const s = formatMacArch32KnownFixEntry('63000', 'HOARD')
    expect(s).toContain('63000-steam.json')
    expect(s).toContain(JSON.stringify({ title: 'HOARD', macArch: '32' }))
  })
  test('falls back to appId', () => {
    expect(formatMacArch32KnownFixEntry('63000', undefined)).toContain(
      JSON.stringify({ title: '63000', macArch: '32' })
    )
  })
})
