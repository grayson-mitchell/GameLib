/**
 * Phase 89 (plan 12): the gamelib-steamlib OPS, the RUST_STEAMLIB_* channel constants and the shell match
 * arms must not drift, and no steamlib channel may fall back to the sidecar (D-19). Static reads only, no
 * spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'
import {
  RUST_INVOKE_CHANNELS,
  RUST_STEAMLIB_CHANNELS
} from '../../common/types/sidecarTransport'

const ROOT = join(__dirname, '..', '..', '..')
const dispatchRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-steamlib/src/dispatch.rs'),
  'utf8'
)

function extractOps(source: string): string[] {
  const m = /pub const OPS:[^=]*=\s*&\[([^\]]*)\]/.exec(source)
  if (!m) throw new Error('OPS not found')
  return [...defined(m[1], 'OPS body').matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], 'OPS entry')
  )
}

function snakeToPascal(s: string): string {
  return s
    .split('_')
    .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
    .join('')
}

const OPS = extractOps(dispatchRs)

/**
 * The crate ops the shell no longer routes. Each keeps its crate op for an in-process caller, so only the rustInvoke
 * channel retires:
 * - `steamlib_apply_refresh` (90-19, P-11): the Refresh is applied in-process by `gamelib-steamsvc`, so TypeScript has
 *   no channel to hand Rust a Refresh result.
 * - `steamlib_resume`, `steamlib_update_needs_pics`, `steamlib_update_observe` and `steamlib_update_set_estimate`
 *   (90.2-26, the 90.1 deferred sweep): their TS shims were deleted in 90.1-26, and `gamelib-steaminstall` reaches each
 *   op on the owner in process (`install.rs`, `cancel_delete.rs`, `queue_head.rs`, `resume.rs`, `update.rs`).
 * - `steamlib_bridge_uninstalled` (95-21, G-95-3): 95-20 deleted its only TS caller (the shared-bottle uninstall branch's
 *   `markBridgeGameUninstalled`), so the channel retires; the crate op and the owner's `bridge_uninstalled` stay for the
 *   95.3 Rust bridge uninstall, which reaches them in process.
 * - `steamlib_bridge_installed` (95.2-16, 2026-12-09): the Rust bridge install op's `OwnerInstallLibrary` flips the entry
 *   in process, and `markBridgeGameInstalled` / `steamlibBridgeInstalled` (the last TS caller) are deleted, so the channel
 *   retires; the crate op and the owner's `bridge_installed` stay for that in-process caller.
 * - `steamlib_update_invalidate` (95.3-20, 2026-12-10): the bridge update's finish forgets the app's update state in process
 *   through `MaintenanceLibrary`, and the update shim (the last TS caller) was deleted with the TS bridge update, so the
 *   channel retires; the crate op and the owner's `update_invalidate` stay for that in-process caller.
 * - `steamlib_install_clear`, `steamlib_mac_arch` and `steamlib_uninstall_observe` (98.3-15, 2026-12-21): the shell's offers, library
 *   owner and orchestrator call them in process (`mac32_offers.rs`, `steam_reconcile.rs`, the bridge run), and the TypeScript that sent
 *   them is deleted, so the channels retire; the crate ops stay for those in-process callers.
 * - `steamlib_bridge_running` (97.3-17, 2026-12-15): its two TS shims lost their one caller with the TS launch head
 *   (97.3-16), so the channel retires; the crate op and the owner's `bridge_running` stay for the in-process caller.
 */
const RETIRED_OPS = [
  'steamlib_apply_refresh',
  'steamlib_bridge_installed',
  'steamlib_bridge_running',
  'steamlib_bridge_uninstalled',
  'steamlib_install_clear',
  'steamlib_mac_arch',
  'steamlib_resume',
  'steamlib_uninstall_observe',
  'steamlib_update_invalidate',
  'steamlib_update_needs_pics',
  'steamlib_update_observe',
  'steamlib_update_set_estimate'
]
const ROUTED_OPS = OPS.filter((op) => !RETIRED_OPS.includes(op))

describe('steamlib channel parity (plan 89-12)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing const', () => {
    // The sixteen channels of the plan, plus steamlib_update_needs_pics (89-10's handoff, for 89-19's batched PICS shim),
    // plus steamlib_bridge_running (90.2-07, ruling 5). 98.2-20: 18 -> 17, steamlib_reconcile deleted (no caller left).
    expect(OPS).toHaveLength(17)
    expect(RETIRED_OPS).toEqual([
      'steamlib_apply_refresh',
      'steamlib_bridge_installed',
      'steamlib_bridge_running',
      'steamlib_bridge_uninstalled',
      'steamlib_install_clear',
      'steamlib_mac_arch',
      'steamlib_resume',
      'steamlib_uninstall_observe',
      'steamlib_update_invalidate',
      'steamlib_update_needs_pics',
      'steamlib_update_observe',
      'steamlib_update_set_estimate'
    ])
    expect(() => extractOps('nothing here')).toThrow('OPS not found')
  })

  it('RUST_STEAMLIB_CHANNELS equals the crate OPS minus the retired op', () => {
    expect([...RUST_STEAMLIB_CHANNELS].sort()).toEqual([...ROUTED_OPS].sort())
    for (const op of RETIRED_OPS) expect(OPS).toContain(op)
  })

  it('every steamlib channel is on the rustInvoke allowlist', () => {
    for (const c of RUST_STEAMLIB_CHANNELS) {
      expect(RUST_INVOKE_CHANNELS as readonly string[]).toContain(c)
    }
  })

  it('a retired op is a crate op but on no rustInvoke allowlist (90.2-26)', () => {
    for (const op of RETIRED_OPS) {
      expect(OPS).toContain(op)
      expect(RUST_INVOKE_CHANNELS as readonly string[]).not.toContain(op)
    }
  })
})

describe('steamlib shell arms', () => {
  const shell = readTauriShellProductionSource()

  it('every routed op has exactly one router arm and one rpc handler, into the steamlib dispatch; a retired op has neither', () => {
    for (const op of RETIRED_OPS) {
      expect(shell).not.toContain(`RustInvokeChannel::${snakeToPascal(op)}`)
      expect(shell).not.toContain(`fn rpc_${op}(`)
    }
    for (const op of ROUTED_OPS) {
      const variant = `RustInvokeChannel::${snakeToPascal(op)}`
      const arm = new RegExp(
        `${variant}\\s*=>\\s*(\\{\\s*)?rpc_${op}\\(args\\)`,
        'g'
      )
      expect((shell.match(arm) ?? []).length).toBe(1)
      expect(
        (shell.match(new RegExp(`fn rpc_${op}\\(`, 'g')) ?? []).length
      ).toBe(1)
      expect(shell).toContain(
        `gamelib_steamlib::dispatch::dispatch("${op}", args)`
      )
    }
  })
})
