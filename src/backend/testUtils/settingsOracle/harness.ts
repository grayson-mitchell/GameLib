/**
 * The recorder for the Phase 98.1 settings write goldens (98.1-01).
 *
 * An oracle test drives the REAL TypeScript settings writers over a fake-HOME profile and records what
 * the documents held before the call, the call itself, what they held after and what was reported, as a
 * golden under `src-tauri/crates/gamelib-engine/tests/fixtures/golden/settings_write/<case>.json`. The
 * Rust writer (`gamelib_engine::settings_write`) is held to those values by
 * `tests/golden_settings_write.rs`. No expected value is typed by hand:
 * `GAMELIB_WRITE_SETTINGS_GOLDEN=1` writes the goldens from the TypeScript, and the default mode compares
 * against them, so a hand edit of a golden fails the compare run. `deltas.json` is written by a person:
 * it names a deliberate Rust difference with its reason.
 *
 * Each case runs on a fresh `withLegendaryOracleProfile` (two-profile rule, the isolated arm:
 * `createFakeHomeProfile()` underneath), on an injected platform, with the default Wine installation
 * injected by the test (`RecorderSeams`). Documents are seeded through a store root the TypeScript
 * itself uses, never with a `writeFileSync` behind the store's back. Paths are recorded under the
 * profile's fixed root tokens.
 *
 * The writers these goldens record are deleted by 98.1-04 to 98.1-06, which remove the recorder cases
 * that drove them. The goldens stay.
 */
import { existsSync, readdirSync, readFileSync, rmSync } from 'fs'
import { join, relative, sep } from 'path'
import { createGlobalConfig } from 'backend/config'
import {
  currentGameConfigVersion,
  currentGlobalConfigVersion
} from 'backend/constants/others'
import * as environment from 'backend/constants/environment'
import { createGameConfigs } from 'backend/game_config'
import { resyncSettingsMirror } from 'backend/settingsMirrorResync'
import { registerSettingsFlows } from 'backend/sidecar/settingsFlowRegistration'
import { dropSettingsDoc, writeSettingsDoc } from 'backend/stores/settingsDocs'
import type { StoreFrame } from 'backend/stores/storeFrames'
import { createStores } from 'backend/stores/createStores'
import { createStoreRegistry } from 'backend/stores/storeRegistry'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import {
  withLegendaryOracleProfile,
  type LegendaryOracleProfile
} from 'backend/testUtils/legendaryOracle/harness'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { writeConfig } from 'backend/utils'
import type { WineInstallation } from 'common/types'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'settings_write'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-engine',
  'tests',
  'fixtures'
)

/** `GAMELIB_WRITE_SETTINGS_GOLDEN=1` writes the goldens, anything else compares. */
function goldenOptions(): { root: string; mode: GoldenMode } {
  return {
    root: FIXTURES_ROOT,
    mode:
      process.env.GAMELIB_WRITE_SETTINGS_GOLDEN === '1' ? 'write' : 'compare'
  }
}

export function writeOrCompareSettingsGolden(
  id: string,
  golden: unknown
): void {
  writeOrCompareGolden(FAMILY, id, golden, goldenOptions())
}

/** Write mode: records `{ count, floor }` and drops goldens no case produces. Compare mode does nothing. */
export function syncSettingsManifest(
  caseIds: readonly string[],
  defaultFloor: number
): void {
  syncManifest(FAMILY, caseIds, defaultFloor, goldenOptions())
}

/** The vacuous-pass guard: the case list is at or above `minFloor` and the folder holds one golden per case. */
export function assertSettingsManifest(
  caseIds: readonly string[],
  minFloor: number
): void {
  assertManifest(FAMILY, caseIds, minFloor, goldenOptions())
}

/** An empty case list must fail the floor guard. */
export function expectEmptySettingsCasesToFail(minFloor: number): void {
  expectEmptyCasesToFail(FAMILY, minFloor, goldenOptions())
}

