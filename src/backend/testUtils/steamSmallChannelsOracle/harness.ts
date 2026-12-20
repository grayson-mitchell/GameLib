/**
 * The recorder of the three small Steam bridge channels (98.3-03): `getSteamInstallSize`, `setSteamBridgeUserRoute` and
 * `steamRemoveAllCopies`.
 *
 * The test beside it drives the real TypeScript handlers and records what each did under
 * `src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/small_channels/<case>.json`; `src-tauri/src/steam_bridge_native.rs`
 * is held to those recordings. No golden is typed by hand: `GAMELIB_WRITE_SMALL_CHANNELS_GOLDEN=1` writes them from the
 * TypeScript, and every other run compares. Temporary: deleted with the TypeScript it records (the goldens stay).
 *
 * Two-profile rule: isolated only. Each case that touches a store runs on a fresh `createFakeHomeProfile()`, the platform
 * is macOS on every host, the Rust side is scripted per case and nothing is spawned. There is no real-profile arm: a
 * recording must not depend on what the operator has installed.
 */
import { join } from 'path'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import type { GoldenMode } from 'backend/testUtils/goldenIo'
import {
  createTestManagerDeps,
  createTestStores
} from 'backend/testUtils/testServices'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import * as lifecycle from 'backend/storeManagers/steam/bridgeBottleLifecycle'
import { handleSetSteamBridgeUserRoute } from 'backend/storeManagers/steam/bridge/bridgeInstallForm'
import { getSteamInstallSize } from 'backend/storeManagers/steam/gameRequirements'
import * as installRoot from 'backend/storeManagers/steam/library/installRoot'
import * as rustSteamPoll from 'backend/storeManagers/steam/pollRust/rustSteamPoll'
import type { SteamMetadataCacheEntry } from 'backend/storeManagers/steam/stores'
import { sweepSteamInstallCopies } from 'backend/storeManagers/steam/sweepInstallCopies'

export const FAMILY = 'small_channels'

/** The fixtures root of the crate that keeps the family; `goldenIo` adds `golden/<family>`. */
const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures'
)

/** The options every `goldenIo` call of this recorder takes. */
export function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_SMALL_CHANNELS_GOLDEN === '1'
        ? 'write'
        : 'compare'
  }
}

export interface RecordedCall {
  channel: string
  args: unknown[]
}

/** A scripted Rust answer: a reply, or a rejection with this message. */
export type Script = { reply: unknown } | { reject: string }

function scriptedRust(script: Script) {
  const calls: RecordedCall[] = []
  const requestRustInvoke = (channel: string, args: unknown[]) => {
    calls.push({
      channel,
      args: JSON.parse(JSON.stringify(args)) as unknown[]
    })
    return 'reject' in script
      ? Promise.reject(new Error(script.reject))
      : Promise.resolve(script.reply)
  }
  return { calls, requestRustInvoke }
}

/** Runs `fn` as on a Mac with the warnings silenced, and undoes both whatever it did. */
async function onAMac<T>(fn: () => Promise<T>): Promise<T> {
  const replaced = [
    jest.replaceProperty(environment, 'isMac', true),
    jest.replaceProperty(environment, 'isLinux', false),
    jest.replaceProperty(environment, 'isWindows', false)
  ]
  const spies = [
    jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined),
    jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  ]
  try {
    return await fn()
  } finally {
    for (const spy of spies) spy.mockRestore()
    for (const r of replaced) r.restore()
  }
}

export async function recordSize(input: unknown, script: Script) {
  return onAMac(async () => {
    const rust = scriptedRust(script)
    const result = await getSteamInstallSize(
      {
        requestRustInvoke: rust.requestRustInvoke
      } as unknown as Parameters<typeof getSteamInstallSize>[0],
      input
    )
    return { input, store: script, rust: rust.calls, result }
  })
}

export async function recordRoute(
  input: unknown,
  seed: SteamMetadataCacheEntry | null,
  appId: string
) {
  return onAMac(async () => {
    const profile = createFakeHomeProfile({
      prefix: 'gamelib-smallchannels-oracle-'
    })
    try {
      const stores = createTestStores(
        {},
        createTestStoreRoot(join(profile.root, 'userData'))
      )
      const store = stores.steam.steamMetadataStore
      if (seed) store.set(appId, seed)
      const writes = jest.spyOn(store, 'set')
      const result = await handleSetSteamBridgeUserRoute(
        createTestManagerDeps({ stores }),
        input
      )
      const after = store.get(appId) ?? null
      return {
        input,
        appId,
        seed,
        result,
        writes: writes.mock.calls.length,
        after
      }
    } finally {
      profile.dispose()
    }
  })
}

/** The facts the three readers answer in one remove-all case; a string makes that reader throw it. */
export interface SweepFacts {
  roots: Record<string, string | null> | string
  bridgeAuthoritative: boolean
  removal:
    | {
        knownInstalls: unknown[] | null
        selfKey: string
        protectedRoots: string[]
        protectedNames: string[]
      }
    | string
}

export async function recordSweep(
  input: unknown,
  facts: SweepFacts,
  script: Script
) {
  return onAMac(async () => {
    const rust = scriptedRust(script)
    const spies = [
      jest.spyOn(rustSteamPoll, 'pollRootsFor').mockImplementation(() => {
        if (typeof facts.roots === 'string') throw new Error(facts.roots)
        return facts.roots as unknown as ReturnType<
          typeof rustSteamPoll.pollRootsFor
        >
      }),
      jest
        .spyOn(installRoot, 'isBridgeAuthoritativeForInstallState')
        .mockReturnValue(facts.bridgeAuthoritative),
      jest.spyOn(lifecycle, 'bridgeRemovalFacts').mockImplementation(() => {
        if (typeof facts.removal === 'string') throw new Error(facts.removal)
        return facts.removal as ReturnType<typeof lifecycle.bridgeRemovalFacts>
      })
    ]
    try {
      const result = await sweepSteamInstallCopies(
        {
          requestRustInvoke: rust.requestRustInvoke
        } as unknown as Parameters<typeof sweepSteamInstallCopies>[0],
        input
      )
      return { input, facts, sweep: script, rust: rust.calls, result }
    } finally {
      for (const spy of spies) spy.mockRestore()
    }
  })
}
