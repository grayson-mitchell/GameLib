/**
 * Phase 91 (plan 91-19, README section 3 item 5), extended by 91.1-12: the gamelib-legendary `OPS` (the ops with an app channel),
 * the `RUST_LEGENDARY_*` channel wire names, their zod argument tuples and the shell's `RustInvokeChannel::Legendary*` arms must not
 * drift. An op in `OPS` has all four; an op in `CLI_ONLY_OPS` has none of them until its own plan gives it a channel. Each
 * channel's timeout class (bounded or unbounded) is a recorded decision, compared both ways with the sidecar's
 * `UNBOUNDED_RUST_CHANNELS`, so a channel added without one fails. Static reads only, no spawn.
 *
 * Each extractor is proved able to fail: it throws on a source with nothing to find, and the comparison is proved to go red
 * when an arm is removed from an in-memory copy of the router.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionFile } from 'backend/testUtils/tauriShellSource'
import * as transport from '../../common/types/sidecarTransport'
import { rustInvokeArgs } from '../../common/types/ipc/rustInvoke'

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

/**
 * The snake-case names of the `RustInvokeChannel::Legendary*` arms that call `legendary_dispatch::rpc_<name>(args)`, on one line or
 * (when rustfmt wraps a long one) in a block.
 */
function extractArms(router: string): string[] {
  const arms = [
    ...router.matchAll(
      /RustInvokeChannel::(Legendary[A-Za-z0-9]*)\s*=>\s*\{?\s*legendary_dispatch::rpc_(\w+)\(args\)/g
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

/**
 * The recorded timeout decision of every legendary channel (91.1-12): `unbounded` is on the sidecar's `UNBOUNDED_RUST_CHANNELS`,
 * `bounded` is under the generic 60 s cap. A new `RUST_LEGENDARY_*` constant must be added here with the reason.
 *   - install and update run as long as their download (91-19).
 *   - logout waits on the login window and the network, and the TS it replaces had no timeout.
 *   - login runs legendary's own network exchange, which the TS it replaces did not bound either: a cut-off would report a failed
 *     sign-in for an account that then signs in.
 *   - probe is ended by the pass's 45 s bound-abort by its abort id, inside the cap.
 *   - is_logged_in is one file existence check.
 *   - library_snapshot reads the Rust library state in memory (91.1-17); the sidecar's boot pull also races it against its own 5 s bound.
 */
const TIMEOUT_CLASS: Readonly<Record<string, 'bounded' | 'unbounded'>> = {
  RUST_LEGENDARY_INSTALL: 'unbounded',
  RUST_LEGENDARY_IS_LOGGED_IN: 'bounded',
  RUST_LEGENDARY_LIBRARY_SNAPSHOT: 'bounded',
  RUST_LEGENDARY_LOGIN: 'unbounded',
  RUST_LEGENDARY_LOGOUT: 'unbounded',
  RUST_LEGENDARY_PROBE: 'bounded',
  RUST_LEGENDARY_UPDATE: 'unbounded'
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

  it('every OPS op has a wire constant, a zod tuple and a router arm; no CLI-only op has any of them', () => {
    const wires = [...WIRE.values()]
    const tupleChannels = Object.keys(rustInvokeArgs)
    for (const op of OPS) {
      expect({ op, wire: wires.includes(op) }).toEqual({ op, wire: true })
      expect({ op, tuple: tupleChannels.includes(op) }).toEqual({
        op,
        tuple: true
      })
      expect({ op, arm: ARMS.includes(op) }).toEqual({ op, arm: true })
    }
    for (const op of CLI_ONLY) {
      expect({ op, wire: wires.includes(op) }).toEqual({ op, wire: false })
      expect({ op, tuple: tupleChannels.includes(op) }).toEqual({
        op,
        tuple: false
      })
      expect({ op, arm: ARMS.includes(op) }).toEqual({ op, arm: false })
    }
  })

  it('every legendary channel is on the rustInvoke allowlist', () => {
    for (const wire of WIRE.values()) {
      expect(transport.RUST_INVOKE_CHANNELS as readonly string[]).toContain(
        wire
      )
    }
  })

  it('every legendary channel has a recorded timeout class, and the sidecar lists exactly the unbounded ones', () => {
    // Both ways: a constant with no recorded decision fails, and so does a decision for a constant that is gone.
    expect(Object.keys(TIMEOUT_CLASS).sort()).toEqual([...WIRE.keys()].sort())
    const unbounded = extractUnbounded(sidecarRpcTs).filter((constant) =>
      constant.startsWith('RUST_LEGENDARY_')
    )
    expect(unbounded.sort()).toEqual(
      Object.entries(TIMEOUT_CLASS)
        .filter(([, kind]) => kind === 'unbounded')
        .map(([constant]) => constant)
        .sort()
    )
  })

  it('the arm extractor reads a block-bodied arm (rustfmt wraps a long one) and the timeout comparison goes red for a new constant', () => {
    const wrapped =
      'RustInvokeChannel::LegendaryIsLoggedIn => {\n    legendary_dispatch::rpc_legendary_is_logged_in(args)\n}'
    expect(extractArms(wrapped)).toEqual(['legendary_is_logged_in'])
    // A channel constant added without a recorded decision is not in `TIMEOUT_CLASS`.
    expect(Object.keys(TIMEOUT_CLASS).sort()).not.toEqual(
      [...WIRE.keys(), 'RUST_LEGENDARY_NEW'].sort()
    )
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
