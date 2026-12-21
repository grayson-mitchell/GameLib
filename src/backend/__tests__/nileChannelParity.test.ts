/**
 * Phase 92.3 (plan 92.3-01, D-20, D-21), the Amazon twin of `gogChannelParity.test.ts`: the gamelib-nile `ops` (the ops with an app
 * channel, read from the six op slices), the `RUST_NILE_*` channel wire names, their zod argument tuples and the shell's
 * `RustInvokeChannel::Nile*` arms must not drift, in both directions:
 *   - every `RUST_NILE_*` constant has a zod tuple and a router arm that dispatches its own op, and its op is in the crate's `ops`;
 *   - every op in the crate's `ops` has a constant, unless the test's own `NATIVE_ONLY_OPS` table names it (an op whose channel is
 *     native, not `rustInvoke`: 92.3-15 fills the table with the sign-in ops);
 *   - an op still in `cli_only_ops` has none of the four.
 * Each channel's timeout class (bounded or unbounded) is a recorded decision, compared both ways with the sidecar's
 * `UNBOUNDED_RUST_CHANNELS`, so a channel added without one fails. Static reads only, no spawn.
 *
 * 92.3-01 brought the contract to 17 channels (the whole set the 92.3 thin router calls over `rustInvoke`). The mirror reads of the
 * router, `nile_library_load` (the shell's boot step), `nile_fuel_json`, `nile_remove_from_installed_config` and `nile_setup`
 * stay CLI-only by design (`CLI_ONLY_BY_DESIGN`); 92.3-15 moved the sign-in ops and `nile_version` into `ops`: four are native (`NATIVE_ONLY_OPS`) and
 * `nile_is_logged_in`, `nile_probe_session` and `nile_user_data` had a `rustInvoke` channel (20 in all) until 92.3-19 deleted the three: no
 * TypeScript called them, so they joined `NATIVE_ONLY_OPS` (17 channels again).
 *
 * An arm counts only when its right-hand side dispatches the arm's own op: the shared `nile_dispatch::rpc_nile_op("<op>", args)`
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
const NILE_SRC = join(ROOT, 'src-tauri/crates/gamelib-nile/src')

/** The six op slices of the crate, each the file its `pub const SLICE` lives in (the scaffold's `SLICE_SOURCES`). */
const SLICE_FILES = [
  'auth/mod.rs',
  'game/mod.rs',
  'launch/mod.rs',
  'library/mod.rs',
  'runner.rs',
  'setup.rs'
] as const

const sliceSources = SLICE_FILES.map((file) =>
  readFileSync(join(NILE_SRC, file), 'utf8')
)
const routerRs = readTauriShellProductionFile('rust_dispatch.rs')
const sidecarRpcTs = readFileSync(
  join(ROOT, 'src/backend/sidecar/sidecarRpc.ts'),
  'utf8'
)

/** `//` comments cut line by line (the slice tables hold no string with `//` in it). */
function stripLineComments(source: string): string {
  return source
    .split('\n')
    .map((line) => line.replace(/\/\/.*$/, ''))
    .join('\n')
}

/**
 * The string entries of one list field (`ops`, `cli_only_ops`, `runner_host_ops`) of the slice in `source`, comments cut. The field
 * name is matched on its own, so `cli_only_ops` is never read as `ops`. Throws when the source has no such field.
 */
function extractSliceList(source: string, field: string): string[] {
  const m = new RegExp(`(?<![A-Za-z_])${field}:\\s*&\\[([^\\]]*)\\]`).exec(
    stripLineComments(source)
  )
  if (!m) throw new Error(`${field} not found`)
  return [...defined(m[1], `${field} body`).matchAll(/"([^"]+)"/g)].map((x) =>
    defined(x[1], `${field} entry`)
  )
}

/** The union of one list field over every slice source, sorted. */
function unionOf(sources: readonly string[], field: string): string[] {
  return sources.flatMap((source) => extractSliceList(source, field)).sort()
}

