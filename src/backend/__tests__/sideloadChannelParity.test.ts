/**
 * Phase 92.3 (plan 92.3-06, D-20, D-21), the sideload twin of `nileChannelParity.test.ts`: the gamelib-sideload `ops` (the ops with an
 * app channel, read from `ops()` in the crate's `lib.rs`), the `RUST_SIDELOAD_*` channel wire names, their zod argument tuples and the
 * shell's `RustInvokeChannel::Sideload*` arms must not drift, in both directions:
 *   - every `RUST_SIDELOAD_*` constant has a zod tuple and a router arm that dispatches its own op, and its op is in the crate's `ops`;
 *   - every op in the crate's `ops` has a constant, unless `NATIVE_ONLY_OPS` names it (an op whose channel is native, not `rustInvoke`);
 *   - an op still in `CLI_ONLY_OPS` has none of the four.
 * Each channel's timeout class (bounded or unbounded) is a recorded decision, compared both ways with the sidecar's
 * `UNBOUNDED_RUST_CHANNELS`, so a channel added without one fails. Static reads only, no spawn.
 *
 * 92.3-06 gave the two ops the 92.3 sideload router calls over `rustInvoke` (`sideload_stop`, `sideload_uninstall`) a channel each.
 * 98.2-11 retired the uninstall's and 98.3-15 the stop's (Stop is the native `kill` channel, run in process by `game_control_native`),
 * so no `rustInvoke` sideload channel is left: the real reads below allow none (`allowNone`), and the extractors are still proved on
 * fixtures that carry channels.
 * `sideload_game_info` and `sideload_list_of_games` stay CLI-only by design (Decision F: the router reads the read-only
 * `sideloadedStore` view); `sideload_add_new_app` is a native-only op (92.3-11: the `addNewApp` send).
 *
 * An arm counts only when its right-hand side dispatches the arm's own op: the shared `sideload_dispatch::rpc_sideload_op("<op>", args)`
 * whose string literal equals the arm's snake name and is in `ops`. Registration alone is not wiring.
 *
 * Every extractor is proved able to fail: it throws on a source with nothing to find, the counts have floors, and each rule has a
 * planted-violation self-test that goes red on an in-memory copy.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { z } from 'zod'
import { defined } from 'backend/testUtils/indexed'
import { readTauriShellProductionFile } from 'backend/testUtils/tauriShellSource'
import * as transport from '../../common/types/sidecarTransport'
import { rustInvokeArgs } from '../../common/types/ipc/rustInvoke'

const ROOT = join(__dirname, '..', '..', '..')
const crateLibRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-sideload/src/lib.rs'),
  'utf8'
)
const routerRs = readTauriShellProductionFile('rust_dispatch.rs')
const sidecarRpcTs = readFileSync(
  join(ROOT, 'src/backend/sidecar/sidecarRpc.ts'),
  'utf8'
)

/** `//` comments cut line by line (the op tables hold no string with `//` in it). */
function stripLineComments(source: string): string {
  return source
    .split('\n')
    .map((line) => line.replace(/\/\/.*$/, ''))
    .join('\n')
}

/** The quoted entries of a bracketed list, in order. */
function quoted(body: string): string[] {
  return [...body.matchAll(/"([^"]+)"/g)].map((x) => defined(x[1], 'entry'))
}

/** The entries of `pub fn ops()`'s `vec![...]`, comments cut. Throws when the source has none. */
function extractOps(source: string): string[] {
  const m = /pub fn ops\(\)[^{]*\{\s*vec!\[([^\]]*)\]/.exec(
    stripLineComments(source)
  )
  if (!m) throw new Error('ops not found')
  return quoted(defined(m[1], 'ops body'))
}

/** The entries of `CLI_ONLY_OPS`, comments cut. Throws when the source has none. */
function extractCliOnly(source: string): string[] {
  const m = /pub const CLI_ONLY_OPS: &\[&str\] = &\[([^\]]*)\]/.exec(
    stripLineComments(source)
  )
  if (!m) throw new Error('CLI_ONLY_OPS not found')
  return quoted(defined(m[1], 'cli body'))
}

/** Every `RUST_SIDELOAD_*` constant of a module namespace: constant name to wire name. */
function extractWireNames(
  ns: Record<string, unknown>,
  allowNone = false
): Map<string, string> {
  const found = new Map<string, string>()
  for (const [constant, value] of Object.entries(ns)) {
    if (constant.startsWith('RUST_SIDELOAD_') && typeof value === 'string') {
      found.set(constant, value)
    }
  }
  if (found.size === 0 && !allowNone) {
    throw new Error('no RUST_SIDELOAD_ constant found')
  }
  return found
}

