/**
 * Steam bridge launch known-fixes applier (quick 261024-tny).
 *
 * The Steam-side counterpart of launcher.ts `installFixes` plus
 * `getKnownFixesEnvVariables`: it reads the tier-1 file `<appId>-steam.json`
 * (local/bundled/remote, allow-listed; quick 261025-vnf) and applies its
 * winetricks verbs, runInPrefix entries and envVariables to the per-app
 * bridge bottle `GameLibSteamBridge-<appId>`.
 *
 * Why `installFixes` cannot be reused for Steam: `Winetricks.install` resolves
 * the SteamGame's own settings rather than the bridge bottle,
 * `runWineCommandOnGame` refuses steam, and `prepareWineLaunch` does prefix and
 * DXVK work the bridge deliberately skips.
 *
 * `registry` (quick 261025-mfz): `reg add /f` values for the bottle, in both
 * registry views unless the entry narrows `views`. Comes from the tier-2 file
 * `<appId>-steam.profile.json`, honoured only from the bundled
 * (`public/fixes/`) and local (`fixes/local/`) sources, never the remote layer
 * (decision 6 of per-game-compat-fixes-architecture.md); the layering lives in
 * `readKnownFixProfile`. Validation and application live in Rust (Phase 88, 88-14):
 * `applyRegistryFixes` (`launchrust/knownFixes.ts`) sends the app id, the settings and
 * the bottle folder, and Rust reads the Steam tier-2 profile itself. The applied-fix ledger and
 * reversal (decision 5) are deferred, like D2: turning a profile off does not
 * remove a value already written.
 *
 * D2: winetricks verbs re-run on every launch, as for other stores. There is
 * no applied-fix ledger.
 *
 * `overlays` (quick 261027-n77): tier-2 entries naming a catalogue overlay (a
 * GStreamer plugin dir) are installed on demand and appended to
 * `GST_PLUGIN_PATH` after the tier-1 entries, on darwin + CrossOver only; Rust resolves
 * them (`resolveKnownFixOverlayEnv`, 88-14) from the base values this file holds.
 * Every known-fix env var applied is logged.
 *
 * GameMaker D3D11 default (quick 261028-k7l): when `CX_GRAPHICS_BACKEND` is
 * set by neither the user env nor tier-1, a launch exe that passes the
 * three-signal GameMaker D3D11 runner check (see `bridge/gameMakerRunner.ts`)
 * gets `CX_GRAPHICS_BACKEND=dxvk`, even with no fixes file and no profile.
 * Precedence: user env > tier-1 > default. `public/fixes/1603180-steam.json`
 * is kept as a regression pin.
 *
 * `launchArgs` / `exeOverride` (quick 261029-mbl): `steamBridgeLaunchCommandParts`
 * builds the non-DRM wine command (`[exe, ...launchArgs]`, with the contained
 * exeOverride replacing the exe). DRM mode and `steam://rungameid` launches do
 * not apply them. The bridge shim is placed beside the PICS launch exe at
 * install, so an override in another directory may run without it.
 *
 * This function never rejects: a fix failure logs a warning and the launch
 * continues, so it can never mark the bridge failed for the session.
 */

