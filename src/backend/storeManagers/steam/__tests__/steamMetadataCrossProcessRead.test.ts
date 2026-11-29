/**
 * 89-20 (the A11 hazard 89-19 handed on): the Rust owner writes the Mac arch verdict and the known-fix seed into
 * `steam_metadata`, and `seedMacArchFromKnownFix` still reads that file in TS (`mac_arch_verified`, which the library
 * entry does not carry). The question is whether that read is fresh after a write the TS did not make.
 *
 * It is, and this suite proves it over the real path rather than a scripted write. `steamMetadataStore` is a window onto
 * a `MirrorCell`: reads come from the cell's memory, and the shell tells the cell about a write from another origin (the
 * owner is `Origin::Rust`) as a `storeMirrorEvent` with `op: 'changed'` (`store_dispatch.rs` `mirror_event_for`, over the
 * very key and value the owner's `set_subkey` and `write_entry_or_subkeys` write: `<appId>.<key>`, or the whole entry when
 * it was absent). Here the events go through the real `registerStoreWriteHandlers` listener into a real root's cell, the
 * payloads are checked against the channel's schema, and the read is the unmodified `seedMacArchFromKnownFix` over the
 * real store. Nothing in the read is mocked but the curated catalogue and the owner's reply.
 */
import { mkdtempSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { createSteamStores } from 'backend/storeManagers/steam/stores'
import { createStoreRegistry } from 'backend/stores/storeRegistry'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { registerStoreWriteHandlers } from 'backend/sidecar/storeWriteHandlers'
import { sidecarInternalSendArgs } from 'common/types/ipc/sidecarInternal'
import {
  RUST_STEAMLIB_MAC_ARCH,
  STORE_MIRROR_EVENT_CHANNEL
} from 'common/types/sidecarTransport'
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createTestSteamSession } from 'backend/testUtils/testSteamSession'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { readKnownFixes } from 'backend/launchrust/knownFixTwins'
import { logWarning } from 'backend/logger'
import type { KnownFixPathsDeps } from 'backend/launchrust/knownFixTwins'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamLibraryStateDeps } from 'backend/services/types'
import type { SteamStoresDeps } from '../library/installRoot'
import { seedMacArchFromKnownFix } from '../macArchKnownFix'

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam', Backend: 'Backend' }
}))

jest.mock('backend/launchrust/knownFixTwins', () => ({
  readKnownFixes: jest.fn()
}))

jest.mock('backend/constants/environment', () => ({
  isMac: true,
  isAppleSiliconMac: true
}))

const STORE = 'store_cache/steam_metadata'
const APP = '63000'
const readFixes = readKnownFixes as jest.Mock

type Listener = (event: unknown, ...args: unknown[]) => void

const userDataDirs: string[] = []

/** A booted-sidecar stand-in: a real root and real stores, the real mirror-event listener, and a scripted owner. */
function boot() {
  // A fresh user-data directory per boot: a store file one case wrote is not the next case's starting point.
  const userData = mkdtempSync(join(tmpdir(), 'gamelib-steam-meta-'))
  userDataDirs.push(userData)
  const root = createTestStoreRoot(userData)
  const stores = createSteamStores({ registry: createStoreRegistry(), root })
  const listeners = new Map<string, Listener>()
  registerStoreWriteHandlers({
    ipc: {
      on: (channel: string, listener: Listener) => {
        listeners.set(channel, listener)
      }
    },
    root,
    pushFrontendMessage: jest.fn()
  })
  const listener = listeners.get(STORE_MIRROR_EVENT_CHANNEL)
  if (!listener) throw new Error('the mirror-event listener was not registered')

  const owner = createSteamLibShimFake()
  const deps = {
    requestRustInvoke: owner.requestRustInvoke,
    steamSession: createTestSteamSession(),
    paths: createTestAppPaths('/test-gamelib'),
    stores: { steam: stores }
  } as unknown as SteamStoresDeps &
    SteamLibraryStateDeps &
    RustInvokeDeps &
    KnownFixPathsDeps

  /** What the shell sends when the owner writes: one `changed` event, validated by the channel's schema first. */
  let rev = 1000
  const ownerWrites = (key: string, value?: unknown, at?: number): void => {
    const event: Record<string, unknown> = {
      store: STORE,
      rev: at ?? ++rev,
      op: 'changed',
      key
    }
    if (value !== undefined) event.valueJson = JSON.stringify(value)
    const parsed = sidecarInternalSendArgs.storeMirrorEvent.safeParse([event])
    expect(parsed.success).toBe(true)
    listener({}, event)
  }
  return { stores, deps, owner, ownerWrites }
}