/** Every `RUST_NILE_*` constant of a module namespace: constant name to wire name. */
function extractWireNames(ns: Record<string, unknown>): Map<string, string> {
  const found = new Map<string, string>()
  for (const [constant, value] of Object.entries(ns)) {
    if (constant.startsWith('RUST_NILE_') && typeof value === 'string') {
      found.set(constant, value)
    }
  }
  if (found.size === 0) throw new Error('no RUST_NILE_ constant found')
  return found
}

function pascalToSnake(name: string): string {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase()
}

/**
 * The snake-case names of the `RustInvokeChannel::Nile*` arms whose right-hand side dispatches the arm's own op, on one line or (when
 * rustfmt wraps a long one) in a block: `nile_dispatch::rpc_nile_op("<op>", args)` whose literal equals the arm's name and is one of
 * `ops`. Any other right-hand side (a handler or a literal of another op) is not counted, so the comparison with `ops` goes red.
 */
function extractArms(router: string, ops: readonly string[]): string[] {
  const arms: string[] = []
  for (const m of router.matchAll(
    /RustInvokeChannel::(Nile[A-Za-z0-9]*)\s*=>\s*\{?\s*nile_dispatch::rpc_nile_op\(\s*"(\w+)"\s*,\s*args\s*,?\s*\)/g
  )) {
    const arm = pascalToSnake(defined(m[1], 'arm variant'))
    if (m[2] === arm && ops.includes(arm)) arms.push(arm)
  }
  if (arms.length === 0) throw new Error('no Nile arm found')
  return arms
}

/** Every `Nile*` variant the router mentions, whatever its right-hand side (an arm that does not call the handler is drift too). */
function extractNileVariants(router: string): string[] {
  return [...router.matchAll(/RustInvokeChannel::(Nile[A-Za-z0-9]*)\s*=>/g)]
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
 * The ops of `gamelib-nile`'s `ops` whose app channel is native (not `rustInvoke`), with the plan that gives each its native channel.
 * Such an op has no `RUST_NILE_*` constant, tuple or router arm, by design. Empty in 92.3-01: 92.3-15 adds the four ops (`nile_login`, `nile_login_data`, `nile_logout`, `nile_version`) it moves from
 * `cli_only_ops` to `ops`. `nile_user_data` joined it in 92.3-19, with the two other sign-in reads whose `rustInvoke` channels were deleted.
 */
const NATIVE_ONLY_OPS: Readonly<Record<string, string>> = {
  nile_refresh:
    '98.2-16: the library refresh is native; `refresh_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_move_install:
    '98.2-20: moveInstall is native; `move_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_import:
    '98.2-13: import is native; `import_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_uninstall:
    '98.2-11: uninstall is native; `uninstall_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_force_uninstall:
    '98.2-11: the launch hook calls the function in process; its `rustInvoke` channel is retired',
  nile_repair:
    '98.3-15: Verify is the native `repair` channel, run in process by `game_control_native`, and its `rustInvoke` channel is retired',
  nile_stop:
    '98.3-15: Stop is the native `kill` channel, run in process by `game_control_native`, and its `rustInvoke` channel is retired',
  nile_stop_game:
    '98.3-15: Stop is the native `kill` channel, run in process by `game_control_native`, and its `rustInvoke` channel is retired',
  nile_install:
    '98.3-15: the download queue runs the install in process (`downloads_runners.rs`) and its `rustInvoke` channel is retired',
  nile_update:
    '98.3-15: the download queue runs the update in process (`downloads_runners.rs`) and its `rustInvoke` channel is retired',
  nile_login: '92.3-15: authAmazon, a native `nile` channel',
  nile_login_data: '92.3-15: getAmazonLoginData, a native `nile` channel',
  nile_logout: '92.3-15: logoutAmazon, a native `nile` channel',
  nile_version: '92.3-15: getNileVersion, a native `nile` channel',
  nile_is_logged_in:
    "92.3-19: the shell's sign-in owner calls it in process (`signin_dispatch.rs`); no TypeScript caller, so its `rustInvoke` channel is deleted",
  nile_probe_session:
    "92.3-19: the shell's sign-in owner calls it in process (`signin_dispatch.rs`); the TypeScript probe pass that used the channel is deleted",
  nile_user_data:
    '92.3-19: getAmazonUserInfo is native over the same crate op; the unused `rustInvoke` channel is deleted',
  nile_change_install_path:
    '98-13: changeInstallPath is native (98-12); `game_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_change_version_pinned_status:
    '98-13: changeGameVersionPinnedStatus is native (98-12); `game_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_list_updates:
    '98.2-22: the update check is native; `updates_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  nile_install_info:
    '98.4-12: the TypeScript Amazon router that sent it is deleted; the crate keeps the op for its goldens and the shell reads the install info in process, and its `rustInvoke` channel is retired',
  nile_install_state:
    '98.4-12: the TypeScript Amazon router that sent it is deleted; the crate keeps the op for its goldens, and its `rustInvoke` channel is retired',
  nile_refresh_installed:
    '98.4-12: the TypeScript Amazon router that sent it is deleted; the crate keeps the op for its goldens, and its `rustInvoke` channel is retired'
}

/**
 * Ops that stay in `cli_only_ops` by design, with no channel (92.3-01): the router reads the mirror for `nile_game_info`,
 * `nile_library_list` and `nile_install_metadata`; `nile_library_load` is the shell's boot step (`nile_dispatch::start_boot`);
 * `nile_fuel_json` and `nile_remove_from_installed_config` are steps inside other ops; `nile_setup` runs inside install and launch.
 * The parity rules above hold for them as for any CLI-only op: no constant, tuple or arm.
 */
const CLI_ONLY_BY_DESIGN: readonly string[] = [
  'nile_fuel_json',
  'nile_game_info',
  'nile_install_metadata',
  'nile_library_list',
  'nile_library_load',
  'nile_remove_from_installed_config',
  'nile_setup'
]

/**
 * The recorded timeout decision of every Amazon channel (92.3-01): `unbounded` is on the sidecar's `UNBOUNDED_RUST_CHANNELS`,
 * `bounded` is under the generic 60 s cap. A new `RUST_NILE_*` constant must be added here with the reason.
 *   - library_snapshot reads the Rust library state in memory.
 *   - refresh_installed: reads `installed.json`.
 *   - install_info: runs nile and the Amazon network.
 *   - list_updates: asks Amazon about every installed game.
 *   - change_install_path: an in-memory write and one file write.
 *   - change_version_pinned_status: logs the TS warning, nothing else.
 *   - install_state: an in-memory write and one file read.
 *   - install, update: nile downloads that last as long as the game is big (the D-12 download-manager shims).
 *   - repair: verifies and re-downloads the install.
 *   - stop: ends the claim of a running install, update or repair (one table lookup).
 *   - import: reads the game folder and runs nile.
 *   - move_install: copies the install folder.
 *   - stop_game: the tracked kill and the wineserver stop, each best effort and each with its own bound.
 *   - is_logged_in, user_data (92.3-15): one file read each.
 *   - probe_session (92.3-15): `list-updates --json` under the abort id `signin-probe-nile`, which its caller ends; under the generic cap.
 */
const TIMEOUT_CLASS: Readonly<Record<string, 'bounded' | 'unbounded'>> = {
  RUST_NILE_LIBRARY_SNAPSHOT: 'bounded'
}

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
    if (!wires.includes(op)) problems.push(`${op} has no RUST_NILE_ constant`)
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
 * The members an Amazon tuple must not name (92.3-01, T-92.3-02): a runner host or a prepare host (the shell appends both from its
 * own facts, never the sidecar's: T-88.1-14, T-88.1-26), an environment, and a token, password or account (the crate holds the
 * session; no op argument carries one). Read from the generated JSON Schema of the real tuple, so a tuple that grows one goes red.
 */
function forbiddenMembers(tuple: z.ZodType): string[] {
  const names = propertyNames(z.toJSONSchema(tuple, { io: 'input' }))
  const banned = [
    'host',
    'runnerHost',
    'prepareHost',
    'env',
    'token',
    'accessToken',
    'password',
    'account'
  ]
  return banned.filter((name) => names.includes(name))
}

const OPS = unionOf(sliceSources, 'ops')
const CLI_ONLY = unionOf(sliceSources, 'cli_only_ops')
const WIRE = extractWireNames(transport)
const ARMS = extractArms(routerRs, OPS)
const TUPLES = Object.keys(rustInvokeArgs)
const REAL = {
  ops: OPS,
  cliOnly: CLI_ONLY,
  wire: WIRE,
  tuples: TUPLES,
  arms: ARMS,
  nativeOnly: NATIVE_ONLY_OPS
}

describe('nile channel parity (92.3-01, D-20, D-21)', () => {
  it('anti-vacuity: each extractor found the known names, the counts have floors and the extractors throw on a source with none', () => {
    expect(OPS).toEqual(expect.arrayContaining(['nile_library_snapshot']))
    expect(OPS.length).toBeGreaterThanOrEqual(1)
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(1)
    expect([...WIRE.values()]).toEqual(
      expect.arrayContaining(['nile_library_snapshot'])
    )
    // 98-13: 17 -> 15, `nile_change_install_path` and `nile_change_version_pinned_status` left the wire (native since 98-12).
    // 98.2-11: 15 -> 13, the two uninstall channels are retired.
    // 98.2-13: 13 -> 12, the import channel is retired.
    // 98.2-16: 12 -> 11, the refresh channel is retired (the refresh is native).
    // 98.2-20: 11 -> 10, the move channel is retired (the move is native).
    // 98.2-22: 10 -> 9, the update-list channel is retired (the update check is native).
    // 98.3-15: 9 -> 7, `nile_install` and `nile_update` retired (the queue runs them in process).
    // 98.3-15 (2026-12-21): 7 -> 4, nile_repair, nile_stop and nile_stop_game retired.
    // 98.4-12 (2026-12-21): 4 -> 1, nile_install_info, nile_install_state and nile_refresh_installed retired.
    expect(WIRE.size).toBeGreaterThanOrEqual(1)
    expect(OPS.length).toBeGreaterThanOrEqual(17)
    expect(Object.keys(TIMEOUT_CLASS).length).toBeGreaterThanOrEqual(1)
    expect(ARMS).toEqual(expect.arrayContaining(['nile_library_snapshot']))
    expect(sliceSources).toHaveLength(6)
    expect(() => extractSliceList('nothing here', 'ops')).toThrow(
      'ops not found'
    )
    expect(() => extractWireNames({ RUST_OTHER: 'x' })).toThrow(
      'no RUST_NILE_ constant found'
    )
    expect(() => extractArms('nothing here', OPS)).toThrow('no Nile arm found')
    expect(() => extractUnbounded('nothing here')).toThrow(
      'UNBOUNDED_RUST_CHANNELS not found'
    )
  })

  it('the slice extractor cuts comments and reads `ops` apart from `cli_only_ops` and `runner_host_ops`', () => {
    const source = [
      'pub const SLICE: OpSlice = OpSlice {',
      '    ops: &[',
      '        // "nile_ghost",',
      '        "nile_real",',
      '    ],',
      '    cli_only_ops: &["nile_cli_a", "nile_cli_b"],',
      '    runner_host_ops: &["nile_cli_b"],',
      '};'
    ].join('\n')
    expect(extractSliceList(source, 'ops')).toEqual(['nile_real'])
    expect(extractSliceList(source, 'cli_only_ops')).toEqual([
      'nile_cli_a',
      'nile_cli_b'
    ])
    expect(extractSliceList(source, 'runner_host_ops')).toEqual(['nile_cli_b'])
  })

  it('ops and cli_only_ops are sorted and disjoint', () => {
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

  it('every Nile variant of the router is an arm that dispatches its own op (no stray arm)', () => {
    expect(extractNileVariants(routerRs)).toEqual([...ARMS].sort())
  })

  it('every Amazon channel is on the rustInvoke allowlist and every wire name is nile_-prefixed', () => {
    for (const wire of WIRE.values()) {
      expect(wire.startsWith('nile_')).toBe(true)
      expect(transport.RUST_INVOKE_CHANNELS as readonly string[]).toContain(
        wire
      )
    }
  })

  it('every Amazon channel has a recorded timeout class, and the sidecar lists exactly the unbounded ones', () => {
    // Both ways: a constant with no recorded decision fails, and so does a decision for a constant that is gone.
    expect(Object.keys(TIMEOUT_CLASS).sort()).toEqual([...WIRE.keys()].sort())
    const unbounded = extractUnbounded(sidecarRpcTs).filter((constant) =>
      constant.startsWith('RUST_NILE_')
    )
    expect(unbounded.sort()).toEqual(
      Object.entries(TIMEOUT_CLASS)
        .filter(([, kind]) => kind === 'unbounded')
        .map(([constant]) => constant)
        .sort()
    )
  })

  it('the ops that stay CLI-only by design have no channel', () => {
    for (const op of CLI_ONLY_BY_DESIGN) {
      expect(CLI_ONLY).toContain(op)
      expect([...WIRE.values()]).not.toContain(op)
      expect(TUPLES).not.toContain(op)
      expect(ARMS).not.toContain(op)
    }
  })

  it('no Amazon tuple names a host, an environment, a token, a password or an account (92.3-01, T-92.3-02)', () => {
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
      z.object({ token: z.string(), password: z.string() }).strict(),
      z.object({ deeper: z.object({ account: z.string(), env: z.string() }) })
    ])
    expect(forbiddenMembers(planted).sort()).toEqual(
      ['account', 'env', 'host', 'password', 'token'].sort()
    )
  })

  it('nile_stop_game is a launch-slice op, not a runner-host op (92.3-01)', () => {
    const launch = extractSliceList(
      defined(sliceSources[SLICE_FILES.indexOf('launch/mod.rs')], 'launch'),
      'ops'
    )
    expect(launch).toEqual(['nile_stop_game'])
    expect(unionOf(sliceSources, 'runner_host_ops')).not.toContain(
      'nile_move_install'
    )
  })

  it('a planted violation of each rule makes the comparison go red', () => {
    const wire = new Map(WIRE)
    // A crate op with no constant, no tuple and no arm.
    expect(parityProblems({ ...REAL, ops: [...OPS, 'nile_ghost'] })).toEqual(
      expect.arrayContaining([
        'nile_ghost has no RUST_NILE_ constant',
        'nile_ghost has no zod tuple',
        'nile_ghost has no router arm'
      ])
    )
    // The same op named native-only is not a problem, but a native-only op that still has a channel is.
    expect(
      parityProblems({
        ...REAL,
        ops: [...OPS, 'nile_ghost'],
        nativeOnly: { ...NATIVE_ONLY_OPS, nile_ghost: '92.3-15' }
      })
    ).toEqual([])
    expect(
      parityProblems({
        ...REAL,
        nativeOnly: { nile_library_snapshot: '92.3-15' }
      })
    ).toEqual(
      expect.arrayContaining([
        'nile_library_snapshot is native-only but has a wire constant',
        'nile_library_snapshot is native-only but has a zod tuple',
        'nile_library_snapshot is native-only but has a router arm'
      ])
    )
    // A native-only entry for an op the crate does not list.
    expect(
      parityProblems({ ...REAL, nativeOnly: { nile_nowhere: '92.3-15' } })
    ).toEqual(
      expect.arrayContaining([
        "NATIVE_ONLY_OPS names nile_nowhere, which is not in the crate's ops"
      ])
    )
    // A constant whose op the crate does not list (an op moved back to cli_only_ops).
    wire.set('RUST_NILE_GHOST', 'nile_ghost')
    expect(parityProblems({ ...REAL, wire })).toEqual(
      expect.arrayContaining([
        "RUST_NILE_GHOST (nile_ghost) is not in the crate's ops",
        'RUST_NILE_GHOST has no zod tuple',
        'RUST_NILE_GHOST has no router arm'
      ])
    )
    // A CLI-only op that has a channel.
    expect(
      parityProblems({
        ...REAL,
        cliOnly: [...CLI_ONLY, 'nile_library_snapshot']
      })
    ).toEqual(
      expect.arrayContaining([
        'nile_library_snapshot is CLI-only but has a wire constant'
      ])
    )
    // A router arm for an op the crate does not list.
    expect(parityProblems({ ...REAL, arms: [...ARMS, 'nile_ghost'] })).toEqual(
      expect.arrayContaining([
        "the router arm nile_ghost is not in the crate's ops"
      ])
    )
  })

  it('the arm extractor reads a block-bodied arm (rustfmt wraps a long one), and an arm whose literal names another op is not counted', () => {
    const wrapped =
      'RustInvokeChannel::NileLibrarySnapshot => {\n    nile_dispatch::rpc_nile_op("nile_library_snapshot", args)\n}'
    expect(extractArms(wrapped, OPS)).toEqual(['nile_library_snapshot'])
    // The op literals of two arms swapped: both arms register, neither dispatches its own op.
    const router = [
      'RustInvokeChannel::NileInstallInfo => nile_dispatch::rpc_nile_op("nile_install_info", args),',
      'RustInvokeChannel::NileStop => nile_dispatch::rpc_nile_op("nile_stop", args),'
    ].join('\n')
    const ops = ['nile_install_info', 'nile_stop']
    expect(extractArms(router, ops).sort()).toEqual([...ops].sort())
    const swapped = router
      .replace('"nile_install_info"', '"__A__"')
      .replace('"nile_stop"', '"nile_install_info"')
      .replace('"__A__"', '"nile_stop"')
    expect(swapped).not.toEqual(router)
    expect(() => extractArms(swapped, ops)).toThrow('no Nile arm found')
    expect(extractNileVariants(swapped)).toEqual([
      'nile_install_info',
      'nile_stop'
    ])
    // A literal that names an op outside `ops` is not counted either, even for its own arm.
    expect(extractArms(router, ['nile_install_info'])).toEqual([
      'nile_install_info'
    ])
  })

  it('removing an arm from a copy of the real router, or hollowing one out, makes the comparison go red', () => {
    const without = routerRs
      .split('\n')
      .filter(
        (line) => !line.includes('RustInvokeChannel::NileLibrarySnapshot')
      )
      .join('\n')
    expect(without).not.toEqual(routerRs)
    // 98.4-12: one arm is left, so a router without it has none, which the extractor refuses.
    expect(() => extractArms(without, OPS)).toThrow('no Nile arm found')
    const hollow = routerRs.replace(
      /RustInvokeChannel::NileLibrarySnapshot\s*=>\s*\{?\s*nile_dispatch::rpc_nile_op\(\s*"nile_library_snapshot"\s*,\s*args\s*\)\s*\}?/,
      'RustInvokeChannel::NileLibrarySnapshot => Ok(Value::Null)'
    )
    expect(hollow).not.toEqual(routerRs)
    expect(() => extractArms(hollow, OPS)).toThrow('no Nile arm found')
    expect(extractNileVariants(hollow)).toEqual(['nile_library_snapshot'])
  })
})
