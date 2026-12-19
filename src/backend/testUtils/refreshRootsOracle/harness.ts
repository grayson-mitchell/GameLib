/**
 * The recorder for the Phase 98.2 refresh-roots goldens (98.2-14). It goes with `buildRefreshRoots`; the goldens stay.
 *
 * The oracle test drives the REAL TypeScript builder (through `refreshThroughRust`, reading the one `steamsvc_refresh`
 * argument) over a fake home built under a temp directory per case, and records `{ tree, platform, library ids, roots }` per
 * case under `src-tauri/crates/gamelib-app/tests/fixtures/golden/refresh_roots/<case>.json`, the temp home written as
 * `<HOME>`. The Rust port (`steam_refresh_facts`) rebuilds each tree and is held to those roots. No expected value is typed
 * by hand: `GAMELIB_WRITE_REFRESH_ROOTS_GOLDEN=1` writes the goldens, the default mode compares.
 *
 * The goldens hold `/`-separated paths; on a Windows host the recorded separators are rewritten to `/`.
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { dirname, join, sep } from 'path'
import { RUST_STEAMSVC_REFRESH } from 'common/types/sidecarTransport'
import type { AppPaths } from 'backend/process/context'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { steamGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { nextSteamLibraryTestRev } from 'backend/testUtils/steamLibrarySeed'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import * as installRoot from 'backend/storeManagers/steam/library/installRoot'
import { refreshThroughRust } from 'backend/storeManagers/steam/session/refreshShim'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'refresh_roots'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

const HOME_TOKEN = '<HOME>'

/** `GAMELIB_WRITE_REFRESH_ROOTS_GOLDEN=1` writes the goldens, anything else compares. */
function refreshRootsGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_REFRESH_ROOTS_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

export interface RefreshRootsCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  platform: 'darwin' | 'linux'
  /** Built under the case's home: `/`-separated relative paths. */
  tree: { dirs: string[]; files: string[] }
  /** `defaultSteamPath`, with `<HOME>` standing for the case's home. */
  defaultSteamPath: string
  /** The `steam_store/config` members the roots read. */
  bottleConfig: { bottleName?: string; wineCrossoverBottle?: string }
  libraryIds: string[]
  /** The app ids whose bridge root the resolver is made to fail for. */
  unresolvable: string[]
}

export type RefreshRootsGolden = Omit<RefreshRootsCase, 'id'> & {
  roots: unknown
}

/** `value` with every string under it rewritten by `rewrite`. */
function mapStrings(value: unknown, rewrite: (s: string) => string): unknown {
  if (typeof value === 'string') return rewrite(value)
  if (Array.isArray(value)) return value.map((v) => mapStrings(v, rewrite))
  if (typeof value !== 'object' || value === null) return value
  return Object.fromEntries(
    Object.entries(value).map(([k, v]) => [k, mapStrings(v, rewrite)])
  )
}

/** Runs one case through the TypeScript builder over its own temp home, which is removed afterwards. */
export async function runRefreshRootsCase(
  testCase: RefreshRootsCase
): Promise<RefreshRootsGolden> {
  const { id, ...recorded } = testCase
  const home = mkdtempSync(join(tmpdir(), `refresh-roots-${id}-`))
  try {
    for (const dir of testCase.tree.dirs) {
      mkdirSync(join(home, dir), { recursive: true })
    }
    for (const file of testCase.tree.files) {
      mkdirSync(dirname(join(home, file)), { recursive: true })
      writeFileSync(join(home, file), '')
    }

    const paths = { userHome: home } as AppPaths
    const config = createTestGlobalConfig({
      defaultSteamPath: testCase.defaultSteamPath.replaceAll(HOME_TOKEN, home)
    })
    const bottleRow: Record<string, unknown> = testCase.bottleConfig
    const steamBottle = createTestSteamBottle({
      stores: {
        steam: {
          steamBottleConfigStore: {
            get_nodefault: (key: string) => bottleRow[key]
          }
        }
      } as never,
      config,
      paths
    })

    let sent: unknown
    const deps = createTestManagerDeps({
      paths,
      config,
      steamBottle,
      requestRustInvoke: ((channel: string, args: unknown[]) => {
        if (channel === RUST_STEAMSVC_REFRESH) {
          sent = (args[0] as { roots: unknown }).roots
        }
        return Promise.resolve({ exec: { stdout: '', stderr: 'deferred' } })
      }) as never
    })
    for (const appId of testCase.libraryIds) {
      deps.steamSession.libraryState.library.applyReply(
        nextSteamLibraryTestRev(),
        appId,
        steamGameInfoFixture({ app_name: appId, title: `Game ${appId}` })
      )
    }

    const resolve = installRoot.getBridgeBottleSteamappsRoot
    const spy = jest
      .spyOn(installRoot, 'getBridgeBottleSteamappsRoot')
      .mockImplementation((bridgeDeps, appId) => {
        if (testCase.unresolvable.includes(appId)) {
          throw new Error('unresolvable')
        }
        return resolve(bridgeDeps, appId)
      })
    try {
      await refreshThroughRust(deps)
    } finally {
      spy.mockRestore()
    }

    return {
      ...recorded,
      roots: mapStrings(sent, (s) =>
        s.replaceAll(home, HOME_TOKEN).split(sep).join('/')
      )
    }
  } finally {
    rmSync(home, { recursive: true, force: true })
  }
}

const options = () => ({
  root: FIXTURES_ROOT,
  mode: refreshRootsGoldenMode()
})

export function writeOrCompareRefreshRootsGolden(
  caseId: string,
  golden: RefreshRootsGolden
): void {
  writeOrCompareGolden(FAMILY, caseId, golden, options())
}

export function syncRefreshRootsManifest(
  caseIds: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, caseIds, floor, options())
}

export function assertRefreshRootsManifest(
  caseIds: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, caseIds, floor, options())
}
