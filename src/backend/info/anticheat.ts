import { RUST_INFO_ANTICHEAT_INFO } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/**
 * Anti-cheat data lives in Rust (Phase 86, `gamelib-info` `anticheat`): the AreWeAntiCheatYet file check, its download and the
 * per-game lookup are all there. The data check and the download after the boot's release fetch are the shell's boot job since
 * 98.4-11 (`boot_native.rs`), so `gameAnticheatInfo`, the launch-time lookup, is the only TS path to it that is left. Its body is
 * one typed call (D-06); the shim schedule in `infoShimSchedule.test.ts` pins that and the phase that deletes it. It resolves
 * `unknown`, because the transport is untyped: the caller states the shape it reads (`AntiCheatInfo | null`).
 */

/** The matching entry, or null when there is none or the data file is unreadable. */
export async function gameAnticheatInfo(
  deps: RustInvokeDeps,
  appNamespace: string | undefined
): Promise<unknown> {
  return deps.requestRustInvoke(RUST_INFO_ANTICHEAT_INFO, [{ appNamespace }])
}
