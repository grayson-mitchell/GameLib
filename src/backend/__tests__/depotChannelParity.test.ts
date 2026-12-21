/**
 * Phase 73 (D-03), amended by Phase 90.1 (SC2, 90.1-27, 2026-12-04): the gamelib-depot OPS and the
 * shell's rustInvoke surface. The crate still has all four ops (the CLI and gamelib-steaminstall's
 * in-process host use them); none of them is a rustInvoke channel any more. Each is retired from the
 * transport: no constant, no zod schema, no allowlist entry, no generated contract name and no shell
 * arm or handler, so no depot job (and no depot key in its job JSON) crosses the sidecar boundary.
 * The retirement is proven from the generated contract as well as the hand-written lists (90 P-11
 * lesson). Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'
import * as sidecarTransport from '../../common/types/sidecarTransport'
import { RUST_INVOKE_CHANNELS } from '../../common/types/sidecarTransport'
import { rustInvokeArgs } from '../../common/types/ipc/rustInvoke'
import { sidecarInternalCallers } from '../../common/types/ipc/sidecarInternal'

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-depot/src/lib.rs'),
  'utf8'
)
const contractRs = readFileSync(
  join(ROOT, 'src-tauri/src/ipc_contract.rs'),
  'utf8'
)
const shellSource = readTauriShellProductionSource()

function extractConst(source: string, name: string): string[] {
  const m = new RegExp(`pub const ${name}:[^=]*=\\s*&\\[([^\\]]*)\\]`).exec(
    source
  )
  if (!m) throw new Error(`${name} not found`)
  return [...defined(m[1], `${name} body`).matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], `${name} entry`)
  )
}

const OPS = extractConst(libRs, 'OPS')

/** The depot ops that stay rustInvoke channels. None since 90.1-27. */
const KEPT_OPS: readonly string[] = []
const RETIRED_OPS = OPS.filter((op) => !KEPT_OPS.includes(op))

function snakeToPascal(s: string): string {
  return s
    .split('_')
    .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
    .join('')
}

function constantName(op: string): string {
  return `RUST_${op.toUpperCase()}`
}

describe('depot channel parity (D-03, SC2)', () => {
  it('anti-vacuity: OPS extraction found the four ops, all retired, and the extractor rejects a missing name', () => {
    expect([...OPS].sort()).toEqual([
      'depot_finalize',
      'depot_job_cancel',
      'depot_job_run',
      'depot_manifest_summary'
    ])
    expect(RETIRED_OPS).toHaveLength(4)
    expect(() => extractConst(libRs, 'NO_SUCH_CONST')).toThrow('not found')
  })

  it('no retired op has a transport constant, a channel group or an allowlist entry', () => {
    const exported = Object.keys(sidecarTransport)
    for (const op of RETIRED_OPS) {
      expect(exported).not.toContain(constantName(op))
      expect(RUST_INVOKE_CHANNELS as readonly string[]).not.toContain(op)
    }
    expect(exported).not.toContain('RUST_DEPOT_CHANNELS')
    // The positive control: a kept neighbour IS found by the same reads (96.4-06: the pin resolver's own channel retired, so
    // the kept steamlaunch play stood in; 98.3-15 retired the steaminstall hand-off that stood in before; 98.4-12 retired the
    // last `steamlaunch_*` channel, so the kept download queue's enqueue stands in).
    expect(exported).toContain('RUST_DOWNLOADS_ENQUEUE')
    expect(RUST_INVOKE_CHANNELS as readonly string[]).toContain(
      'downloads_enqueue'
    )
  })

  it('no retired op has a zod schema', () => {
    const keys = Object.keys(rustInvokeArgs)
    for (const op of RETIRED_OPS) expect(keys).not.toContain(op)
    expect(keys).toContain('downloads_enqueue')
  })

  it('the generated contract names no retired op (90 P-11: proven from the contract)', () => {
    for (const op of RETIRED_OPS) {
      expect(contractRs).not.toContain(`"${op}"`)
      expect(contractRs).not.toContain(
        `RustInvokeChannel::${snakeToPascal(op)}`
      )
      expect(contractRs).not.toContain(`${snakeToPascal(op)}Args`)
    }
    // Positive control over the same file: the kept neighbour is in it.
    expect(contractRs).toContain('"downloads_enqueue"')
  })

  it('no retired op has a shell arm or an rpc handler, and the shell has no depot job host', () => {
    for (const op of RETIRED_OPS) {
      const arm = new RegExp(
        `^ {8}RustInvokeChannel::${snakeToPascal(op)} =>`,
        'gm'
      )
      expect(shellSource.match(arm) ?? []).toHaveLength(0)
      expect(shellSource).not.toContain(`fn rpc_${op}(`)
    }
    expect(shellSource).not.toMatch(/gamelib_depot::dispatch\(/)
    expect(shellSource).not.toMatch(/\bShellJobHost\b/)
    // The kept arm, through the same reader.
    expect(
      shellSource.match(
        /^ {8}RustInvokeChannel::DownloadsEnqueue => downloads_dispatch::rpc_downloads_enqueue\(args\),$/gm
      ) ?? []
    ).toHaveLength(1)
  })

  // 2026-12-04 (90.1-26): the Node half of the depot callback round trip is deleted
  // (depotHostRegistration.ts and its three schemas); 90.1-27 deleted the shell half with ShellJobHost.
  it('the shell-caller depot channels are gone from sidecarInternal and from the shell', () => {
    for (const c of [
      'depotCdnToken',
      'depotManifestRequestCode',
      'depotJobEvent'
    ]) {
      expect(Object.keys(sidecarInternalCallers)).not.toContain(c)
      expect(shellSource).not.toContain(`"${c}"`)
    }
  })
})
