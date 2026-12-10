import type { GameSettings } from 'common/types'
import type { RustInvokeArgsOf } from 'common/types/ipc/rustInvoke'
import type { RUST_STEAMBRIDGE_LAUNCH } from 'common/types/sidecarTransport'
import type { BridgeBottleFacts } from '../bridgeBottleLifecycle'

/**
 * Phase 97 residue (96.2-15, D-06, 96.2 plan-time decision Q1): the one builder of the `steambridge_launch` payload.
 *
 * The Rust launch op takes the launch's prepared inputs as data. The TypeScript head still prepares them until 97 moves
 * that: it resolves the exe, picks the engine, places the shim, applies the known fixes and the DLL overrides, stages the
 * DRM and overlay runners and computes the command parts, the start folder and the wine log. Each head arm (the bridge,
 * no-steam-api and withheld, without-Steam, DRM) then hands what it computed to this builder and sends the answer through
 * `steambridgeLaunch`. Nothing here decides anything: it is no I/O, no clock, no module state and no step of the head,
 * and the parts it takes are copied, never mutated or kept.
 *
 * Its caller is `fireBridgeWineLaunch` (`gameBridgeWineLaunch.ts`), which arrives in 96.2-16; it goes with 97's head.
 */

/** What the Rust op takes: the channel's own input type, so a member the wire gains or drops fails to compile here. */
type BridgeLaunchOpInput = RustInvokeArgsOf<typeof RUST_STEAMBRIDGE_LAUNCH>[0]

/**
 * The helper-side parts: only a launch that has a helper has them. A launch with no helper (no-steam-api, a withheld shim,
 * DRM, without-Steam) sends `helper: null`, which is the head's `null`.
 */
interface BridgeLaunchHelperParts {
  /** Every placed shim; the op places a cfg copy beside each. */
  readonly shimPaths: readonly string[]
  /** The known fix's cfg lines (`fix.<feature>=<value>`). */
  readonly fixLines: readonly string[]
  /**
   * The shim's interface-version pool, as the head holds it (the verdict's `{ family: version }` record). The payload lists
   * it in the record's own insertion order, which is the order the cfg writes them.
   */
  readonly interfaceVersions: Readonly<Record<string, string>>
}

/** One member per `LaunchInput` member the head produces, in the shapes the head holds them. */
export interface BridgeLaunchOpParts {
  /** The Steam appId. */
  readonly appId: string
  /** The launch is offline. */
  readonly offline: boolean
  /** The game's title, for a dialog. */
  readonly title: string
  /** The exe to launch, after any known-fix override. */
  readonly exePath: string
  /** The game's install root, or nothing when the head could not resolve one (then no monitor and no deadline). */
  readonly installRoot?: string | null | undefined
  /** The helper-side parts, or `null` for a launch with no helper. */
  readonly helper: BridgeLaunchHelperParts | null
  /** The final launch settings the head produced (the wine command's settings). */
  readonly settings: GameSettings
  /** The settings the shared-redist step runs under (the head's settings before the known fixes). */
  readonly redistSettings: GameSettings
  /** The wine command's parts. */
  readonly commandParts: readonly string[]
  /** The folder the wine command starts in. */
  readonly startFolder: string
  /** The 96.1 facts of the app's bottle (`bridgeBottleFacts`, Q6), kept with the session record. */
  readonly facts: BridgeBottleFacts
  /**
   * The without-Steam arm (no shim, no helper, no cfg): its extra args, which the op appends after `commandParts`.
   * Absent or `null` is not that arm.
   */
  readonly withoutSteam?: { readonly args: readonly string[] } | null
  /**
   * The DRM-mode arm. Its `commandParts` are the DRM ones (the registry prefix, the helper and the game's Windows path),
   * `wineLogPath` is its wine log and `helper` is `null`; the staging that produced them is the head's. Absent is not
   * that arm.
   */
  readonly drm?: boolean
  /**
   * The overlay arm, on the bridge route or beside DRM: the shim lines the head holds for the launch log. Absent or `null`
   * is no overlay, which sends no lines.
   */
  readonly overlay?: { readonly shimLines: readonly string[] } | null
  /** The launch's wine log (the DRM trace's, or the overlay's own), or nothing for a launch with none. */
  readonly wineLogPath?: string | null | undefined
}

/**
 * The `steambridge_launch` payload for one launch. Pure: the same parts always give a deep-equal payload, and the lists
 * are copies, so a later change to the payload cannot reach the parts. `settings` and `redistSettings` ride by reference:
 * they are opaque objects the wire serialises, and the builder does not read into them.
 *
 * An absent install root is `null`, and so is an empty one (the head reads both as "no install root").
 */
export function buildBridgeLaunchOpInput(
  parts: BridgeLaunchOpParts
): BridgeLaunchOpInput {
  const { helper, facts } = parts
  return {
    appId: parts.appId,
    offline: parts.offline,
    title: parts.title,
    exePath: parts.exePath,
    installRoot:
      parts.installRoot === undefined ||
      parts.installRoot === null ||
      parts.installRoot === ''
        ? null
        : parts.installRoot,
    helper:
      helper === null
        ? null
        : {
            shimPaths: [...helper.shimPaths],
            fixLines: [...helper.fixLines],
            interfaceVersions: Object.entries(helper.interfaceVersions).map(
              ([family, version]) => ({ family, version })
            )
          },
    settings: parts.settings,
    redistSettings: parts.redistSettings,
    commandParts: [...parts.commandParts, ...(parts.withoutSteam?.args ?? [])],
    startFolder: parts.startFolder,
    facts: {
      protectedNames: [...facts.protectedNames],
      drmRunnerBinDir: facts.drmRunnerBinDir,
      registeredWineserverBin: facts.registeredWineserverBin,
      hintWineBins: [...facts.hintWineBins]
    },
    arms: {
      withoutSteam: parts.withoutSteam != null,
      drm: parts.drm === true,
      overlay: parts.overlay != null
    },
    wineLog: parts.wineLogPath == null ? null : { path: parts.wineLogPath },
    overlayShimLines: [...(parts.overlay?.shimLines ?? [])]
  }
}
