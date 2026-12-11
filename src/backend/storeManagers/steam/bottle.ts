/**
 * The pure-read twin of the Rust `bottled::facts` (96.3-18): the Steam bottle facts the synchronous library, router and
 * bridge readers still need in TypeScript (`getBottleSteamappsDir`, and the helpers `createSteamBottle` builds:
 * `isSteamBottleProvisioned`, `getSteamBottleSettings`, `resolveCrossoverWine`, `persistedWineBins`). It shares the
 * `bottled_facts` vectors with the Rust, and it only reads: nothing here writes the Steam bottle row (Pitfall 2; the
 * correction `getSteamBottleSettings` used to persist on read is the Rust Play's write, once, at launch).
 *
 * Provisioning, readiness, launch and uninstall of the bottled Steam client are Rust's (96.3); the bottled-Steam
 * auth state is opaque (D-04) and never inspected here.
 */
import { join } from 'path'
import { existsSync } from 'graceful-fs'
import type { GameSettings, WineInstallation } from 'common/types'
import type { GlobalConfigSlice } from 'backend/config'
import type { Stores } from 'backend/services/types'
// NOTE: `runWineCommand` is imported LAZILY (dynamic import inside the two
// async functions that use it) rather than statically. Importing it at module
// load pulls in backend/launcher -> the full storeManagers barrel (sideload ->
// shortcuts -> fs-extra), which breaks any unit test that imports bottle.ts for
// its pure helpers (e.g. steam/library.ts consumers like games.test.ts). Only
// the provisioning/command functions actually need it, so defer the load.
import { DEFAULT_STEAM_BOTTLE_NAME } from './constants'
import { getBottleDir, isBottleProvisioned } from 'backend/enginewine/twin'
import type { AppPaths } from 'backend/process/context'
import type { SteamLaunchRuntime } from './steamLaunchRuntime'

// ── Phase 24 (24-04): dedicated bridge bottle (macOS native Steam bridge) ──
// D-08/R6/Pitfall 1: the per-game bridge bottle name prefix (`<prefix>-<appId>`).
// No bottle of the bare name is created, resolved or listed. It stays distinct
// from the Phase 17 DEFAULT_STEAM_BOTTLE_NAME bottle above — that one already
// contains a full bottled Windows Steam client, directly conflicting with R6's
// "no Windows Steam client in the bottle" acceptance bar — so
// getBridgeBottleSettings()/isBridgeBottleReady() can never accidentally
// resolve the Phase 17 bottle.
export const DEFAULT_BRIDGE_BOTTLE_NAME = 'GameLibSteamBridge'

// CrossOver's cxbottle CLI lives in the CrossOver install's bin dir. Where
// that install is (/Applications, ~/Applications, anywhere mdfind finds it) is
// resolved by ./crossoverLocation — nothing here hard-codes it (quick
// 261024-cjq). GAP-17-CEF-RECREATE-RUNNING: the sibling `wineserver` binary and
// the CrossOver root are derived from the resolved bin dir:
//   wineserver binary = <bin dir>/wineserver
//   CX_ROOT           = dirname(<bin dir>)  (.../SharedSupport/CrossOver)
const wineserverIn = (binDir: string): string => join(binDir, 'wineserver')

export const CROSSOVER_MISSING = 'crossover-missing' as const
/** D-12: `cxbottle --create` exceeded its cap (for example an expired trial dialog). */
export const CROSSOVER_CREATE_TIMEOUT = 'crossover-create-timeout' as const
/**
 * 59-REVIEW WR-02: `cxbottle --create` exited (or threw) without producing cxbottle.conf. A
 * non-timeout create failure is how a broken CrossOver most often shows itself, and D-09 routes a
 * broken CrossOver to the built-in engine (the fallback condition itself lives in
 * installBridgeGame).
 */
