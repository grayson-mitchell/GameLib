/**
 * The recorder for the Steam `credentialsMissing` flag goldens (98.3-14).
 *
 * The oracle test drives the REAL TypeScript listener (`registerSteamCredentialsMissingListener`) over the real Steam
 * config store in a fake profile, and records the seed file, the flag the frame carried and the file afterwards as a
 * golden under `src-tauri/crates/gamelib-signin/tests/fixtures/golden/steam_credentials_flag/`. The Rust flag store
 * (`signin_dispatch.rs`, `ShellFlagStore`) is held to those files. No expected value is typed by hand:
 * `GAMELIB_WRITE_STEAM_CREDENTIALS_FLAG_GOLDEN=1` writes the goldens from the TypeScript, and the default mode
 * compares against them.
 *
 * The listener is a scheduled shim, so the test file imports it and hands it in. Spawns nothing; the only store files
 * written are under the fake profile.
 */
import { mkdirSync, readFileSync } from 'fs'
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import { createFakeHomeProfile } from 'backend/testUtils/fakeHomeProfile'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { createTestStores } from 'backend/testUtils/testServices'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'steam_credentials_flag'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-signin',
  'tests',
  'fixtures'
)

function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_STEAM_CREDENTIALS_FLAG_GOLDEN === '1'
        ? 'write'
        : 'compare'
  }
}

export interface SteamCredentialsFlagCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  /** The keys the Steam config store holds before the frame. */
  seed: Record<string, unknown>
  /** What the frame carries. */
  credentialsMissing: boolean
}

type Listener = (event: unknown, ...args: unknown[]) => void

/** The TypeScript registration the test hands the recorder. */
export type RegisterFlagListener = (
  ipc: { on: (channel: string, listener: Listener) => void },
  deps: () => { stores: ReturnType<typeof createTestStores> }
) => void

/** Records one case: the Steam config file before and after the real listener took the frame. */
export function runSteamCredentialsFlagCase(
  register: RegisterFlagListener,
  testCase: SteamCredentialsFlagCase
): void {
  const fake = createFakeHomeProfile({ prefix: 'gamelib-steam-flag-oracle-' })
  try {
    const userData = join(fake.root, 'GameLib')
    mkdirSync(userData, { recursive: true })
    const stores = createTestStores({}, createTestStoreRoot(userData))
    const store = stores.steam.configStore as unknown as {
      set(key: string, value: unknown): void
    }
    for (const [key, value] of Object.entries(testCase.seed)) {
      store.set(key, value)
    }
    const readConfig = (): unknown =>
      JSON.parse(
        readFileSync(join(userData, 'steam_store', 'config.json'), 'utf8')
      )
    const seed = readConfig()

    const listeners: Listener[] = []
    register({ on: (_channel, listener) => listeners.push(listener) }, () => ({
      stores
    }))
    expect(listeners).toHaveLength(1)
    for (const listener of listeners) {
      listener({}, { credentialsMissing: testCase.credentialsMissing })
    }

    writeOrCompareGolden(
      FAMILY,
      testCase.id,
      {
        description: testCase.description,
        seed,
        credentialsMissing: testCase.credentialsMissing,
        config: readConfig()
      },
      goldenOptions()
    )
  } finally {
    fake.dispose()
  }
}

/** The MANIFEST is written (write mode) and checked against the case list and the floor. */
export function assertSteamCredentialsFlagManifest(
  caseIds: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, caseIds, floor, goldenOptions())
  assertManifest(FAMILY, caseIds, floor, goldenOptions())
}

export function expectEmptySteamCredentialsFlagCasesToFail(
  floor: number
): void {
  expectEmptyCasesToFail(FAMILY, floor, goldenOptions())
}