import type { StatusUpdateDeps } from 'backend/appRuntime'
import type { RustInvokeDeps } from '../../host/rustInvokeDeps'
import type { AbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import type { AppPaths } from 'backend/process/context'
import { isAbsolute, relative, resolve, sep } from 'node:path'
import type { EnviromentVariable, GameSettings } from 'common/types'
import type { ManagerDeps } from 'backend/services/types'
import { winetricksInstallVerbs } from 'backend/enginewine/tools'
import {
  lastEnvOption,
  logKnownFixEnv,
  readKnownFixes,
  readKnownFixLaunchOverridesSync,
  readKnownFixProfile,
  type KnownFixLocalPathsDeps,
  type KnownFixPathsDeps
} from 'backend/launchrust/knownFixTwins'
import { sendGameStatusUpdate } from 'backend/utils'
import { logWarning, LogPrefix } from 'backend/logger'
import {
  applyRegistryFixes,
  resolveKnownFixOverlayEnv
} from 'backend/launchrust/knownFixes'
import {
  settleKnownFixOverlayEnv,
  settleKnownFixRegistry
} from '../../knownFixLaunchReply'
import { KNOWN_FIX_OVERLAY_BASE_ENV_KEYS } from 'common/knownFixOverlayCatalogue'
import { getBottleDir } from 'backend/enginewine/twin'
import { detectGameMakerD3d11Runner } from './bridge/gameMakerRunner'

// The shim's feature catalogue (spike 034). Every entry is generic: a feature
// name the shim implements and a validator for its parameters. The shim reads
// at most 16 patterns of under 64 bytes each.
const WGL_EXTENSION_PATTERN = /^[A-Za-z0-9_]{1,62}\*?$/
const MAX_WGL_PATTERNS = 16

/**
 * `fix.<feature>=<value>` lines for `gamelib_bridge.cfg` from the tier-2
 * profile's `shimFeatures`. An unknown feature or invalid parameter is dropped
 * with a warning, never passed to the shim.
 */
export function steamShimFeatureCfgLines(
  deps: KnownFixLocalPathsDeps,
  appId: string
): string[] {
  const features: unknown = readKnownFixProfile(
    deps,
    appId,
    'steam'
  )?.shimFeatures
  if (features === undefined) return []
  if (typeof features !== 'object' || features === null) {
    logWarning(
      `Steam ${appId}: shimFeatures is not an object, ignoring it`,
      LogPrefix.Steam
    )
    return []
  }
  const lines: string[] = []
  for (const [name, value] of Object.entries(features)) {
    if (name !== 'wgl.hideExtensions') {
      logWarning(
        `Steam ${appId}: unknown shim feature '${name}', ignoring it`,
        LogPrefix.Steam
      )
      continue
    }
    const patterns = Array.isArray(value)
      ? value.filter(
          (p): p is string =>
            typeof p === 'string' && WGL_EXTENSION_PATTERN.test(p)
        )
      : []
    if (
      !Array.isArray(value) ||
      patterns.length !== value.length ||
      patterns.length === 0 ||
      patterns.length > MAX_WGL_PATTERNS
    ) {
      logWarning(
        `Steam ${appId}: invalid ${name} patterns ${JSON.stringify(value)}, ignoring the feature`,
        LogPrefix.Steam
      )
      continue
    }
    lines.push(`fix.${name}=${patterns.join(',')}`)
  }
  return lines
}

type DefaultEnvEntry = { key: string; value: string; source: string }

/**
 * quick 261028-k7l: the generic GameMaker D3D11 runner default. Null unless
 * the bridge is the CrossOver path, CX_GRAPHICS_BACKEND is unset in `envSoFar`
 * (checked BEFORE scanning so a pinned title is never scanned) and the
 * detector matches. Never throws.
 */
async function gameMakerGraphicsDefault(
  rust: RustInvokeDeps,
  appId: string,
  settings: GameSettings,
  envSoFar: EnviromentVariable[],
  exePath: string | undefined
): Promise<DefaultEnvEntry | null> {
  if (exePath === undefined) return null
  if (settings.wineVersion?.type !== 'crossover') return null
  if (lastEnvOption(envSoFar, 'CX_GRAPHICS_BACKEND') !== undefined) return null
  try {
    const result = await detectGameMakerD3d11Runner(rust, exePath)
    if (!result.match) return null
    return {
      key: 'CX_GRAPHICS_BACKEND',
      value: 'dxvk',
      source:
        'GameMaker D3D11 runner default: data.win + d3d11.dll import + CheckMultisampleQualityLevels probe'
    }
  } catch (error) {
    logWarning(
      `Steam ${appId}: GameMaker runner detection threw: ${String(error)}`,
      LogPrefix.Steam
    )
    return null
  }
}

/** The JSON kind of a value as a warning phrases it, never the value itself. */
function jsonKind(value: unknown): string {
  if (value === null) return 'null'
  if (Array.isArray(value)) return 'a list'
  switch (typeof value) {
    case 'string':
      return 'a string'
    case 'number':
      return 'a number'
    case 'boolean':
      return 'a boolean'
    default:
      return 'an object'
  }
}

/** A key as a warning shows it: escaped so a control character cannot break the log line, cut at 64 characters. */
function shownKey(key: string): string {
  const escaped = JSON.stringify(key).slice(1, -1)
  return escaped.length > 64 ? `${escaped.slice(0, 64)}...` : escaped
}

/**
 * The tier-1 `envVariables` of a fix as env entries, under the same shape rule as Rust's `known_fix_env` (quick
 * 261129-cn8). The reader hands the file's value on unchecked, so it is `unknown` here: a value that is not an object
 * gives no entries and one warning; inside an object a string is kept, a number or boolean is kept as its `String()`
 * text, and a null, list or object value is dropped with one warning for its key. A warning names the key and the JSON
 * kind and never a value, so no bridged game gets index keys, `null` or `[object Object]` in its environment.
 */
function tier1EnvEntries(appId: string, raw: unknown): EnviromentVariable[] {
  if (raw === undefined) return []
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    logWarning(
      `Steam ${appId}: 'envVariables' must be an object of string values, ignoring ${jsonKind(raw)}.`,
      LogPrefix.Steam
    )
    return []
  }
  const entries: EnviromentVariable[] = []
  for (const [key, value] of Object.entries(raw)) {
    if (typeof value === 'string') {
      entries.push({ key, value })
    } else if (typeof value === 'number' || typeof value === 'boolean') {
      entries.push({ key, value: String(value) })
    } else {
      logWarning(
        `Steam ${appId}: 'envVariables' value '${shownKey(key)}' must be a string, ignoring ${jsonKind(value)}.`,
        LogPrefix.Steam
      )
    }
  }
  return entries
}