export const CROSSOVER_CREATE_FAILED = 'crossover-create-failed' as const
/**
 * 59-REVIEW CR-01: bottle creation was cancelled (install abort / quit). Not a failure: the caller
 * must not fall back to another engine.
 */
export const PROVISION_ABORTED = 'provision-aborted' as const

/**
 * GAP-17-PFX86-PATH: the CrossOver `win10` bottle template does not
 * guarantee a 64-bit prefix. A 32-bit (`win32`) prefix has NO
 * `Program Files (x86)` directory at all — 32-bit apps (including Steam,
 * which is itself a 32-bit executable) install directly under
 * `Program Files`. Verified on real CrossOver 26.2 / macOS: the bottle's
 * `cxbottle.conf` reported `WineArch = win32`, and Steam installed to
 * `drive_c/Program Files/Steam/steam.exe` — NOT `Program Files (x86)`.
 * Hardcoding the x86 path here meant the bottle never read as ready for such
 * a bottle, so the guided flow re-ran SteamSetup.exe on every Install click
 * even though Steam was already installed and working.
 *
 * Order matters: x86 first (win64 prefix, the common/expected CrossOver
 * layout), plain `Program Files` second (win32 prefix fallback).
 */
const STEAM_ROOT_SEGMENTS: string[][] = [
  ['Program Files (x86)', 'Steam'],
  ['Program Files', 'Steam']
]

/**
 * Shared both-root resolver (GAP-17-PFX86-PATH): probes every candidate
 * Steam-root layout inside the bottle's `drive_c` and returns whichever one
 * the bottle actually created. The Rust `bottle_steamapps_dir` is its
 * counterpart (96.3); the TS readers of the bottle's steamapps dir
 * (getBottleSteamappsDir) route through this single resolver rather than
 * duplicating the probe.
 *
 * Resolution order:
 *  1. The first candidate root whose `steam.exe` exists (the real
 *     "which layout did this bottle actually use" signal).
 *  2. If no candidate has steam.exe yet, the first candidate root whose
 *     directory itself exists (bottle created but Steam not installed).
 *  3. Otherwise the FIRST (x86) candidate, so pre-install path
 *     construction (the pre-install steamapps dir) is still
 *     deterministic.
 *
 * Pure `existsSync` probe only — never writes to disk.
 */
function resolveBottleSteamRoot(
  paths: Pick<AppPaths, 'userHome'>,
  bottleName: string
): string {
  const bottleDir = getBottleDir(paths, bottleName)
  const candidateRoots = STEAM_ROOT_SEGMENTS.map((segments) =>
    join(bottleDir, 'drive_c', ...segments)
  )

  const byExe = candidateRoots.find((root) =>
    existsSync(join(root, 'steam.exe'))
  )
  if (byExe) return byExe

  const byDir = candidateRoots.find((root) => existsSync(root))
  if (byDir) return byDir

  return (
    candidateRoots[0] ??
    join(bottleDir, 'drive_c', 'Program Files (x86)', 'Steam')
  )
}

/**
 * The bottle's OWN steamapps ACF root — distinct from the native
 * `defaultSteamPath`. Windows Steam installs here inside the bottle's Wine
 * prefix, regardless of host OS. Resolves under EITHER prefix layout via
 * resolveBottleSteamRoot (GAP-17-PFX86-PATH).
 */
export function getBottleSteamappsDir(
  paths: Pick<AppPaths, 'userHome'>,
  bottleName: string
): string {
  return join(resolveBottleSteamRoot(paths, bottleName), 'steamapps')
}

/**
 * How the Steam bottle finds CrossOver: the sync fast path (the hinted wine binaries and the two default install
 * locations; `resolveCrossoverWine` reads it inline) is the twin `crossoverBinDirSync` (87-56b). The async lookup is
 * Rust's, and the bottle no longer asks it (96.3-18).
 */
