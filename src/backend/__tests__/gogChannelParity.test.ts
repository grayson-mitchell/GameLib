/**
 * Phase 92.1 (plan 92.1-01, D-20, D-21), the GOG twin of `legendaryChannelParity.test.ts`: the gamelib-gog `ops` (the ops with an app
 * channel, read from the eight op slices), the `RUST_GOG_*` channel wire names, their zod argument tuples and the shell's
 * `RustInvokeChannel::Gog*` arms must not drift, in both directions:
 *   - every `RUST_GOG_*` constant has a zod tuple and a router arm that dispatches its own op, and its op is in the crate's `ops`;
 *   - every op in the crate's `ops` has a constant, unless the test's own `NATIVE_ONLY_OPS` table names it (an op whose channel is
 *     native, not `rustInvoke`: 92.1-04, 92.1-09 and 92.1-13 fill the table);
 *   - an op still in `cli_only_ops` has none of the four.
 * Each channel's timeout class (bounded or unbounded) is a recorded decision, compared both ways with the sidecar's
 * `UNBOUNDED_RUST_CHANNELS`, so a channel added without one fails. Static reads only, no spawn.
 *
 * 92.1-02 brought the contract to 28 channels (the whole GOG set the 92.1 router and the download manager call; 92.3-11 took `gog_default_save_paths` back out when `getDefaultSavePath` went native, leaving 27); `gog_setup` and the two boot
 * ops stay CLI-only by design (`CLI_ONLY_BY_DESIGN`).
 *
 * An arm counts only when its right-hand side dispatches the arm's own op: the shared `gog_dispatch::rpc_gog_op("<op>", args)` whose
 * string literal equals the arm's snake name and is in `ops`. Registration alone is not wiring.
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
const GOG_SRC = join(ROOT, 'src-tauri/crates/gamelib-gog/src')

/** The eight op slices of the crate, each the file its `pub const SLICE` lives in (the scaffold's `SLICE_SOURCES`). */
const SLICE_FILES = [
  'auth/mod.rs',
  'boot/mod.rs',
  'game/mod.rs',
  'launch/mod.rs',
  'library/mod.rs',
  'presence.rs',
  'saves/mod.rs',
  'setup.rs'
] as const