/** What the bridge known-fix applier reaches through a slice (66.1 R3). */
export type BridgeKnownFixDeps = Pick<ManagerDeps, 'commandRunner'> &
  StatusUpdateDeps &
  RustInvokeDeps & {
    paths: AppPaths
    aborts: Pick<AbortRegistry, 'create' | 'delete'>
  }

export async function applySteamBridgeKnownFixes(
  deps: BridgeKnownFixDeps,
  appId: string,
  bridgeBottleSettings: GameSettings,
  installRoot: string | undefined,
  exePath?: string
): Promise<GameSettings> {
  const fixes = readKnownFixes(deps, appId, 'steam')
  const profile = readKnownFixProfile(deps, appId, 'steam')
  if (!fixes && !profile) {
    const entry = await gameMakerGraphicsDefault(
      deps,
      appId,
      bridgeBottleSettings,
      bridgeBottleSettings.enviromentOptions ?? [],
      exePath
    )
    if (!entry) return bridgeBottleSettings
    logKnownFixEnv(`Steam ${appId}`, [entry], LogPrefix.Steam)
    return {
      ...bridgeBottleSettings,
      enviromentOptions: [
        ...(bridgeBottleSettings.enviromentOptions ?? []),
        { key: entry.key, value: entry.value }
      ]
    }
  }

  try {
    const { runWineCommand } = deps.commandRunner

    // First (registry then dllOverrides), so later fix steps see the marker. Rust reads the Steam tier-2 profile
    // itself and applies it into the bottle with `wait: false` and the prefix check skipped (88-14); values
    // already present in the bottle's system.reg/user.reg are skipped there and a timed-out reg add is killed.
    // A profile with neither key is nothing to apply, so no call is made for it.
    if (
      profile?.registry !== undefined ||
      profile?.dllOverrides !== undefined
    ) {
      const label = `Steam ${appId}`
      await settleKnownFixRegistry(
        label,
        applyRegistryFixes(
          deps,
          appId,
          label,
          bridgeBottleSettings,
          bridgeBottleSettings.wineCrossoverBottle
            ? getBottleDir(deps.paths, bridgeBottleSettings.wineCrossoverBottle)
            : null
        )
      )
    }

    if (fixes?.winetricks) {
      sendGameStatusUpdate(deps, {
        appName: appId,
        runner: 'steam',
        status: 'winetricks'
      })

      // Winetricks needs the bottle's own prefix; the bridge settings carry
      // the GLOBAL winePrefix.
      const winetricksSettings: GameSettings = {
        ...bridgeBottleSettings,
        winePrefix: getBottleDir(
          deps.paths,
          bridgeBottleSettings.wineCrossoverBottle
        )
      }
      const verbs: string[] = []
      for (const verb of fixes.winetricks) {
        if (typeof verb !== 'string' || verb === '' || verb.startsWith('-')) {
          logWarning(
            `Steam ${appId}: skipping invalid winetricks verb ${JSON.stringify(verb)}`,
            LogPrefix.Steam
          )
          continue
        }
        verbs.push(verb)
      }
      if (verbs.length > 0) {
        try {
          // Phase 87 (87-35): the verbs install in Rust, one after another, one outcome word per verb.
          const outcomes = (await winetricksInstallVerbs(deps, {
            settings: winetricksSettings,
            runner: 'steam',
            appName: appId,
            verbs
          })) as string[]
          for (const [index, verb] of verbs.entries()) {
            if (outcomes[index] !== 'installed') {
              logWarning(
                `Steam ${appId}: winetricks ${verb} did not install (${outcomes[index]})`,
                LogPrefix.Steam
              )
            }
          }
        } catch (error) {
          logWarning(
            `Steam ${appId}: winetricks ${verbs.join(', ')} threw: ${String(error)}`,
            LogPrefix.Steam
          )
        }
      }
    }

    if (fixes?.runInPrefix) {
      if (installRoot === undefined) {
        logWarning(
          `Steam ${appId}: skipping runInPrefix fixes, install root unknown`,
          LogPrefix.Steam
        )
      } else {
        sendGameStatusUpdate(deps, {
          appName: appId,
          runner: 'steam',
          status: 'redist',
          context: 'FIXES'
        })
        for (const entry of fixes.runInPrefix) {
          const fullPath = resolve(installRoot, entry)
          const rel = relative(resolve(installRoot), fullPath)
          if (rel.split(sep)[0] === '..' || isAbsolute(rel) || rel === '') {
            logWarning(
              `Steam ${appId}: skipping runInPrefix entry ${entry}, outside the install root`,
              LogPrefix.Steam
            )
            continue
          }
          try {
            // skipPrefixCheck matches the bridge launch, so a non-CrossOver
            // fallback can never trigger verifyWinePrefix on the global prefix.
            const result = await runWineCommand({
              commandParts: [fullPath],
              gameSettings: bridgeBottleSettings,
              wait: true,
              protonVerb: 'run',
              skipPrefixCheckIKnowWhatImDoing: true
            })
            if (result?.code) {
              logWarning(
                `Steam ${appId}: runInPrefix ${entry} exited with code ${result.code}`,
                LogPrefix.Steam
              )
            }
          } catch (error) {
            logWarning(
              `Steam ${appId}: runInPrefix ${entry} threw: ${String(error)}`,
              LogPrefix.Steam
            )
          }
        }
      }
    }

    // enviromentOptions is the channel runWineCommand already applies via
    // setupEnvVars. Appending puts fix vars after the user's own, matching
    // GOG's fixes-win precedence. setupWineEnvVars (CX_BOTTLE) still wins, so
    // a fix can never redirect the bottle. options.env would be overridden
    // by setupEnvVars.
    // The tier-1 entries follow the shape rule of Rust's `known_fix_env` (quick 261129-cn8): string values only, with
    // a number or boolean as its `String()` text.
    const tier1Entries = tier1EnvEntries(appId, fixes?.envVariables)
    const merged = [
      ...(bridgeBottleSettings.enviromentOptions ?? []),
      ...tier1Entries
    ]
    // The base values Rust resolves the overlays against: the merged env first, the sidecar's own env second, for
    // the overlay env keys only (T-88-33).
    const baseValues: Record<string, string> = {}
    for (const key of KNOWN_FIX_OVERLAY_BASE_ENV_KEYS) {
      const value = lastEnvOption(merged, key) ?? process.env[key]
      if (value !== undefined) baseValues[key] = value
    }
    const overlayEnv =
      profile?.overlays === undefined
        ? {}
        : await settleKnownFixOverlayEnv(
            `Steam ${appId}`,
            resolveKnownFixOverlayEnv(
              deps,
              appId,
              `Steam ${appId}`,
              bridgeBottleSettings.wineVersion?.type ?? null,
              baseValues
            )
          )
    const overlayEntries = Object.entries(overlayEnv).map(([key, value]) => ({
      key,
      value
    }))
    const defaultEntry = await gameMakerGraphicsDefault(
      deps,
      appId,
      bridgeBottleSettings,
      merged,
      exePath
    )
    if (
      tier1Entries.length === 0 &&
      overlayEntries.length === 0 &&
      !defaultEntry
    ) {
      return bridgeBottleSettings
    }
    logKnownFixEnv(
      `Steam ${appId}`,
      [
        ...tier1Entries.map((e) => ({ ...e, source: 'tier-1' })),
        ...overlayEntries.map((e) => ({ ...e, source: 'overlay' })),
        ...(defaultEntry ? [defaultEntry] : [])
      ],
      LogPrefix.Steam
    )
    return {
      ...bridgeBottleSettings,
      enviromentOptions: [
        ...merged,
        ...overlayEntries,
        ...(defaultEntry
          ? [{ key: defaultEntry.key, value: defaultEntry.value }]
          : [])
      ]
    }
  } catch (error) {
    logWarning(
      `Steam ${appId}: known-fixes application failed: ${String(error)}`,
      LogPrefix.Steam
    )
    return bridgeBottleSettings
  }
}

/**
 * quick 261029-mbl: the non-DRM bridge wine command parts. The known-fix
 * exeOverride (contained to `installRoot`) replaces `exePath`; launchArgs
 * follow. Never throws: any failure keeps the default exe.
 */
export function steamBridgeLaunchCommandParts(
  deps: KnownFixPathsDeps,
  appId: string,
  exePath: string,
  installRoot: string | undefined
): string[] {
  try {
    const fix = readKnownFixLaunchOverridesSync(
      deps,
      appId,
      'steam',
      installRoot
    )
    return [fix.exeOverride ?? exePath, ...fix.launchArgs]
  } catch (error) {
    logWarning(
      `Steam ${appId}: could not read launch overrides, using the default executable. ${String(error)}`,
      LogPrefix.Steam
    )
    return [exePath]
  }
}