type Json = Record<string, unknown>

/** One call a case makes on the TypeScript writers. */
type SettingsCall =
  /** `GlobalConfig.setSetting` (app `default`) or a game's `setSetting`. */
  | { op: 'setSetting'; appName: string; key: string; value?: unknown }
  /** `utils.ts` `writeConfig`, the install dialogs' write. */
  | { op: 'writeConfig'; appName: string; config: Record<string, unknown> }
  /** Building the global config over a profile with no `config.json`. */
  | { op: 'freshProfile' }
  /** A game's first load while there is no `config.json`. */
  | { op: 'firstGameLoad'; appName: string }
  /** The boot's `store/config.json` settings mirror resync. */
  | { op: 'resyncMirror' }
  /** The launch funnel's `wine_settings_write` hook. */
  | {
      op: 'wineSettingsWrite'
      appName: string
      global?: unknown
      game?: unknown
    }

export interface SettingsWriteCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  platform: OraclePlatform
  /** The `defaultSettings` of the stored `config.json`; absent: no global document. */
  globalDoc?: Json
  /** The `settings` member of `store/config.json`; absent: no mirror. */
  mirror?: Json
  /** The game's own entry under `<app>` in `GamesConfig/<app>.json`, by app name. */
  gameDocs?: Record<string, Json>
  /** The mirror was resynced once already before the recorded calls. */
  presynced?: boolean
  /** `setSetting` and `writeConfig` go through the renderer's channel handlers, guards included. */
  guarded?: boolean
  calls: SettingsCall[]
}

/** The settings documents of a profile, as they are on disk; `null`: no such file. */
interface SettingsDocuments {
  /** `<appFolder>/config.json`. */
  config: unknown
  /** The whole of `store/config.json`; its `settings` member is the renderer's mirror. */
  storeConfig: unknown
  /** `<appFolder>/GamesConfig/**.json`, by the path under that folder without `.json`. */
  games: Record<string, unknown>
}

export interface SettingsWriteGolden {
  case: string
  description: string
  platform: OraclePlatform
  /** The installation `getDefaultWineBinary` answers; windows never asks, so it is `null` there. */
  defaultWine: WineInstallation | null
  before: SettingsDocuments
  calls: SettingsCall[]
  after: SettingsDocuments
  /** The `settingChanged` reports the calls made. */
  events: unknown[]
  /** The store of every write frame the calls sent, in order. */
  writes: string[]
  /** The messages of the calls that threw; absent: none did. */
  thrown?: string[]
}

/** A fixed Wine installation for the factory default; no host path, so no placeholder is needed. */
const WINE: WineInstallation = {
  bin: '/opt/oracle/wine/bin/wine',
  name: 'wine',
  type: 'wine',
  wineserver: '/opt/oracle/wine/bin/wineserver'
}

/** Both env keys the default Steam root reads are cleared, so a host value cannot reach a golden. */
const ENV_KEYS = ['GAMELIB_STEAM_ROOT_DEFAULT', 'PROGRAMFILES(X86)'] as const

function clearHostEnv(): () => void {
  const saved = ENV_KEYS.map((key) => [key, process.env[key]] as const)
  for (const key of ENV_KEYS) delete process.env[key]
  return () => {
    for (const [key, value] of saved) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  }
}

/**
 * The two TypeScript functions the test hands the recorder. Both are scheduled shims whose importers
 * are a census, and a helper under `testUtils/` is not one of them, so the test file imports them.
 */
export interface RecorderSeams {
  /**
   * Replaces what `getDefaultWineBinary` answers (the real one probes the host `PATH`) and returns the
   * restore.
   */
  injectDefaultWine(answer: () => WineInstallation): () => void
  /** The launch funnel's `wine_settings_write` arm, over the writers of this boot. */
  wineSettingsWrite(
    writers: {
      config: ReturnType<typeof createGlobalConfig>
      gameConfigs: ReturnType<typeof createGameConfigs>
      stores: Pick<ReturnType<typeof openStores>, 'kvs'>
    },
    wines: { appName: string; global?: unknown; game?: unknown }
  ): Promise<unknown>
}

