/**
 * The "Launch without Steam" verdict types the router and the reply parsers name, and `toView`, the renderer's view of a
 * verdict (the launch plan dropped). The verdict itself is Rust's (`gamelib-steamlaunch` `direct`, 97.3-09 deleted the
 * TypeScript bridge arm, its probes and its v4 cache record). Phase 98 moves `toView` with the registration that calls it.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type {
  SteamDirectLaunchUnavailableReason,
  SteamDirectLaunchView,
  SteamDirectLaunchWarning
} from 'common/types/steam'

export type DirectLaunchKind = 'mac-native' | 'bridge'

interface DirectLaunchPlan {
  binaryPath?: string
  args: string[]
  workingDir?: string
}

type VerdictUnavailableReason = Exclude<
  SteamDirectLaunchUnavailableReason,
  'error'
>

export type DirectLaunchVerdict =
  | {
      applies: true
      kind: DirectLaunchKind
      warning: SteamDirectLaunchWarning
      launch: DirectLaunchPlan
    }
  | { applies: false; reason: VerdictUnavailableReason }

export function toView(verdict: DirectLaunchVerdict): SteamDirectLaunchView {
  return verdict.applies
    ? { applies: true, kind: verdict.kind, warning: verdict.warning }
    : { applies: false, reason: verdict.reason }
}