afterEach(() => {
  for (const dir of userDataDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

beforeEach(() => {
  readFixes.mockReset()
  readFixes.mockReturnValue({ title: 'H', macArch: '32' })
  ;(logWarning as jest.Mock).mockClear()
})

describe('steam_metadata: a write the owner makes is what the TS read sees (A11, 89-19 hazard)', () => {
  test('the owner writes the verdict sub-keys of an existing entry: the next read is verified, with no re-read of the file', async () => {
    const { stores, deps, owner, ownerWrites } = boot()
    // An entry the TS wrote earlier (the metadata fetch still writes in TS until Phase 97).
    stores.steamMetadataStore.set(APP, {
      art_cover: 'x',
      art_square: 'y',
      platformsCaptured: true,
      is_mac_native: true,
      mac_arch: 'unknown',
      mac_arch_source: 'minos'
    } as never)
    expect(
      stores.steamMetadataStore.get(APP)?.mac_arch_verified
    ).toBeUndefined()

    // Before the owner writes: not verified, a curated 32 says 32, so the seed asks the owner to seed it.
    await seedMacArchFromKnownFix(deps, APP)
    expect(owner.callsOn(RUST_STEAMLIB_MAC_ARCH).map((c) => c.args)).toEqual([
      [{ appId: APP, op: 'seedKnownFix', saysMac32: true }]
    ])

    // The owner's verdict, in the order `apply_mac_arch_verdict` writes it, then the entry's timestamp.
    ownerWrites(`${APP}.mac_arch`, '64')
    ownerWrites(`${APP}.mac_arch_source`, 'macho')
    ownerWrites(`${APP}.mac_arch_verified`, true)
    ownerWrites(`__timestamp.${APP}`, 'Sun Nov 29 2026 10:00:00 GMT+0000')

    // The cell holds what the owner wrote, so the very next read sees it.
    expect(stores.steamMetadataStore.get(APP)).toMatchObject({
      mac_arch: '64',
      mac_arch_source: 'macho',
      mac_arch_verified: true,
      // The TS fields the owner did not touch are still there.
      art_cover: 'x',
      is_mac_native: true
    })

    // The read the seed makes: a verified verdict that disagrees with the curated 32 is the one branch that stays TS. It
    // warns and sends nothing, which it could only do having seen the owner's write.
    owner.calls.length = 0
    await seedMacArchFromKnownFix(deps, APP)
    expect(owner.callsOn(RUST_STEAMLIB_MAC_ARCH)).toEqual([])
    expect(logWarning).toHaveBeenCalledWith(
      expect.stringContaining(`curated known fix for appId ${APP}`),
      'Steam'
    )
  })

  test('the owner writes a whole entry that was absent (the fabricated base): the read sees it', async () => {
    const { stores, deps, owner, ownerWrites } = boot()
    expect(stores.steamMetadataStore.get(APP)).toBeUndefined()

    ownerWrites(APP, {
      art_cover: '',
      art_square: '',
      extra: { reqs: [] },
      mac_arch: '64',
      mac_arch_source: 'macho',
      mac_arch_verified: true
    })

    expect(stores.steamMetadataStore.get(APP)?.mac_arch_verified).toBe(true)
    await seedMacArchFromKnownFix(deps, APP)
    expect(owner.callsOn(RUST_STEAMLIB_MAC_ARCH)).toEqual([])
  })

  test('a stale event does not undo an owner write, and a later write that clears the verified mark is seen too', async () => {
    const { stores, deps, owner, ownerWrites } = boot()
    ownerWrites(APP, { mac_arch: '64', mac_arch_verified: true })
    expect(stores.steamMetadataStore.get(APP)?.mac_arch_verified).toBe(true)

    // The shell sends events in rev order; one at or below the cell's rev is already reflected and is dropped (S1 rule 8).
    ownerWrites(`${APP}.mac_arch_verified`, false, 3)
    expect(stores.steamMetadataStore.get(APP)?.mac_arch_verified).toBe(true)

    // A later write clears the mark: the next read is unverified again, so the seed asks the owner again.
    ownerWrites(`${APP}.mac_arch_verified`, false)
    expect(stores.steamMetadataStore.get(APP)?.mac_arch_verified).toBe(false)
    await seedMacArchFromKnownFix(deps, APP)
    expect(owner.callsOn(RUST_STEAMLIB_MAC_ARCH).map((c) => c.args)).toEqual([
      [{ appId: APP, op: 'seedKnownFix', saysMac32: true }]
    ])
  })
})