/** A host that runs under Flatpak must not change a golden. */
function injectNotFlatpak(): () => void {
  const replaced = jest.replaceProperty(environment, 'isFlatpak', false)
  return () => replaced.restore()
}

function readJson(path: string): unknown {
  return existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : null
}

function gameDocuments(folder: string): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  const walk = (dir: string) => {
    if (!existsSync(dir)) return
    const entries = readdirSync(dir, { withFileTypes: true })
    for (const entry of entries.sort((a, b) => a.name.localeCompare(b.name))) {
      const at = join(dir, entry.name)
      if (entry.isDirectory()) walk(at)
      else if (entry.name.endsWith('.json')) {
        const name = relative(folder, at).split(sep).join('/')
        out[name.slice(0, -'.json'.length)] = readJson(at)
      }
    }
  }
  walk(folder)
  return out
}

function readDocuments(profile: LegendaryOracleProfile): SettingsDocuments {
  const { paths } = profile
  return {
    config: readJson(paths.configPath),
    storeConfig: readJson(join(paths.appFolder, 'store', 'config.json')),
    games: gameDocuments(paths.gamesConfigPath)
  }
}

/** A store root over the profile, with the kvs stores the writers take. */
function openStores(appFolder: string, recordFrames?: StoreFrame[]) {
  const root = createTestStoreRoot(appFolder, { recordFrames })
  const { kvs } = createStores({ registry: createStoreRegistry(), root })
  return { root, kvs }
}

function seed(c: SettingsWriteCase, profile: LegendaryOracleProfile): void {
  const { paths } = profile
  const { root, kvs } = openStores(paths.appFolder)
  if (c.globalDoc !== undefined) {
    writeSettingsDoc(root, paths.configPath, {
      defaultSettings: structuredClone(c.globalDoc),
      version: currentGlobalConfigVersion
    })
  }
  if (c.mirror !== undefined) {
    kvs.configStore.set('settings', structuredClone(c.mirror) as never)
  }
  for (const [app, entry] of Object.entries(c.gameDocs ?? {})) {
    writeSettingsDoc(root, join(paths.gamesConfigPath, `${app}.json`), {
      [app]: structuredClone(entry),
      version: currentGameConfigVersion,
      explicit: true
    })
  }
}

/** What the TypeScript writers of one boot are built from. */
interface Writers {
  profile: LegendaryOracleProfile
  root: ReturnType<typeof openStores>['root']
  kvs: ReturnType<typeof openStores>['kvs']
  globalConfig: ReturnType<typeof createGlobalConfig>
  gameConfigs: ReturnType<typeof createGameConfigs>
  seams: RecorderSeams
}

function resync({ globalConfig, kvs }: Writers): void {
  resyncSettingsMirror({
    config: globalConfig,
    configStore: kvs.configStore,
    logError: (_message, error) => {
      throw error
    }
  })
}

type Channel = (event: unknown, payload: unknown) => unknown

/**
 * One `setSetting` or `writeConfig` through the channel `registerSettingsFlows` registers for it, so the
 * app name and engine id guards in front of the writers run too.
 */
async function runGuardedCall(
  writers: Writers,
  call: SettingsCall
): Promise<void> {
  const { profile, kvs, globalConfig, gameConfigs } = writers
  const channels = new Map<string, Channel>()
  const register = (name: string, listener: Channel) => {
    channels.set(name, listener)
  }
  registerSettingsFlows({
    ipc: { handle: register, on: register },
    stores: { kvs },
    config: globalConfig,
    gameConfigs,
    paths: profile.paths,
    sendFrontendMessage: jest.fn()
  } as unknown as Parameters<typeof registerSettingsFlows>[0])
  if (call.op !== 'setSetting' && call.op !== 'writeConfig') {
    throw new Error(`${call.op} has no renderer channel`)
  }
  const { op, ...payload } = structuredClone(call)
  await channels.get(op)?.({}, payload)
}

