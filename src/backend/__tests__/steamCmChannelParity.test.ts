/**
 * Phase 79 (CF-01), amended by Phase 90 (P-11, 90-19): the gamelib-steamcm OPS (minus the CLI-only ops), the
 * RUST_STEAMCM_* channel constants and the shell match arms must not drift. The crate still has all 28 ops (the CLI and
 * the in-process callers use them); only the eight lease-release, lease-bound read and store ops are rustInvoke channels.
 * Every other op is retired from the transport: no constant, no schema and no shell arm, so no channel lets TypeScript
 * carry a Steam refresh token or a session decision. Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionSource } from 'backend/testUtils/tauriShellSource'
import * as transport from '../../common/types/sidecarTransport'

const { RUST_INVOKE_CHANNELS } = transport

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-steamcm/src/lib.rs'),
  'utf8'
)

function extractConst(source: string, name: string): string[] {
  const m = new RegExp(`pub const ${name}:[^=]*=\\s*&\\[([^\\]]*)\\]`).exec(
    source
  )
  if (!m) throw new Error(`${name} not found`)
  return [...defined(m[1], `${name} body`).matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], `${name} entry`)
  )
}

const CLI_ONLY = extractConst(libRs, 'CLI_ONLY_OPS')
const OPS = extractConst(libRs, 'OPS').filter((op) => !CLI_ONLY.includes(op))

function snakeToPascal(s: string): string {
  return s
    .split('_')
    .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
    .join('')
}

/**
 * 98.3-15 (2026-12-21): no steamcm op is a rustInvoke channel any more. The seven that stayed (the lease release, the lease-bound
 * reads and the store reads) lost their last TypeScript sender with the session lease (98.3-14); the crate keeps every op for the
 * shell's in-process callers and the CLI.
 */
const RETIRED_OPS = OPS

describe('steamcm channel parity (CF-01, P-11)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing name', () => {
    expect(CLI_ONLY).toEqual(['steamcm_capture_anon_pics'])
    expect(OPS).toHaveLength(28)
    expect(RETIRED_OPS).toHaveLength(28)
    expect(() => extractConst(libRs, 'NO_SUCH_CONST')).toThrow('not found')
  })

  it('no steamcm op is on the rustInvoke allowlist and the transport exports no RUST_STEAMCM_ constant', () => {
    for (const op of RETIRED_OPS) {
      expect(RUST_INVOKE_CHANNELS as readonly string[]).not.toContain(op)
    }
    expect(
      Object.keys(transport).filter((name) => name.startsWith('RUST_STEAMCM_'))
    ).toEqual([])
  })
})

describe('steamcm shell arms', () => {
  it('no op has a shell arm', () => {
    const shellSource = readTauriShellProductionSource()
    const armFor = (op: string): RegExp =>
      new RegExp(`^ {8}RustInvokeChannel::${snakeToPascal(op)} =>`, 'gm')
    for (const op of RETIRED_OPS) {
      expect(shellSource.match(armFor(op)) ?? []).toHaveLength(0)
    }
  })
})
