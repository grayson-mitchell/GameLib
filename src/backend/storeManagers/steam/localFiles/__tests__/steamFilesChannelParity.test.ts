/**
 * Phase 75 plan 12 (P75-F): one implementation, two front ends. The rustInvoke steamfiles
 * channels and the gamelib-steamfiles library ops must not drift. Phase 98.5 deleted the shell arms.
 * Static reads only, no spawn.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import {
  RUST_INVOKE_CHANNELS,
  RUST_STEAMFILES_CHANNELS
} from '../../../../../common/types/sidecarTransport'

const ROOT = join(__dirname, '..', '..', '..', '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-steamfiles/src/lib.rs'),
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

const OPS = extractConst(libRs, 'OPS')
const CLI_ONLY = extractConst(libRs, 'CLI_ONLY_OPS')
// 96.4-06: ops whose rustInvoke channel was retired because no TS sender was left; the op stays in OPS for Rust's own
// in-process callers (the same shape as the steambridge and steaminstall ops-equality tests).
const RETIRED_CHANNEL_OPS = ['steamfiles_read_loginusers_offline_mode']

describe('steamfiles channel parity (P75-F)', () => {
  it('anti-vacuity: OPS extraction found the ops', () => {
    expect(OPS.length).toBeGreaterThanOrEqual(10)
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(1)
  })

  it('channels equal OPS minus CLI_ONLY_OPS minus the retired-channel ops', () => {
    const expected = OPS.filter(
      (o) => !CLI_ONLY.includes(o) && !RETIRED_CHANNEL_OPS.includes(o)
    ).sort()
    expect([...RUST_STEAMFILES_CHANNELS].sort()).toEqual(expected)
  })

  it('a retired-channel op stays a crate op and has no channel', () => {
    for (const op of RETIRED_CHANNEL_OPS) {
      expect(OPS).toContain(op)
      expect((RUST_STEAMFILES_CHANNELS as readonly string[]).includes(op)).toBe(
        false
      )
    }
  })

  it('every steamfiles channel is allow-listed in RUST_INVOKE_CHANNELS', () => {
    const all = new Set<string>(RUST_INVOKE_CHANNELS)
    for (const c of RUST_STEAMFILES_CHANNELS) expect(all.has(c)).toBe(true)
  })

  it('no steamfiles channel is unbounded', () => {
    const rpc = readFileSync(
      join(ROOT, 'src/backend/sidecar/sidecarRpc.ts'),
      'utf8'
    )
    expect(rpc).not.toContain('steamfiles')
  })
})
