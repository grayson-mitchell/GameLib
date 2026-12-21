/**
 * Phase 80 (plan 18): the gamelib-steampoll OPS, the RUST_STEAMPOLL_* channel constants, the TS
 * STEAMPOLL_OPS mirror and the shell handlers must not drift. Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'
import {
  RUST_INVOKE_CHANNELS,
  RUST_STEAMPOLL_CHANNELS
} from '../../common/types/sidecarTransport'
import { STEAMPOLL_OPS } from '../storeManagers/steam/pollRust/steamPollTypes'

const ROOT = join(__dirname, '..', '..', '..')
const dispatchRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-steampoll/src/dispatch.rs'),
  'utf8'
)

function extractOps(source: string): string[] {
  const m = /pub const OPS:[^=]*=\s*&\[([^\]]*)\]/.exec(source)
  if (!m) throw new Error('OPS not found')
  return [...defined(m[1], 'OPS body').matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], 'OPS entry')
  )
}

const OPS = extractOps(dispatchRs)

/** The crate ops with no `rustInvoke` channel, by design: no constant, no zod tuple, no router arm, no rpc handler. */
const IN_PROCESS_ONLY_OPS: Readonly<Record<string, string>> = {
  steampoll_next_notice_seq:
    '98.2-11: the bridge uninstall was its only TypeScript sender; `steambridge_dispatch.rs` calls the op in process',
  steampoll_mac_arch_verdict:
    '98.3-15: the TS 32-bit recovery was its only sender; `steam_reconcile.rs` calls the Mach-O verdict in process',
  steampoll_acf_enumerate_copies:
    '98.3-16: `library/acfState.ts` was its only sender; the bridge remove-all op and the uninstall crates call it in process',
  steampoll_acf_find_other_manifests:
    '98.3-16: `library/acfState.ts` was its only sender; the uninstall crates call it in process',
  steampoll_acf_read_state:
    '98.3-16: `library/acfState.ts` was its only sender; `bridge_orchestrator.rs` and the crates read it in process',
  steampoll_acf_remove_copy:
    '98.3-16: `library/acfState.ts` was its only sender; the uninstall and remove-all crates call it in process',
  steampoll_acf_read_update_from_dir:
    '98.3-16: `library/acfUpdateState.ts` `readAcfUpdateFieldsFromDir` was its only sender and its only caller was deleted with `acfState.ts`; the crate keeps the op',
  steampoll_acf_scan_downloading:
    '98.3-16: `library/acfState.ts` was its only sender; the crates call it in process'
}
const WIRE_OPS = OPS.filter((op) => !(op in IN_PROCESS_ONLY_OPS))

describe('steampoll channel parity (plan 80-18)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing const', () => {
    expect(OPS).toHaveLength(28)
    expect(() => extractOps('nothing here')).toThrow('OPS not found')
  })

  it('RUST_STEAMPOLL_CHANNELS and STEAMPOLL_OPS equal the crate OPS', () => {
    expect([...RUST_STEAMPOLL_CHANNELS].sort()).toEqual([...WIRE_OPS].sort())
    expect([...STEAMPOLL_OPS].sort()).toEqual([...OPS].sort())
  })

  it('every in-process-only entry is a crate op with no channel, so the table cannot go stale', () => {
    for (const op of Object.keys(IN_PROCESS_ONLY_OPS)) {
      expect(OPS).toContain(op)
      expect(RUST_INVOKE_CHANNELS as readonly string[]).not.toContain(op)
      expect(dispatchRs).toContain(`"${op}"`)
    }
  })

  it('every steampoll channel is on the rustInvoke allowlist', () => {
    for (const c of RUST_STEAMPOLL_CHANNELS) {
      expect(RUST_INVOKE_CHANNELS as readonly string[]).toContain(c)
    }
  })
})

describe('steampoll shell handlers', () => {
  const shell = readTauriShellProductionSource()

  // Phase 98.5 deleted the rustInvoke router and the wrappers only it called. A wrapper that is left has
  // a native caller and still passes straight to the crate op of its own name.
  it('every rpc handler left is a crate op, into the gamelib-steampoll dispatch', () => {
    const handlers = [...shell.matchAll(/fn rpc_(steampoll_\w+)\(/g)].map((m) =>
      defined(m[1], 'steampoll handler name')
    )
    expect(handlers.length).toBeGreaterThan(0)
    expect(new Set(handlers).size).toBe(handlers.length)
    for (const op of handlers) {
      expect(OPS).toContain(op)
      expect(shell).toContain(`gamelib_steampoll::dispatch("${op}", args)`)
    }
  })
})
