/**
 * Phase 91 (plan 91-19, README section 3 item 5): the gamelib-legendary `OPS` (the ops with an app channel), the
 * `RUST_LEGENDARY_*` channel wire names and the shell's `RustInvokeChannel::Legendary*` arms must not drift. Every other
 * legendary op stays in `CLI_ONLY_OPS` until 91.1 gives it a native channel (D-22), so none of them has a wire name or an
 * arm. Static reads only, no spawn.
 *
 * Each extractor is proved able to fail: it throws on a source with nothing to find, and the comparison is proved to go red
 * when an arm is removed from an in-memory copy of the router.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionFile } from 'backend/testUtils/tauriShellSource'
import * as transport from '../../common/types/sidecarTransport'

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-legendary/src/lib.rs'),
  'utf8'
)
const routerRs = readTauriShellProductionFile('rust_dispatch.rs')
const sidecarRpcTs = readFileSync(
  join(ROOT, 'src/backend/sidecar/sidecarRpc.ts'),
  'utf8'
)

/** `//` comments cut line by line (the arrays hold no string with `//` in it). */
function stripLineComments(source: string): string {
  return source
    .split('\n')
    .map((line) => line.replace(/\/\/.*$/, ''))
    .join('\n')
}

/** The string entries of `pub const <name>: &[&str] = &[...]`, comments cut. */
function extractConst(source: string, name: string): string[] {
  const m = new RegExp(`pub const ${name}:[^=]*=\\s*&\\[([^\\]]*)\\]`).exec(
    stripLineComments(source)
  )
  if (!m) throw new Error(`${name} not found`)
  return [...defined(m[1], `${name} body`).matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], `${name} entry`)
  )
}

/** Every `RUST_LEGENDARY_*` constant of a module namespace: constant name to wire name. */
function extractWireNames(ns: Record<string, unknown>): Map<string, string> {
  const found = new Map<string, string>()
  for (const [constant, value] of Object.entries(ns)) {
    if (constant.startsWith('RUST_LEGENDARY_') && typeof value === 'string') {
      found.set(constant, value)
    }
  }
  if (found.size === 0) throw new Error('no RUST_LEGENDARY_ constant found')
  return found
}

function pascalToSnake(name: string): string {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase()
}

/** The snake-case names of the `RustInvokeChannel::Legendary*` arms that call `legendary_dispatch::rpc_<name>(args)`. */
function extractArms(router: string): string[] {
  const arms = [
    ...router.matchAll(
      /RustInvokeChannel::(Legendary[A-Za-z0-9]*)\s*=>\s*legendary_dispatch::rpc_(\w+)\(args\)/g
    )
  ].map((m) => {
    const arm = pascalToSnake(defined(m[1], 'arm variant'))
    // The arm, the generated variant and the handler share one name.
    expect(defined(m[2], 'handler name')).toBe(arm)
    return arm
  })
  if (arms.length === 0) throw new Error('no Legendary arm found')
  return arms
}

/** Every `Legendary*` variant the router mentions, whatever its right-hand side (an arm that does not call the handler is drift too). */
function extractLegendaryVariants(router: string): string[] {
  return [
    ...router.matchAll(/RustInvokeChannel::(Legendary[A-Za-z0-9]*)\s*=>/g)
  ]
    .map((m) => pascalToSnake(defined(m[1], 'variant')))
    .sort()
}

/** The constant names listed in the sidecar's `UNBOUNDED_RUST_CHANNELS` array. */
function extractUnbounded(source: string): string[] {
  const m =
    /const UNBOUNDED_RUST_CHANNELS: readonly string\[\] = \[([^\]]*)\]/.exec(
      source
    )
  if (!m) throw new Error('UNBOUNDED_RUST_CHANNELS not found')
  return [...defined(m[1], 'unbounded body').matchAll(/RUST_[A-Z0-9_]+/g)].map(
    (x) => x[0]
  )
}

const OPS = extractConst(libRs, 'OPS')
const CLI_ONLY = extractConst(libRs, 'CLI_ONLY_OPS')
const WIRE = extractWireNames(transport)
const ARMS = extractArms(routerRs)

describe('legendary channel parity (91-19, D-12)', () => {
  it('anti-vacuity: each extractor found the known names and throws on a source with none', () => {
    expect(OPS).toEqual(
      expect.arrayContaining(['legendary_install', 'legendary_update'])
    )
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(1)
    expect([...WIRE.values()]).toEqual(
      expect.arrayContaining(['legendary_install', 'legendary_update'])
    )
    expect(ARMS).toEqual(
      expect.arrayContaining(['legendary_install', 'legendary_update'])
    )
    expect(() => extractConst('nothing here', 'OPS')).toThrow('OPS not found')
    expect(() => extractWireNames({ RUST_OTHER: 'x' })).toThrow(
      'no RUST_LEGENDARY_ constant found'
    )
    expect(() => extractArms('nothing here')).toThrow('no Legendary arm found')
    expect(() => extractUnbounded('nothing here')).toThrow(
      'UNBOUNDED_RUST_CHANNELS not found'
    )
  })

  it('the extractor cuts comments, so a name in a comment is not an op', () => {
    const source =
      'pub const OPS: &[&str] = &[\n    // "legendary_ghost",\n    "legendary_real",\n];'
    expect(extractConst(source, 'OPS')).toEqual(['legendary_real'])
  })

  it('OPS and CLI_ONLY_OPS are sorted and disjoint', () => {
    expect([...OPS]).toEqual([...OPS].sort())
    expect([...CLI_ONLY]).toEqual([...CLI_ONLY].sort())
    expect(OPS.filter((op) => CLI_ONLY.includes(op))).toEqual([])
  })

  it('OPS equals the RUST_LEGENDARY_* wire names equals the router arms', () => {
    expect([...WIRE.values()].sort()).toEqual([...OPS].sort())
    expect([...ARMS].sort()).toEqual([...OPS].sort())
  })

  it('every Legendary variant of the router is an arm that calls its handler (no native or stray arm)', () => {
    expect(extractLegendaryVariants(routerRs)).toEqual([...ARMS].sort())
  })

  it('no CLI-only op has a wire name or an arm until 91.1 (D-22)', () => {
    for (const op of CLI_ONLY) {
      expect([...WIRE.values()]).not.toContain(op)
      expect(ARMS).not.toContain(op)
    }
  })

  it('every legendary channel is on the rustInvoke allowlist and, being as long as its download, unbounded', () => {
    const unbounded = extractUnbounded(sidecarRpcTs)
    for (const [constant, wire] of WIRE) {
      expect(transport.RUST_INVOKE_CHANNELS as readonly string[]).toContain(
        wire
      )
      expect(unbounded).toContain(constant)
    }
  })

  it('removing an arm from a copy of the router makes the comparison go red', () => {
    const without = routerRs
      .split('\n')
      .filter((line) => !line.includes('RustInvokeChannel::LegendaryUpdate'))
      .join('\n')
    expect([...extractArms(without)].sort()).not.toEqual([...OPS].sort())
    // An arm that no longer calls its handler is not counted as one.
    const hollow = routerRs.replace(
      /RustInvokeChannel::LegendaryInstall\s*=>\s*legendary_dispatch::rpc_legendary_install\(args\)/,
      'RustInvokeChannel::LegendaryInstall => Ok(Value::Null)'
    )
    expect(hollow).not.toEqual(routerRs)
    expect([...extractArms(hollow)].sort()).not.toEqual([...OPS].sort())
    expect(extractLegendaryVariants(hollow)).not.toEqual(
      [...extractArms(hollow)].sort()
    )
  })
})