const sliceSources = SLICE_FILES.map((file) =>
  readFileSync(join(GOG_SRC, file), 'utf8')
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

/** Every `RUST_GOG_*` constant of a module namespace: constant name to wire name. */
function extractWireNames(ns: Record<string, unknown>): Map<string, string> {
  const found = new Map<string, string>()
  for (const [constant, value] of Object.entries(ns)) {
    if (constant.startsWith('RUST_GOG_') && typeof value === 'string') {
      found.set(constant, value)
    }
  }
  if (found.size === 0) throw new Error('no RUST_GOG_ constant found')
  return found
}

function pascalToSnake(name: string): string {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase()
}

/**
 * The snake-case names of the `RustInvokeChannel::Gog*` arms whose right-hand side dispatches the arm's own op, on one line or (when
 * rustfmt wraps a long one) in a block: `gog_dispatch::rpc_gog_op("<op>", args)` whose literal equals the arm's name and is one of
 * `ops`. Any other right-hand side (a handler or a literal of another op) is not counted, so the comparison with `ops` goes red.
 */
function extractArms(router: string, ops: readonly string[]): string[] {
  const arms: string[] = []
  for (const m of router.matchAll(
    /RustInvokeChannel::(Gog[A-Za-z0-9]*)\s*=>\s*\{?\s*gog_dispatch::rpc_gog_op\(\s*"(\w+)"\s*,\s*args\s*,?\s*\)/g
  )) {
    const arm = pascalToSnake(defined(m[1], 'arm variant'))
    if (m[2] === arm && ops.includes(arm)) arms.push(arm)
  }
  if (arms.length === 0) throw new Error('no Gog arm found')
  return arms
}

/** Every `Gog*` variant the router mentions, whatever its right-hand side (an arm that does not call the handler is drift too). */
function extractGogVariants(router: string): string[] {
  return [...router.matchAll(/RustInvokeChannel::(Gog[A-Za-z0-9]*)\s*=>/g)]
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
 * The ops of `gamelib-gog`'s `ops` whose app channel is native (not `rustInvoke`), with the plan that gives each its native channel.
 * Such an op has no `RUST_GOG_*` constant, tuple or router arm, by design. Empty in 92.1-01: 92.1-04 added the four ops of its native
 * channels (the gogdl version, the Linux installer languages and the branch password pair; `getGogDiscounts` is a shell composition with no
 * gog op), and 92.1-09 and 92.1-13 add theirs, when they move them from `cli_only_ops` to `ops`.
 */
const NATIVE_ONLY_OPS: Readonly<Record<string, string>> = {
  gog_executable:
    '98.2-13: import is native; `shortcuts_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_product_api:
    '98.2-13: import is native; `shortcuts_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_refresh:
    '98.2-16: the library refresh is native; `refresh_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_move_install:
    '98.2-20: moveInstall is native; `move_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_import:
    '98.2-13: import is native; `import_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_uninstall:
    '98.2-11: uninstall is native; `uninstall_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_force_uninstall:
    '98.2-11: the launch hook calls the function in process; its `rustInvoke` channel is retired',
  gog_default_save_paths: 'getDefaultSavePath is native (92.3-11)',
  gog_branch_password_get:
    '92.1-04: getPrivateBranchPassword, a native `gog` channel',
  gog_branch_password_set:
    '92.1-04: setPrivateBranchPassword, a native `gog` channel',
  gog_linux_installer_languages:
    '92.1-04: getGOGLinuxInstallersLangs, a native `gog` channel',
  gog_version: '92.1-04: getGogdlVersion, a native `gog` channel',
  gog_cyberpunk_mods:
    '92.1-09: getAvailableCyberpunkMods, a native `gog` channel',
  gog_set_cyberpunk_mod_config:
    '92.1-09: setCyberpunkModConfig, a native `gog` channel',
  gog_login: '92.1-13: authGOG, a native `gog` channel',
  gog_logout: '92.1-13: logoutGOG, a native `gog` send',
  gog_achievements_clear: '98.2-04: clearAchievementCache, a native `gog` send',
  gog_check_offline_installer:
    '98.1-14: callTool is native; `wine_dispatch.rs` runs the GOG offline-installer check in process and its `rustInvoke` channel is retired',
  gog_probe_session:
    "92.3-19: the shell's sign-in owner calls it in process (`signin_dispatch.rs`); the TypeScript probe pass that used the channel is deleted",
  gog_extra_info:
    '98-13: getExtraInfo is native (98-11); `game_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_launch_options:
    '98-13: getLaunchOptions is native (98-11); `game_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_change_pinned_status:
    '98-13: changeGameVersionPinnedStatus is native (98-12); `game_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_presence_setting_changed:
    '98.1-05: a global disableGOGPresence write calls it in process from `settings_native::apply_setting`; its `rustInvoke` channel is retired',
  gog_achievements:
    '98.1-11: getAchievements / getPlaytimeFromRunner are native; `runner_misc_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_playtime_get:
    '98.1-11: getAchievements / getPlaytimeFromRunner are native; `runner_misc_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_list_updateable:
    '98.2-22: the update check is native; `updates_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_clear_cache:
    '98.2-23: clearCache is native; `clear_cache_native.rs` calls the op in process and its `rustInvoke` channel is retired',
  gog_install:
    '98.3-15: the download queue runs the install in process (`downloads_runners.rs`) and its `rustInvoke` channel is retired',
  gog_update:
    '98.3-15: the download queue runs the update in process (`downloads_runners.rs`) and its `rustInvoke` channel is retired',
  gog_apply_mac_arch:
    '98.3-15: the library owner applies the verdict in process and its `rustInvoke` channel is retired',
  gog_repair:
    '98.3-15: Verify is the native `repair` channel, run in process by `game_control_native`, and its `rustInvoke` channel is retired',
  gog_redist_queue_element:
    '98.3-15: the download queue builds the redist element in process (`downloads_host.rs`) and its `rustInvoke` channel is retired',
  gog_install_info:
    '98.4-12: the download queue and the Mac 32-bit offers ask for the install info in process (`downloads_host.rs`, `mac32_offers.rs`); its TypeScript sender (the GOG router) is deleted and its `rustInvoke` channel is retired',
  gog_refresh_installed:
    '98.4-12: the link launch refreshes the installed map in process (`links_native.rs`); the TypeScript router that sent it is deleted and its `rustInvoke` channel is retired',
  gog_sync_saves:
    '98.4-12: the cloud-save sync is native (`runner_misc_native.rs`, `gog_native.rs`); the TypeScript router that sent it is deleted and its `rustInvoke` channel is retired'
}

/**
 * Ops that stay in `cli_only_ops` by design, with no channel (92.1-02): `gog_setup` runs inside install and launch (the crate calls it, the
 * sidecar never does), and the two boot ops (`gog_boot_init`, `gog_boot_when_online`) are called by the shell directly (92.1-08), not
 * over `rustInvoke`. The parity rules above hold for them as for any CLI-only op: no constant, tuple or arm.
 */
const CLI_ONLY_BY_DESIGN: readonly string[] = [
  'gog_setup',
  'gog_boot_init',
  'gog_boot_when_online'
]

/**
 * The recorded timeout decision of every GOG channel (92.1-01): `unbounded` is on the sidecar's `UNBOUNDED_RUST_CHANNELS`, `bounded` is
 * under the generic 60 s cap. A new `RUST_GOG_*` constant must be added here with the reason.
 *   - library_snapshot reads the Rust library state in memory.
 *   - install_info: runs `gogdl info` and the GOG network, which the TS it replaces did not bound.
 *   - list_updateable: asks GOG for the builds of every installed game.
 *   - extra_info: the game page's details from a short, bounded HTTP read (the crate bounds each request).
 *   - launch_options: reads the game's info file.
 *   - refresh_installed: reads `installed.json`.
 *   - apply_mac_arch: an in-memory write and a store write.
 *   - change_pinned_status: a store write.
 *   - executable: reads the game's info file.
 *   - product_api: one bounded HTTP read (the crate bounds the request).
 *   - install, update: gogdl downloads that last as long as the game is big (the D-12 download-manager shims).
 *   - move_install: copies the install folder.
 *   - repair: verifies and re-downloads the install.
 *   - import: reads the game folder and runs gogdl.
 *   - default_save_paths: the save dialog's default locations (a registry read or one `winepath` call).
 *   - sync_saves: runs gogdl against GOG's cloud.
 *   - redist_queue_element: builds one queue element in memory.
 *   - probe_session: one `gogdl auth` run, bounded by the caller with the abort id `gogdl-get-credentials` (92-15), so the generic cap holds.
 *   - achievements: one bounded HTTP read.
 *   - playtime_get: one bounded HTTP read.
 */
const TIMEOUT_CLASS: Readonly<Record<string, 'bounded' | 'unbounded'>> = {
  RUST_GOG_LIBRARY_SNAPSHOT: 'bounded'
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
    if (!wires.includes(op)) problems.push(`${op} has no RUST_GOG_ constant`)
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
 * The members a GOG tuple must not name (92.1-02, T-92.1-05): `sdlList` and `unattended` (neither is a GOG install or update member; the
 * decoders are strict), `password` (the branch password reaches gogdl only as the stored `Secret`, never as an op argument) and, outside
 * the update's overwrites, `dependencies`. Read from the generated JSON Schema of the real tuple, so a tuple that grows one goes red.
 */
function forbiddenMembers(constant: string, tuple: z.ZodType): string[] {
  const names = propertyNames(z.toJSONSchema(tuple, { io: 'input' }))
  const banned = ['sdlList', 'unattended', 'password', 'branchPassword']
  if (constant !== 'RUST_GOG_UPDATE') banned.push('dependencies')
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

describe('gog channel parity (92.1-01, D-20, D-21)', () => {
  it('anti-vacuity: each extractor found the known names, the counts have floors and the extractors throw on a source with none', () => {
    expect(OPS).toEqual(expect.arrayContaining(['gog_library_snapshot']))
    expect(OPS.length).toBeGreaterThanOrEqual(1)
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(1)
    expect([...WIRE.values()]).toEqual(
      expect.arrayContaining(['gog_library_snapshot'])
    )
    // 28 less `RUST_GOG_DEFAULT_SAVE_PATHS` (92.3-11: `getDefaultSavePath` is native) and `RUST_GOG_PROBE_SESSION` (92.3-19: the sign-in
    // owner calls the op in process), in both floors below; `OPS` keeps its 28.
    // 98-13: 26 -> 23, the three ops `getExtraInfo`, `getLaunchOptions` and `changeGameVersionPinnedStatus` left the wire (the native
    // game channels call them in process); `OPS` keeps its 28.
    // 98.1-05: 23 -> 22, `gog_presence_setting_changed` left the wire (the settings write calls it in process).
    // 98.1-11 (2026-12-19): 22 -> 20, `gog_achievements` and `gog_playtime_get` left the wire (`runner_misc_native` calls them).
    // 98.1-14 (2026-12-19): 20 -> 19, `gog_check_offline_installer` left the wire (the native `callTool` calls it in process).
    // 98.2-04: 19 -> 18, `gog_achievements_clear` left the wire (the native send calls it in process).
    // 98.2-11: 18 -> 16, the two uninstall channels are retired.
    // 98.2-13: 16 -> 13, the executable, product API and import channels are retired.
    // 98.2-16: 13 -> 12, the refresh channel is retired (the refresh is native).
    // 98.2-20: 12 -> 11, the move channel is retired (the move is native).
    // 98.2-22: 11 -> 10, the update-list channel is retired (the update check is native).
    // 98.2-23: 10 -> 9, the cache clear channel is retired (Clear Cache is native).
    // 98.3-15: 9 -> 5, `gog_install`, `gog_update`, `gog_apply_mac_arch` and `gog_redist_queue_element` retired.
    // 98.3-15 (2026-12-21): 5 -> 4, gog_repair retired.
    // 98.4-12 (2026-12-21): 4 -> 1, gog_install_info, gog_refresh_installed and gog_sync_saves retired.
    expect(WIRE.size).toBeGreaterThanOrEqual(1)
    expect(OPS.length).toBeGreaterThanOrEqual(28)
    expect(Object.keys(TIMEOUT_CLASS).length).toBeGreaterThanOrEqual(1)
    expect(ARMS).toEqual(expect.arrayContaining(['gog_library_snapshot']))
    expect(sliceSources).toHaveLength(8)
    expect(() => extractSliceList('nothing here', 'ops')).toThrow(
      'ops not found'
    )
    expect(() => extractWireNames({ RUST_OTHER: 'x' })).toThrow(
      'no RUST_GOG_ constant found'
    )
    expect(() => extractArms('nothing here', OPS)).toThrow('no Gog arm found')
    expect(() => extractUnbounded('nothing here')).toThrow(
      'UNBOUNDED_RUST_CHANNELS not found'
    )
  })

  it('the slice extractor cuts comments and reads `ops` apart from `cli_only_ops` and `runner_host_ops`', () => {
    const source = [
      'pub const SLICE: OpSlice = OpSlice {',
      '    ops: &[',
      '        // "gog_ghost",',
      '        "gog_real",',
      '    ],',
      '    cli_only_ops: &["gog_cli_a", "gog_cli_b"],',
      '    runner_host_ops: &["gog_cli_b"],',
      '};'
    ].join('\n')
    expect(extractSliceList(source, 'ops')).toEqual(['gog_real'])
    expect(extractSliceList(source, 'cli_only_ops')).toEqual([
      'gog_cli_a',
      'gog_cli_b'
    ])
    expect(extractSliceList(source, 'runner_host_ops')).toEqual(['gog_cli_b'])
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

  it('every Gog variant of the router is an arm that dispatches its own op (no stray arm)', () => {
    expect(extractGogVariants(routerRs)).toEqual([...ARMS].sort())
  })

  it('every GOG channel is on the rustInvoke allowlist and every wire name is gog_-prefixed', () => {
    for (const wire of WIRE.values()) {
      expect(wire.startsWith('gog_')).toBe(true)
      expect(transport.RUST_INVOKE_CHANNELS as readonly string[]).toContain(
        wire
      )
    }
  })

  it('every GOG channel has a recorded timeout class, and the sidecar lists exactly the unbounded ones', () => {
    // Both ways: a constant with no recorded decision fails, and so does a decision for a constant that is gone.
    expect(Object.keys(TIMEOUT_CLASS).sort()).toEqual([...WIRE.keys()].sort())
    const unbounded = extractUnbounded(sidecarRpcTs).filter((constant) =>
      constant.startsWith('RUST_GOG_')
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

  it('no GOG tuple names sdlList, unattended or a branch password, and only the update names dependencies (92.1-02, T-92.1-05)', () => {
    for (const [constant, wire] of WIRE) {
      const tuple = (rustInvokeArgs as Record<string, z.ZodType>)[wire]
      expect(tuple).toBeDefined()
      expect([
        constant,
        forbiddenMembers(constant, defined(tuple, wire))
      ]).toEqual([constant, []])
    }
    // The read is able to fail: a planted tuple that names each forbidden member is found, and the update may name `dependencies`.
    const planted = z.tuple([
      z.object({ appName: z.string(), sdlList: z.array(z.string()) }).strict(),
      z.object({ unattended: z.boolean(), password: z.string() }).strict(),
      z.object({ deeper: z.object({ dependencies: z.array(z.string()) }) })
    ])
    expect(forbiddenMembers('RUST_GOG_INSTALL', planted).sort()).toEqual(
      ['dependencies', 'password', 'sdlList', 'unattended'].sort()
    )
    expect(forbiddenMembers('RUST_GOG_UPDATE', planted)).not.toContain(
      'dependencies'
    )
  })

  it('a planted violation of each rule makes the comparison go red', () => {
    const wire = new Map(WIRE)
    // A crate op with no constant, no tuple and no arm.
    expect(parityProblems({ ...REAL, ops: [...OPS, 'gog_ghost'] })).toEqual(
      expect.arrayContaining([
        'gog_ghost has no RUST_GOG_ constant',
        'gog_ghost has no zod tuple',
        'gog_ghost has no router arm'
      ])
    )
    // The same op named native-only is not a problem, but a native-only op that still has a channel is.
    expect(
      parityProblems({
        ...REAL,
        ops: [...OPS, 'gog_ghost'],
        nativeOnly: { ...NATIVE_ONLY_OPS, gog_ghost: '92.1-04' }
      })
    ).toEqual([])
    expect(
      parityProblems({
        ...REAL,
        nativeOnly: { gog_library_snapshot: '92.1-04' }
      })
    ).toEqual(
      expect.arrayContaining([
        'gog_library_snapshot is native-only but has a wire constant',
        'gog_library_snapshot is native-only but has a zod tuple',
        'gog_library_snapshot is native-only but has a router arm'
      ])
    )
    // A native-only entry for an op the crate does not list.
    expect(
      parityProblems({ ...REAL, nativeOnly: { gog_nowhere: '92.1-04' } })
    ).toEqual(
      expect.arrayContaining([
        "NATIVE_ONLY_OPS names gog_nowhere, which is not in the crate's ops"
      ])
    )
    // A constant whose op the crate does not list (an op moved back to cli_only_ops).
    wire.set('RUST_GOG_GHOST', 'gog_ghost')
    expect(parityProblems({ ...REAL, wire })).toEqual(
      expect.arrayContaining([
        "RUST_GOG_GHOST (gog_ghost) is not in the crate's ops",
        'RUST_GOG_GHOST has no zod tuple',
        'RUST_GOG_GHOST has no router arm'
      ])
    )
    // A CLI-only op that has a channel.
    expect(
      parityProblems({
        ...REAL,
        cliOnly: [...CLI_ONLY, 'gog_library_snapshot']
      })
    ).toEqual(
      expect.arrayContaining([
        'gog_library_snapshot is CLI-only but has a wire constant'
      ])
    )
    // A router arm for an op the crate does not list.
    expect(parityProblems({ ...REAL, arms: [...ARMS, 'gog_ghost'] })).toEqual(
      expect.arrayContaining([
        "the router arm gog_ghost is not in the crate's ops"
      ])
    )
  })

  it('the arm extractor reads a block-bodied arm (rustfmt wraps a long one), and an arm whose literal names another op is not counted', () => {
    const wrapped =
      'RustInvokeChannel::GogLibrarySnapshot => {\n    gog_dispatch::rpc_gog_op("gog_library_snapshot", args)\n}'
    expect(extractArms(wrapped, OPS)).toEqual(['gog_library_snapshot'])
    // The op literals of two arms swapped: both arms register, neither dispatches its own op.
    const router = [
      'RustInvokeChannel::GogExtraInfo => gog_dispatch::rpc_gog_op("gog_extra_info", args),',
      'RustInvokeChannel::GogExecutable => gog_dispatch::rpc_gog_op("gog_executable", args),'
    ].join('\n')
    const ops = ['gog_extra_info', 'gog_executable']
    expect(extractArms(router, ops).sort()).toEqual([...ops].sort())
    const swapped = router
      .replace('"gog_extra_info"', '"__A__"')
      .replace('"gog_executable"', '"gog_extra_info"')
      .replace('"__A__"', '"gog_executable"')
    expect(swapped).not.toEqual(router)
    expect(() => extractArms(swapped, ops)).toThrow('no Gog arm found')
    expect(extractGogVariants(swapped)).toEqual([
      'gog_executable',
      'gog_extra_info'
    ])
    // A literal that names an op outside `ops` is not counted either, even for its own arm.
    expect(extractArms(router, ['gog_extra_info'])).toEqual(['gog_extra_info'])
  })

  it('removing an arm from a copy of the real router, or hollowing one out, makes the comparison go red', () => {
    const without = routerRs
      .split('\n')
      .filter((line) => !line.includes('RustInvokeChannel::GogLibrarySnapshot'))
      .join('\n')
    expect(without).not.toEqual(routerRs)
    // 98.4-12: one arm is left, so a router without it has none, which the extractor refuses.
    expect(() => extractArms(without, OPS)).toThrow('no Gog arm found')
    const hollow = routerRs.replace(
      /RustInvokeChannel::GogLibrarySnapshot\s*=>\s*\{?\s*gog_dispatch::rpc_gog_op\(\s*"gog_library_snapshot"\s*,\s*args\s*\)\s*\}?/,
      'RustInvokeChannel::GogLibrarySnapshot => Ok(Value::Null)'
    )
    expect(hollow).not.toEqual(routerRs)
    expect(() => extractArms(hollow, OPS)).toThrow('no Gog arm found')
    expect(extractGogVariants(hollow)).toEqual(['gog_library_snapshot'])
  })
})
