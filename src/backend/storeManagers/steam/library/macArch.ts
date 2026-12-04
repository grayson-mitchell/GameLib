import { InstallArgs } from 'common/types'
import { promptMac32WindowsReinstall } from 'backend/utils/macArch'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { SteamRouterGame } from '../router/steamRouter'
import type { ManagerDeps } from 'backend/services/types'
import type { AcfSource } from './installRoot'
import { RUST_STEAMPOLL_MAC_ARCH_VERDICT } from 'common/types/sidecarTransport'
import { invokeSteamPoll } from '../pollRust/rustSteamPoll'
import { steamlibMacArch } from '../mirror/libraryShims'

// ── macOS arch ground-truth check (MAC32-03) ─────────────────────────────────
// Post-install Mach-O binary inspection is the ONLY detector in this phase
// that may ever assert mac_arch === '32'. Steam's manual osarch metadata
// proved absent/unreliable on every macOS launch entry (18-01 finding,
// retired) and the pre-install store-API min-OS heuristic (games.ts
// macArchFromMinOS) structurally never returns '32' either — this is the
// correctness backstop that catches an i386-only mac depot Steam left
// un-tagged.

/**
 * Post-install ground-truth check (MAC32-03). Corrects Steam's un-tagged
 * mac_arch signal by inspecting the installed Mach-O binary — the only path
 * in this phase that may assert mac_arch === '32'.
 *
 * The owner (Rust, D-04, D-28) holds the gate and the write; this keeps the
 * probe between them:
 *  1. `steamlibMacArch({ op: 'check' })`: skip gates, in order — source !==
 *     'native' (a bottle install is a Windows depot, no Mach-O binary belongs to
 *     this game on that path), !isMac, mac_arch already '32' from the Mach-O
 *     check (a curated 'known-fix' '32' does NOT skip, the Mach-O check keeps the
 *     last word) or mac_arch_verified already true: never re-shells on every
 *     install/launch.
 *  2. the Mach-O probe (`steampoll_mac_arch_verdict`, unchanged). An inconclusive
 *     result (no binary located, or no verdict) is a no-op — logs and leaves
 *     mac_arch exactly as-is (T-18-03-03).
 *  3. `steamlibMacArch({ op: 'verdict' })`: the owner persists the verdict with
 *     mac_arch_source: 'macho' and mac_arch_verified: true, pushes the entry,
 *     reports the known-fix contradiction or the 32-bit case, and sends the
 *     `steamMacArchVerdict` frame.
 *
 * This function never prompts. The i386 recovery (CONTEXT D-6) starts from that
 * frame's listener (`registerSteamMacArchVerdictListener`, 89-15), decoupled, so
 * it never blocks the install 'installed' badge-flip UX and is never shown twice
 * (T-89-34). Never rejects: a call the owner could not answer is logged by kind
 * and the next focus reconcile tries again.
 *
 * Exported for unit testing.
 */
export async function verifyMacArchGroundTruth(
  deps: ManagerDeps,
  appId: string,
  installPath: string,
  source: AcfSource
): Promise<void> {
  try {
    const gate = await steamlibMacArch(deps, appId, { op: 'check', source })
    if (!('needed' in gate) || !gate.needed) return

    let rustVerdict: '32' | '64' | null = null
    try {
      rustVerdict = (await invokeSteamPoll(
        deps,
        RUST_STEAMPOLL_MAC_ARCH_VERDICT,
        { installPath }
      )) as '32' | '64' | null
    } catch {
      rustVerdict = null
    }
    if (rustVerdict === null) {
      logInfo(
        `Steam: verifyMacArchGroundTruth inconclusive for appId ${appId} — leaving mac_arch unchanged`,
        LogPrefix.Steam
      )
      return
    }
    await steamlibMacArch(deps, appId, { op: 'verdict', verdict: rustVerdict })
  } catch (err) {
    logWarning(
      `Steam: verifyMacArchGroundTruth failed for appId ${appId} (${err instanceof Error ? err.name : typeof err})`,
      LogPrefix.Steam
    )
  }
}

/**
 * MAC32-03 / CONTEXT D-6: user-consented i386 recovery. Steam left this
 * game's mac depot un-tagged and the post-install Mach-O check proved it is
 * i386-only — unrunnable on this version of macOS (Apple removed 32-bit
 * support in Catalina, 2019).
 *
 * Presents a native confirm dialog via Electron's `dialog.showMessageBox` —
 * this codebase's established backend-AWAITED confirm primitive (see
 * legendary/eos_overlay.ts's remove()/enable()) — deliberately NOT
 * showDialogBoxModalAuto, whose `buttons[].onClick` callbacks travel over
 * IPC (webContents.send uses the structured-clone algorithm, which cannot
 * carry function values) and so can never round-trip a confirm decision back
 * into this async function; dialog.showMessageBox is a native, in-process,
 * awaitable primitive with no such limitation.
 *
 * On confirm: force-uninstalls the dead native copy, then re-installs —
 * which now routes through the bottle because isBottleEligible() honors the
 * mac_arch:'32' verdict verifyMacArchGroundTruth already persisted.
 * On cancel/dismiss: leaves the (unrunnable) native install in place; the
 * '32' verdict stays cached (persisted by verifyMacArchGroundTruth BEFORE
 * this prompt fires) so the badge and future routing reflect reality either
 * way.
 *
 * Exported for unit testing.
 */
export async function promptI386Recovery(
  deps: ManagerDeps,
  appId: string
): Promise<void> {
  const confirmed = await promptMac32WindowsReinstall(deps, 'steam')

  if (!confirmed) {
    logInfo(
      `Steam: user declined i386 recovery for appId ${appId} — native install left in place (unrunnable)`,
      LogPrefix.Steam
    )
    return
  }

  logInfo(
    `Steam: user confirmed i386 recovery for appId ${appId} — force-uninstalling the native copy and reinstalling via the bottle`,
    LogPrefix.Steam
  )
  // 90.2-24: the router, so the reinstall routes through Rust's install route like any other.
  const game = new SteamRouterGame(appId, deps)
  await game.forceUninstall()
  await game.install({} as InstallArgs)
}
