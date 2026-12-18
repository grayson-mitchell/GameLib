/**
 * The recorder for the Steam bottle-title settings goldens (98.1-07).
 *
 * An oracle test drives the REAL TypeScript `getBottleGameSettings` over a scripted bottle settings object and a
 * scripted title document, and records both inputs and the reply as a golden under
 * `src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/bottle_game_settings/`, in the case shape every golden
 * family of that crate has (`tests/common/mod.rs`: one step, the settings as the seed's config). The Rust port
 * (`gamelib_steambridge::bottled::facts::bottle_game_settings`) is held to those replies by
 * `tests/golden_bottle_game_settings.rs`. No expected value is typed by hand:
 * `GAMELIB_WRITE_SETTINGS_GOLDEN=1` writes the goldens from the TypeScript, and the default mode compares against
 * them, so a hand edit of a golden fails the compare run.
 *
 * The function under record is a scheduled shim whose importers are a census, and a helper under `testUtils/` is not
 * one of them, so the test file imports it and hands it in.
 *
 * The title document is served through the store root's mirror, so nothing is read from or written to disk and a
 * key whose value is `undefined` can be scripted.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'bottle_game_settings'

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

/** A store root nothing exists under. */
const USER_DATA = '/test-gamelib/settings-oracle'

/** `GAMELIB_WRITE_SETTINGS_GOLDEN=1` writes the goldens, anything else compares. */
function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_SETTINGS_GOLDEN === '1' ? 'write' : 'compare'
  }
}

type Json = Record<string, unknown>

/** A case's golden file and `case` member: the family name, then the case's own. */
const goldenId = (id: string): string => `${FAMILY}--${id}`

export interface BottleGameSettingsCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  /** What `getSteamBottleSettings` answers. */
  base: Json
  /** The title's `GamesConfig/<appId>.json`; absent: no such document. */
  document?: Json
}

/** The TypeScript function the test hands the recorder: the real `getBottleGameSettings`. */
export type BottleGameSettingsRead = (request: {
  appId: string
  deps: never
}) => Promise<unknown>

/** Records one case: what the real TypeScript answered for it. */
export async function runBottleGameSettingsCase(
  read: BottleGameSettingsRead,
  appId: string,
  c: BottleGameSettingsCase
): Promise<void> {
  const reply = await read({
    appId,
    deps: {
      steamBottle: { getSteamBottleSettings: () => structuredClone(c.base) },
      paths: { gamesConfigPath: join(USER_DATA, 'GamesConfig') },
      storeRoot: {
        userData: USER_DATA,
        mirrors: {
          peek: () => (c.document ? { data: c.document } : undefined)
        }
      }
    } as never
  })
  writeOrCompareGolden(
    FAMILY,
    goldenId(c.id),
    {
      family: FAMILY,
      case: goldenId(c.id),
      tag: 'none',
      platform: 'darwin',
      seed: { config: c.base, library: null, stores: {}, files: {} },
      steps: [
        {
          op: 'read',
          input: {
            description: c.description,
            appId,
            titleEntry: c.document?.[appId] ?? null
          },
          result: reply,
          rust: [],
          emits: [],
          bus: [],
          opens: [],
          spawns: [],
          files: { created: [], removed: [] },
          atMs: 0
        }
      ]
    },
    goldenOptions()
  )
}

/** Write mode records the manifest; both modes then hold the case list at or above `minFloor`, one golden per case. */
export function assertBottleGameSettingsManifest(
  caseIds: readonly string[],
  minFloor: number
): void {
  const ids = caseIds.map(goldenId)
  syncManifest(FAMILY, ids, minFloor, goldenOptions())
  assertManifest(FAMILY, ids, minFloor, goldenOptions())
}

/** An empty case list must fail the floor guard. */
export function expectEmptyBottleGameSettingsCasesToFail(
  minFloor: number
): void {
  expectEmptyCasesToFail(FAMILY, minFloor, goldenOptions())
}