function pascalToSnake(name: string): string {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase()
}

/**
 * The snake-case names of the `RustInvokeChannel::Sideload*` arms whose right-hand side dispatches the arm's own op, on one line or
 * (when rustfmt wraps a long one) in a block: `sideload_dispatch::rpc_sideload_op("<op>", args)` whose literal equals the arm's name
 * and is one of `ops`. Any other right-hand side is not counted, so the comparison with `ops` goes red.
 */
function extractArms(
  router: string,
  ops: readonly string[],
  allowNone = false
): string[] {
  const arms: string[] = []
  for (const m of router.matchAll(
    /RustInvokeChannel::(Sideload[A-Za-z0-9]*)\s*=>\s*\{?\s*sideload_dispatch::rpc_sideload_op\(\s*"(\w+)"\s*,\s*args\s*,?\s*\)/g
  )) {
    const arm = pascalToSnake(defined(m[1], 'arm variant'))
    if (m[2] === arm && ops.includes(arm)) arms.push(arm)
  }
  if (arms.length === 0 && !allowNone) throw new Error('no Sideload arm found')
  return arms
}

/** Every `Sideload*` variant the router mentions, whatever its right-hand side (an arm that does not call the handler is drift too). */
function extractSideloadVariants(router: string): string[] {
  return [...router.matchAll(/RustInvokeChannel::(Sideload[A-Za-z0-9]*)\s*=>/g)]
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

/** The ops whose app channel is native (not `rustInvoke`), with the plan that gives each one: no constant, tuple or arm, by design. */
const NATIVE_ONLY_OPS: Readonly<Record<string, string>> = {
  sideload_add_new_app: '92.3-11: addNewApp, a native `sideload` send',
  sideload_stop:
    '98.3-15: Stop is the native `kill` channel, run in process by `game_control_native`, and its `rustInvoke` channel is retired',
  sideload_uninstall:
    '98.2-11: uninstall is native; `uninstall_native.rs` calls the op in process and its `rustInvoke` channel is retired'
}

/**
 * Ops that stay in `CLI_ONLY_OPS` by design, with no channel (92.3-06, Decision F): the router reads the read-only `sideloadedStore`
 * view for `sideload_game_info` and `sideload_list_of_games`. The parity rules hold for them as for any CLI-only op: no constant,
 * tuple or arm.
 */
const CLI_ONLY_BY_DESIGN: Readonly<Record<string, string>> = {
  sideload_game_info:
    'router reads the read-only sideloadedStore view, Decision F',
  sideload_list_of_games:
    'router reads the read-only sideloadedStore view, Decision F'
}

/**
 * The recorded timeout decision of every sideload channel (92.3-06): `unbounded` is on the sidecar's `UNBOUNDED_RUST_CHANNELS`,
 * `bounded` is under the generic 60 s cap. A new `RUST_SIDELOAD_*` constant must be added here with the reason.
 *   - stop: the tracked kill and the wineserver stop, each best effort and each with its own bound.
 */
const TIMEOUT_CLASS: Readonly<Record<string, 'bounded' | 'unbounded'>> = {}

/** What the four-way comparison finds wrong, as readable lines: empty when the crate, the wire, the tuples and the arms agree. */
function parityProblems(input: {
  ops: readonly string[]
  cliOnly: readonly string[]
  wire: ReadonlyMap<string, string>
  tuples: readonly string[]
  arms: readonly string[]
  nativeOnly: Readonly<Record<string, string>>
}): string[] {
  const problems: string[] = []
  const wires = [...input.wire.values()]
  for (const op of input.ops) {
    if (op in input.nativeOnly) {
      for (const [what, has] of [
        ['a wire constant', wires.includes(op)],
        ['a zod tuple', input.tuples.includes(op)],
        ['a router arm', input.arms.includes(op)]
      ] as const) {
        if (has) problems.push(`${op} is native-only but has ${what}`)
      }
      continue
    }
    if (!wires.includes(op)) {
      problems.push(`${op} has no RUST_SIDELOAD_ constant`)
    }
    if (!input.tuples.includes(op)) problems.push(`${op} has no zod tuple`)
    if (!input.arms.includes(op)) problems.push(`${op} has no router arm`)
  }
  for (const [constant, op] of input.wire) {
    if (!input.ops.includes(op)) {
      problems.push(`${constant} (${op}) is not in the crate's ops`)
    }
    if (!input.tuples.includes(op)) {
      problems.push(`${constant} has no zod tuple`)
    }
    if (!input.arms.includes(op)) problems.push(`${constant} has no router arm`)
  }
  for (const op of input.arms) {
    if (!input.ops.includes(op)) {
      problems.push(`the router arm ${op} is not in the crate's ops`)
    }
  }
  for (const op of Object.keys(input.nativeOnly)) {
    if (!input.ops.includes(op)) {
      problems.push(
        `NATIVE_ONLY_OPS names ${op}, which is not in the crate's ops`
      )
    }
  }
  for (const op of input.cliOnly) {
    for (const [what, has] of [
      ['a wire constant', wires.includes(op)],
      ['a zod tuple', input.tuples.includes(op)],
      ['a router arm', input.arms.includes(op)]
    ] as const) {
      if (has) problems.push(`${op} is CLI-only but has ${what}`)
    }
  }
  return problems
}

/** Every property name of a JSON Schema node, at any depth. */
function propertyNames(node: unknown): string[] {
  if (Array.isArray(node)) return node.flatMap(propertyNames)
  if (typeof node !== 'object' || node === null) return []
  const record = node as Record<string, unknown>
  const own =
    typeof record.properties === 'object' && record.properties !== null
      ? Object.keys(record.properties)
      : []
  return [...own, ...Object.values(record).flatMap(propertyNames)]
}

/**
 * The members a sideload tuple must not name (92.3-06, T-92.3-16): a runner host, prepare host or tools host (the shell builds them from
 * its own facts, never the sidecar's: T-88.1-14, T-88.1-26), an environment, and a path or executable to remove (the guarded removal
 * is built from the stored library entry, never from a path the sidecar sent). Read from the generated JSON Schema of the real tuple.
 */
function forbiddenMembers(tuple: z.ZodType): string[] {
  const names = propertyNames(z.toJSONSchema(tuple, { io: 'input' }))
  const banned = [
    'host',
    'runnerHost',
    'prepareHost',
    'toolsHost',
    'env',
    'executable',
    'installPath',
    'targets'
  ]
  return banned.filter((name) => names.includes(name))
}

const OPS = extractOps(crateLibRs)
const CLI_ONLY = extractCliOnly(crateLibRs)
const WIRE = extractWireNames(transport, true)
const ARMS = extractArms(routerRs, OPS, true)
const TUPLES = Object.keys(rustInvokeArgs)
const REAL = {
  ops: OPS,
  cliOnly: CLI_ONLY,
  wire: WIRE,
  tuples: TUPLES,
  arms: ARMS,
  nativeOnly: NATIVE_ONLY_OPS
}

describe('sideload channel parity (92.3-06, D-20, D-21)', () => {
  it('anti-vacuity: each extractor found the known names, the counts have floors and the extractors throw on a source with none', () => {
    expect(OPS).toEqual(
      expect.arrayContaining(['sideload_stop', 'sideload_uninstall'])
    )
    expect(OPS.length).toBeGreaterThanOrEqual(2)
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(2)
    // 98.3-15 (2026-12-21): 1 -> 0, `sideload_stop` lost its channel; the family has none, and the extractors are proved on fixtures.
    expect(WIRE.size).toBe(0)
    expect(Object.keys(TIMEOUT_CLASS)).toEqual([])
    expect(ARMS).toEqual([])
    expect(
      extractWireNames({ RUST_SIDELOAD_FIXTURE: 'sideload_fixture' })
    ).toEqual(new Map([['RUST_SIDELOAD_FIXTURE', 'sideload_fixture']]))
    expect(() => extractOps('nothing here')).toThrow('ops not found')
    expect(() => extractCliOnly('nothing here')).toThrow(
      'CLI_ONLY_OPS not found'
    )
    expect(() => extractWireNames({ RUST_OTHER: 'x' })).toThrow(
      'no RUST_SIDELOAD_ constant found'
    )
    expect(() => extractArms('nothing here', OPS)).toThrow(
      'no Sideload arm found'
    )
    expect(extractArms('nothing here', OPS, true)).toEqual([])
    expect(() => extractUnbounded('nothing here')).toThrow(
      'UNBOUNDED_RUST_CHANNELS not found'
    )
  })

  it('the extractors cut comments and read `ops` apart from `CLI_ONLY_OPS`', () => {
    const source = [
      "pub fn ops() -> Vec<&'static str> {",
      '    // "sideload_ghost",',
      '    vec!["sideload_real"]',
      '}',
      'pub const CLI_ONLY_OPS: &[&str] = &[',
      '    "sideload_cli_a", // "sideload_ghost"',
      '    "sideload_cli_b",',
      '];'
    ].join('\n')
    expect(extractOps(source)).toEqual(['sideload_real'])
    expect(extractCliOnly(source)).toEqual(['sideload_cli_a', 'sideload_cli_b'])
  })

  it('ops and CLI_ONLY_OPS are sorted and disjoint', () => {
    expect([...OPS]).toEqual([...OPS].sort())
    expect([...CLI_ONLY]).toEqual([...CLI_ONLY].sort())
    expect(OPS.filter((op) => CLI_ONLY.includes(op))).toEqual([])
  })

  it('the crate, the wire names, the tuples and the router arms agree both ways', () => {
    expect(parityProblems(REAL)).toEqual([])
    // The same comparison as plain set equalities: the ops with a channel are the crate's ops less the native-only ones.
    const withChannel = OPS.filter((op) => !(op in NATIVE_ONLY_OPS)).sort()
    expect([...WIRE.values()].sort()).toEqual(withChannel)
    expect([...ARMS].sort()).toEqual(withChannel)
  })

  it('every Sideload variant of the router is an arm that dispatches its own op (no stray arm)', () => {
    expect(extractSideloadVariants(routerRs)).toEqual([...ARMS].sort())
  })

  it('every sideload channel is on the rustInvoke allowlist and every wire name is sideload_-prefixed', () => {
    for (const wire of WIRE.values()) {
      expect(wire.startsWith('sideload_')).toBe(true)
      expect(transport.RUST_INVOKE_CHANNELS as readonly string[]).toContain(
        wire
      )
    }
  })

  it('every sideload channel has a recorded timeout class, and the sidecar lists exactly the unbounded ones', () => {
    // Both ways: a constant with no recorded decision fails, and so does a decision for a constant that is gone.
    expect(Object.keys(TIMEOUT_CLASS).sort()).toEqual([...WIRE.keys()].sort())
    const unbounded = extractUnbounded(sidecarRpcTs).filter((constant) =>
      constant.startsWith('RUST_SIDELOAD_')
    )
    expect(unbounded.sort()).toEqual(
      Object.entries(TIMEOUT_CLASS)
        .filter(([, kind]) => kind === 'unbounded')
        .map(([constant]) => constant)
        .sort()
    )
  })

  it('the ops that stay CLI-only by design have no channel, each with its recorded reason (floor 2)', () => {
    expect(Object.keys(CLI_ONLY_BY_DESIGN).length).toBeGreaterThanOrEqual(2)
    for (const [op, reason] of Object.entries(CLI_ONLY_BY_DESIGN)) {
      expect(reason.length).toBeGreaterThan(0)
      expect(CLI_ONLY).toContain(op)
      expect([...WIRE.values()]).not.toContain(op)
      expect(TUPLES).not.toContain(op)
      expect(ARMS).not.toContain(op)
    }
    expect(Object.keys(CLI_ONLY_BY_DESIGN).sort()).toEqual([...CLI_ONLY].sort())
  })

  it('no sideload tuple names a host, an environment, a path or an executable to remove (92.3-06, T-92.3-16)', () => {
    for (const [constant, wire] of WIRE) {
      const tuple = (rustInvokeArgs as Record<string, z.ZodType>)[wire]
      expect(tuple).toBeDefined()
      expect([constant, forbiddenMembers(defined(tuple, wire))]).toEqual([
        constant,
        []
      ])
    }
    // The read is able to fail: a planted tuple that names each forbidden member is found.
    const planted = z.tuple([
      z.object({ appName: z.string(), host: z.string() }).strict(),
      z.object({ executable: z.string(), installPath: z.string() }).strict(),
      z.object({ deeper: z.object({ targets: z.string(), env: z.string() }) })
    ])
    expect(forbiddenMembers(planted).sort()).toEqual(
      ['env', 'executable', 'host', 'installPath', 'targets'].sort()
    )
  })

  it('a planted violation of each rule makes the comparison go red', () => {
    const wire = new Map(WIRE)
    // A crate op with no constant, no tuple and no arm.
    expect(
      parityProblems({ ...REAL, ops: [...OPS, 'sideload_ghost'] })
    ).toEqual(
      expect.arrayContaining([
        'sideload_ghost has no RUST_SIDELOAD_ constant',
        'sideload_ghost has no zod tuple',
        'sideload_ghost has no router arm'
      ])
    )
    // The same op named native-only is not a problem, but a native-only op that still has a channel is.
    expect(
      parityProblems({
        ...REAL,
        ops: [...OPS, 'sideload_ghost'],
        nativeOnly: { ...NATIVE_ONLY_OPS, sideload_ghost: '92.3-11' }
      })
    ).toEqual([])
    const stopWired = {
      ...REAL,
      wire: new Map([['RUST_SIDELOAD_STOP', 'sideload_stop']]),
      tuples: [...TUPLES, 'sideload_stop'],
      arms: ['sideload_stop']
    }
    expect(parityProblems(stopWired)).toEqual(
      expect.arrayContaining([
        'sideload_stop is native-only but has a wire constant',
        'sideload_stop is native-only but has a zod tuple',
        'sideload_stop is native-only but has a router arm'
      ])
    )
    // A native-only entry for an op the crate does not list.
    expect(
      parityProblems({ ...REAL, nativeOnly: { sideload_nowhere: '92.3-11' } })
    ).toEqual(
      expect.arrayContaining([
        "NATIVE_ONLY_OPS names sideload_nowhere, which is not in the crate's ops"
      ])
    )
    // A constant whose op the crate does not list (an op moved back to CLI_ONLY_OPS).
    wire.set('RUST_SIDELOAD_GHOST', 'sideload_ghost')
    expect(parityProblems({ ...REAL, wire })).toEqual(
      expect.arrayContaining([
        "RUST_SIDELOAD_GHOST (sideload_ghost) is not in the crate's ops",
        'RUST_SIDELOAD_GHOST has no zod tuple',
        'RUST_SIDELOAD_GHOST has no router arm'
      ])
    )
    // A CLI-only op that has a channel.
    expect(
      parityProblems({
        ...REAL,
        cliOnly: [...CLI_ONLY, 'sideload_stop'],
        wire: new Map([['RUST_SIDELOAD_STOP', 'sideload_stop']])
      })
    ).toEqual(
      expect.arrayContaining([
        'sideload_stop is CLI-only but has a wire constant'
      ])
    )
    // A router arm for an op the crate does not list.
    expect(
      parityProblems({ ...REAL, arms: [...ARMS, 'sideload_ghost'] })
    ).toEqual(
      expect.arrayContaining([
        "the router arm sideload_ghost is not in the crate's ops"
      ])
    )
  })

  it('the arm extractor reads a block-bodied arm (rustfmt wraps a long one), and an arm whose literal names another op is not counted', () => {
    const wrapped =
      'RustInvokeChannel::SideloadStop => {\n    sideload_dispatch::rpc_sideload_op("sideload_stop", args)\n}'
    expect(extractArms(wrapped, OPS)).toEqual(['sideload_stop'])
    // The op literals of two arms swapped: both arms register, neither dispatches its own op.
    const router = [
      'RustInvokeChannel::SideloadStop => sideload_dispatch::rpc_sideload_op("sideload_stop", args),',
      'RustInvokeChannel::SideloadUninstall => sideload_dispatch::rpc_sideload_op("sideload_uninstall", args),'
    ].join('\n')
    const ops = ['sideload_stop', 'sideload_uninstall']
    expect(extractArms(router, ops).sort()).toEqual([...ops].sort())
    const swapped = router
      .replace('"sideload_stop"', '"__A__"')
      .replace('"sideload_uninstall"', '"sideload_stop"')
      .replace('"__A__"', '"sideload_uninstall"')
    expect(swapped).not.toEqual(router)
    expect(() => extractArms(swapped, ops)).toThrow('no Sideload arm found')
    expect(extractSideloadVariants(swapped)).toEqual([
      'sideload_stop',
      'sideload_uninstall'
    ])
    // A literal that names an op outside `ops` is not counted either, even for its own arm.
    expect(extractArms(router, ['sideload_stop'])).toEqual(['sideload_stop'])
  })

  it('a Sideload arm planted in a copy of the real router is a stray arm, and a hollow one is still a variant', () => {
    // 98.3-15: the router has no Sideload arm, so one planted into a copy is found by both readers, and a hollow one by the variant read.
    const planted = `${routerRs}\nRustInvokeChannel::SideloadStop => sideload_dispatch::rpc_sideload_op("sideload_stop", args),\n`
    expect(extractArms(planted, OPS, true)).toEqual(['sideload_stop'])
    expect(extractSideloadVariants(planted)).toEqual(['sideload_stop'])
    const hollow = `${routerRs}\nRustInvokeChannel::SideloadStop => Ok(Value::Null),\n`
    expect(extractArms(hollow, OPS, true)).toEqual([])
    expect(extractSideloadVariants(hollow)).toEqual(['sideload_stop'])
  })
})
