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
import {
  RUST_INVOKE_CHANNELS,
  RUST_STEAMCM_CHANNELS
} from '../../common/types/sidecarTransport'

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

/** The ops that stay rustInvoke channels: a lease release and the lease-bound and anonymous reads (90-19). */
const KEPT_OPS = [
  'steamcm_content_servers',
  'steamcm_depot_key',
  'steamcm_manifest_request_code',
  'steamcm_product_info',
  'steamcm_session_release',
  'steamcm_store_appdetails',
  'steamcm_store_enrich'
]
const RETIRED_OPS = OPS.filter((op) => !KEPT_OPS.includes(op))

describe('steamcm channel parity (CF-01, P-11)', () => {
  it('anti-vacuity: extraction found the ops and the extractor rejects a missing name', () => {
    expect(CLI_ONLY).toEqual(['steamcm_capture_anon_pics'])
    expect(OPS).toHaveLength(28)
    // 97.3-17: 20 -> 21, steamcm_anon_product_info lost its last TS sender and its channel.
    expect(RETIRED_OPS).toHaveLength(21)
    expect(() => extractConst(libRs, 'NO_SUCH_CONST')).toThrow('not found')
  })

  it('RUST_STEAMCM_CHANNELS is exactly the seven kept ops, all of them crate ops', () => {
    expect([...RUST_STEAMCM_CHANNELS].sort()).toEqual([...KEPT_OPS].sort())
    expect(RUST_STEAMCM_CHANNELS).toHaveLength(7)
    for (const c of RUST_STEAMCM_CHANNELS) expect(OPS).toContain(c)
  })

  it('every steamcm channel is on the rustInvoke allowlist, and no retired op is', () => {
    for (const c of RUST_STEAMCM_CHANNELS) {
      expect(RUST_INVOKE_CHANNELS as readonly string[]).toContain(c)
    }
    for (const op of RETIRED_OPS) {
      expect(RUST_INVOKE_CHANNELS as readonly string[]).not.toContain(op)
    }
  })
})

describe('steamcm shell arms', () => {
  it('every kept op has exactly one shell arm and no retired op has one', () => {
    const shellSource = readTauriShellProductionSource()
    const armFor = (op: string): RegExp =>
      new RegExp(`^ {8}RustInvokeChannel::${snakeToPascal(op)} =>`, 'gm')
    for (const op of KEPT_OPS) {
      expect(shellSource.match(armFor(op)) ?? []).toHaveLength(1)
    }
    for (const op of RETIRED_OPS) {
      expect(shellSource.match(armFor(op)) ?? []).toHaveLength(0)
    }
  })
})