export interface SteamCrossoverLocator {
  resolveCrossoverBinDir: (opts?: {
    wineVersion?: WineInstallation
    hintWineBins?: string[]
  }) => string | undefined
}

/** What the bottle helpers read: the bottle config store and the global settings. */
export interface SteamBottleDeps {
  /**
   * The boot's CrossOver locator: a facade over the twin (sync) and the host's Rust transport (async), resolved at
   * call time.
   */
  crossover: SteamCrossoverLocator
  stores: { steam: Pick<Stores['steam'], 'steamBottleConfigStore'> }
  config: Pick<GlobalConfigSlice, 'getSettings'>
  paths: Pick<AppPaths, 'userHome'>
}

/**
 * The Steam bottle helpers that read the dedicated bottle config store, built once per boot
 * (D-05, 66.3-15) and passed to consumers by slice. Construction reads nothing and does no I/O.
 */
export function createSteamBottle(deps: SteamBottleDeps) {
  /** Resolved per call so construction touches no store. */
  const configStore = () => deps.stores.steam.steamBottleConfigStore

  function persistedWineBins(): string[] {
    const bin = configStore().get_nodefault('wineVersion')?.bin
    return bin ? [bin] : []
  }

  /**
   * isBottleProvisioned() for the Steam bottle: the stored bottle name, falling back to
   * DEFAULT_STEAM_BOTTLE_NAME (the no-argument default that used to live in isBottleProvisioned).
   */
  function isSteamBottleProvisioned(): boolean {
    return isBottleProvisioned(
      deps.paths,
      configStore().get_nodefault('bottleName') ?? DEFAULT_STEAM_BOTTLE_NAME
    )
  }

  /**
   * Composes a GameSettings-shaped object for the dedicated Steam bottle,
   * sourced from steamBottleConfigStore and falling back to
   * DEFAULT_STEAM_BOTTLE_NAME / the global default Wine engine. Used wherever
   * a bottled Steam operation needs a GameSettings to hand to runWineCommand.
   *
   * debug/steam-bottle-uninstall-reverts (root cause, mirrors D-UAT-24-06):
   * the dedicated Steam bottle is created and populated entirely via
   * CrossOver's own `cxbottle` mechanism (D-08 CrossOver-only lifecycle) and
   * can only be correctly dispatched into by CrossOver's own `wine` binary —
   * setupWineEnvVars (launcher.ts) sets `CX_BOTTLE` ONLY for
   * `wineVersion.type === 'crossover'`; any other type (e.g. Game Porting
   * Toolkit's `'toolkit'`, which can end up persisted here via an unguarded
   * self-heal write — the Rust install-form engine write or the Rust setup's
   * wine check (96.3-08/09) — or simply inherited from
   * globalSettings.wineVersion) instead routes
   * through `WINEPREFIX = gameSettings.winePrefix`, which this function never
   * overrides and which may not even point at a prefix that exists on disk.
   * The result: every dispatchToBottledSteam call (install/launch/uninstall)
   * fires the bottled steam.exe against the WRONG Wine environment and the
   * process exits almost instantly, never becoming a resident Steam client.
   * Resolve CrossOver's own engine whenever the candidate wineVersion isn't
   * already type 'crossover' — falling back to the candidate only when
   * CrossOver itself is absent from disk (dev/CI/non-macOS) — identical
   * posture to getBridgeBottleSettings() below.
   *
   * A pure read (Pitfall 2): the corrected engine is composed for this call and NOT written back to the row. It used to
   * self-heal the store on every read (the poll-tick todo); the Rust Play persists the correction once, at launch
   * (`Composed::corrected_wine`).
   */
  function getSteamBottleSettings(): GameSettings {
    const globalSettings = deps.config.getSettings()
    const storedWineVersion = configStore().get_nodefault('wineVersion')
    const storedBottleName = configStore().get_nodefault('wineCrossoverBottle')

    const candidateWineVersion = storedWineVersion ?? globalSettings.wineVersion
    // 34.13 review A-20: OPTIONAL dereference. The pre-539bc979c body was
    // `wineVersion: storedWineVersion ?? globalSettings.wineVersion` — tolerant
    // of both being absent. `library.ts`'s getBottleSteamappsRoot() calls this
    // getter SOLELY for `wineCrossoverBottle`, and that sits on
    // readAcfState(deps, 'bottle')'s hot path: every install poll tick, every
    // uninstall poll tick, buildBottleInstalledMap, refreshInstallState. A
    // `GlobalConfig.getSettings()` result without a `wineVersion` (the sidecar's
    // config layer is a different code path from Electron's, and this repo has
    // ledgered several hollow sidecar stubs) would turn pure path resolution
    // into a TypeError propagating through the ACF readers.
    const wineVersion =
      candidateWineVersion?.type === 'crossover'
        ? candidateWineVersion
        : (resolveCrossoverWine('CrossOver (Steam bottle runtime)') ??
          candidateWineVersion)

    return {
      ...globalSettings,
      wineCrossoverBottle: storedBottleName ?? DEFAULT_STEAM_BOTTLE_NAME,
      wineVersion
    }
  }

  /**
   * D-UAT-24-06 gap closure (24-15) — GENERALIZED (debug/steam-bottle-
   * uninstall-reverts): resolves CrossOver's OWN wine binary — derived from
   * the resolved CrossOver bin dir (sibling `wine` binary, exactly the
   * path backend/utils/compatibility_layers.ts's getCrossover() computes) —
   * rather than importing that async detector (which would force callers
   * async and ripple to their synchronous callers, see module docstring
   * above). Shared by BOTH the dedicated Steam bottle (getSteamBottleSettings)
   * and the bridge bottle (getBridgeBottleSettings) below — both are
   * CrossOver-created bottles (D-08 CrossOver-only lifecycle) and neither can
   * be correctly dispatched into by a non-CrossOver engine (setupWineEnvVars
   * only wires `CX_BOTTLE` for `type: 'crossover'`; anything else silently
   * routes through `WINEPREFIX` instead, which these getters never point at
   * the actual CrossOver bottle).
   *
   * Returns undefined when CrossOver's `wine` binary is not present on disk
   * (dev/CI/non-macOS), so the caller can fall back to another wineVersion.
   */
  function resolveCrossoverWine(label: string): WineInstallation | undefined {
    const binDir = deps.crossover.resolveCrossoverBinDir({
      hintWineBins: persistedWineBins()
    })
    if (!binDir) {
      return undefined
    }
    const crossoverWineBin = join(binDir, 'wine')
    if (!existsSync(crossoverWineBin)) {
      return undefined
    }
    return {
      bin: crossoverWineBin,
      name: label,
      type: 'crossover',
      wineserver: wineserverIn(binDir)
    }
  }

  return {
    configStore,
    persistedWineBins,
    isSteamBottleProvisioned,
    getSteamBottleSettings,
    resolveCrossoverWine
  }
}

export type SteamBottle = ReturnType<typeof createSteamBottle>

/** What a consumer that only resolves the bottle's settings (for example its steamapps dir) needs. */
export type BottleSettingsDeps = {
  paths: Pick<AppPaths, 'userHome'>
  steamLaunchRuntime: Pick<SteamLaunchRuntime, 'drmRunners'>
  steamBottle: Pick<
    SteamBottle,
    'getSteamBottleSettings' | 'resolveCrossoverWine'
  >
}

/** The bottle slice the Steam engine deps add to the generic engine services (66.3-15). */
export type SteamEngineBottle = {
  steamBottle: Pick<SteamBottle, 'persistedWineBins' | 'resolveCrossoverWine'>
  /** The boot's DRM runner registry the steam engine paths read (66.4-06). */
  steamLaunchRuntime: Pick<SteamLaunchRuntime, 'drmRunners'>
}