async function runCall(writers: Writers, call: SettingsCall): Promise<void> {
  const { kvs, globalConfig, gameConfigs } = writers
  switch (call.op) {
    case 'setSetting':
      if (call.appName === 'default') {
        globalConfig.setSetting(
          call.key as never,
          structuredClone(call.value),
          kvs
        )
      } else {
        gameConfigs
          .get(call.appName)
          .setSetting(call.key as never, structuredClone(call.value))
      }
      return
    case 'writeConfig':
      writeConfig(
        { stores: { kvs }, config: globalConfig, gameConfigs },
        call.appName,
        structuredClone(call.config)
      )
      return
    case 'freshProfile':
      // Building the global config, which the runner has done, is the write.
      return
    case 'firstGameLoad':
      gameConfigs.get(call.appName)
      return
    case 'resyncMirror':
      resync(writers)
      return
    case 'wineSettingsWrite': {
      const { appName, global, game } = call
      await writers.seams.wineSettingsWrite(
        { config: globalConfig, gameConfigs, stores: { kvs } },
        structuredClone({ appName, global, game })
      )
      return
    }
  }
}

/** Runs one case through the real TypeScript writers and records what they did. */
export async function runSettingsWriteCase(
  c: SettingsWriteCase,
  seams: RecorderSeams
): Promise<SettingsWriteGolden> {
  return withLegendaryOracleProfile(async (profile) => {
    const { paths } = profile
    const restores = [
      injectPlatform(c.platform),
      clearHostEnv(),
      seams.injectDefaultWine(() => {
        if (c.platform === 'windows') {
          throw new Error(`${c.id}: the default wine was asked for`)
        }
        return WINE
      }),
      injectNotFlatpak()
    ]
    return withInjected(restores, async () => {
      seed(c, profile)

      // The case runs over a new root: nothing the seeding cached is served to it.
      const frames: StoreFrame[] = []
      const events: unknown[] = []
      const thrown: string[] = []
      const { root, kvs } = openStores(paths.appFolder, frames)
      // A fresh profile's write happens while the global config is built.
      const fresh = c.calls.some((call) => call.op === 'freshProfile')
      let before = fresh ? readDocuments(profile) : undefined
      const globalConfig = createGlobalConfig({
        requestRustInvoke: jest.fn(),
        root,
        paths,
        onSettingChanged: (event) => events.push(event)
      })
      const gameConfigs = createGameConfigs({
        config: globalConfig,
        root,
        paths
      })
      const writers = { profile, root, kvs, globalConfig, gameConfigs, seams }

      if (c.presynced) resync(writers)
      if (c.calls.some((call) => call.op === 'firstGameLoad')) {
        // The global config holds its settings in memory; the document is gone from under it.
        rmSync(paths.configPath)
        dropSettingsDoc(root, paths.configPath)
      }
      if (before === undefined) {
        before = readDocuments(profile)
        frames.length = 0
      }

      for (const call of c.calls) {
        try {
          await (c.guarded ? runGuardedCall : runCall)(writers, call)
        } catch (error) {
          thrown.push(error instanceof Error ? error.message : String(error))
        }
      }

      return profile.normaliseValue<SettingsWriteGolden>({
        case: c.id,
        description: c.description,
        platform: c.platform,
        defaultWine: c.platform === 'windows' ? null : WINE,
        before,
        calls: c.calls,
        after: readDocuments(profile),
        events,
        writes: frames
          .filter((frame) => frame.op !== 'flush')
          .map((frame) => frame.store),
        ...(thrown.length > 0 ? { thrown } : {})
      })
    })
  })
}
