/**
 * Phase 91 (plan 91-19, README section 3 item 5), extended by 91.1-12: the gamelib-legendary `OPS` (the ops with an app channel),
 * the `RUST_LEGENDARY_*` channel wire names, their zod argument tuples and the shell's `RustInvokeChannel::Legendary*` arms must not
 * drift. An op in `OPS` has all four; an op in `CLI_ONLY_OPS` has none of them until its own plan gives it a channel. Each
 * channel's timeout class (bounded or unbounded) is a recorded decision, compared both ways with the sidecar's
 * `UNBOUNDED_RUST_CHANNELS`, so a channel added without one fails. Static reads only, no spawn.
 *
 * An arm counts only when its right-hand side dispatches the arm's own op (91.1-23): a dedicated `legendary_dispatch::rpc_<op>(args)`,
 * or the shared `legendary_dispatch::rpc_legendary_op("<op>", args)` whose string literal equals the arm's snake name and is in `OPS`.
 * Registration alone is not wiring.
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
const libraryRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-legendary/src/library.rs'),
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
 * The snake-case names of the `RustInvokeChannel::Legendary*` arms whose right-hand side dispatches the arm's own op, on one line or
 * (when rustfmt wraps a long one) in a block: `legendary_dispatch::rpc_<name>(args)` (the handler named for the arm), or the shared
 * `legendary_dispatch::rpc_legendary_op("<op>", args)` whose literal equals the arm's name and is one of `ops`. Any other right-hand
 * side (a handler or a literal of another op) is not counted, so the comparison with `OPS` goes red.
 */
function extractArms(router: string, ops: readonly string[] = OPS): string[] {
  const arms: string[] = []
  for (const m of router.matchAll(
    /RustInvokeChannel::(Legendary[A-Za-z0-9]*)\s*=>\s*\{?\s*legendary_dispatch::(?:rpc_legendary_op\(\s*"(\w+)"\s*,\s*args\s*,?\s*\)|rpc_(\w+)\(args\))/g
  )) {
    const arm = pascalToSnake(defined(m[1], 'arm variant'))
    if (m[2] !== undefined) {
      // The shared handler: counted only for the arm's own op, and only an op that is listed.
      if (m[2] === arm && ops.includes(arm)) arms.push(arm)
    } else {
      // The arm, the generated variant and the handler share one name.
      expect(defined(m[3], 'handler name')).toBe(arm)
      arms.push(arm)
    }
  }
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

/** The seconds of `pub const LIBRARY_INIT_TIMEOUT: Duration = Duration::from_secs(N)` in library.rs. */
function libraryInitTimeoutSeconds(source: string): number {
  const m = /pub const LIBRARY_INIT_TIMEOUT:[^=]*=[^;]*from_secs\((\d+)\)/.exec(
    stripLineComments(source)
  )
  if (!m) throw new Error('LIBRARY_INIT_TIMEOUT not found')
  return Number(defined(m[1], 'seconds'))
}

/** The milliseconds of `RUST_INVOKE_TIMEOUT_MS = N` in sidecarRpc.ts (underscores allowed). */
function rustInvokeCapMs(source: string): number {
  const m = /const RUST_INVOKE_TIMEOUT_MS\s*=\s*([\d_]+)/.exec(source)
  if (!m) throw new Error('RUST_INVOKE_TIMEOUT_MS not found')
  return Number(defined(m[1], 'cap').replace(/_/g, ''))
}

/**
 * How many times the crate's source (comments cut) makes the bounded `library_init` call `init_and_sweep_bounded(ctx,
 * library::LIBRARY_INIT_TIMEOUT)`. The count is read over the whole source, so it does not depend on the router's indentation, a
 * nested `match` or the arm moving into a helper (IN-05 of the 91.1 review); whitespace and a trailing comma inside the call
 * are free, because rustfmt wraps a long call.
 */
function libraryInitBoundedCalls(source: string): number {
  return (
    stripLineComments(source).match(
      /init_and_sweep_bounded\(\s*ctx,\s*library::LIBRARY_INIT_TIMEOUT\s*,?\s*\)/g
    ) ?? []
  ).length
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
 *   - games_list reads the Rust library state in memory (91.1-23).
 *   - change_install_path (91.1-23): runs a legendary command to its end.
 *   - sync_saves (91.1-23): uploads or downloads save files.
 *   - import (91.1-23): verifies an imported folder.
 *   - move_install (91.1-23): copies a whole install.
 *   - uninstall (91.1-23): deletes an install's files.
 *   - repair (91.1-23): verifies and re-downloads an install.
 *   - force_uninstall (91.1-23): `--keep-files` removes the record only.
 *   - apply_mac_arch (91.1-23): an in-memory write and a store write.
 *   - extra_info (91.1-26, G-91.1-4): up to three sequential HTTP fetches (product slug, store-content API, GraphQL sandbox).
 *   - launch_options (91.1-26, G-91.1-4): the cached install info, else `legendary info` up to four times, each a network call.
 *   - list_updateable (91.1-26, G-91.1-4): runs a network update check.
 *   - get_install_info (91.1-26, G-91.1-4): `legendary info` up to four times (a manifest-less answer is asked for again three times).
 *   - game_info (91.1-23): reads one metadata file.
 *   - refresh_installed (91.1-23): reads two files.
 *   - refresh (91.1-26, G-91.1-4): legendary's account list, then every title's metadata for the whole account; a fresh sign-in is the slow case.
 *   - clear_cache (91.2-10, research gap 2): three store clears, no child.
 *   - cleanup (91.2-10, research gap 2): runs `legendary cleanup`, which the TS ran fire-and-forget with no timeout; Rust bounds its silence (D-51's idle bound).
 *   - library_init (91.1-23, 91.1-26): stays bounded because Rust bounds its init and sweep at `LIBRARY_INIT_TIMEOUT` (45 s), inside the cap.
 */
const TIMEOUT_CLASS: Readonly<Record<string, 'bounded' | 'unbounded'>> = {
  RUST_LEGENDARY_SYNC_SAVES: 'unbounded',
  RUST_LEGENDARY_CLEAR_CACHE: 'bounded',
  RUST_LEGENDARY_CLEANUP: 'unbounded',
  RUST_LEGENDARY_IMPORT: 'unbounded',
  RUST_LEGENDARY_MOVE_INSTALL: 'unbounded',
  RUST_LEGENDARY_UNINSTALL: 'unbounded',
  RUST_LEGENDARY_REPAIR: 'unbounded',
  RUST_LEGENDARY_FORCE_UNINSTALL: 'bounded',
  RUST_LEGENDARY_APPLY_MAC_ARCH: 'bounded',
  RUST_LEGENDARY_LIST_UPDATEABLE: 'unbounded',
  RUST_LEGENDARY_GET_INSTALL_INFO: 'unbounded',
  RUST_LEGENDARY_REFRESH_INSTALLED: 'bounded',
  RUST_LEGENDARY_REFRESH: 'unbounded',
  RUST_LEGENDARY_LIBRARY_INIT: 'bounded',
  RUST_LEGENDARY_GAMES_LIST: 'bounded',
  RUST_LEGENDARY_INSTALL: 'unbounded',
  RUST_LEGENDARY_IS_LOGGED_IN: 'bounded',
  RUST_LEGENDARY_LIBRARY_SNAPSHOT: 'bounded',
  RUST_LEGENDARY_UPDATE: 'unbounded'
}

/**
 * Ops in `OPS` that have no `rustInvoke` channel by design: the shell's sign-in owner calls them in process (`signin_dispatch.rs`), and
 * the native game channels call four more (98-13).
 * `legendary_probe` lost its channel in 92.3-19, when the TypeScript sign-in probe pass that called it was deleted. Such an op has no
 * wire constant, tuple or router arm.
 */
const IN_PROCESS_ONLY_OPS: readonly string[] = [
  'legendary_probe',
  // 98-13: native since 98-11 and 98-12 (the game page's extra info, launch options and info reads, and change-install-path); the shell
  // calls each in process (`game_native.rs`), and no TypeScript sends them, so their `rustInvoke` channels are retired.
  'legendary_change_install_path',
  'legendary_extra_info',
  'legendary_game_info',
  'legendary_launch_options'
]

const OPS = extractConst(libRs, 'OPS')
const OPS_WITH_CHANNEL = OPS.filter((op) => !IN_PROCESS_ONLY_OPS.includes(op))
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
    expect([...WIRE.values()].sort()).toEqual([...OPS_WITH_CHANNEL].sort())
    expect([...ARMS].sort()).toEqual([...OPS_WITH_CHANNEL].sort())
  })

  it('every Legendary variant of the router is an arm that dispatches its own op (no native or stray arm)', () => {
    expect(extractLegendaryVariants(routerRs)).toEqual([...ARMS].sort())
  })

  it('every OPS op has a wire constant, a zod tuple and a router arm; no CLI-only op has any of them', () => {
    const wires = [...WIRE.values()]
    const tupleChannels = Object.keys(rustInvokeArgs)
    for (const op of IN_PROCESS_ONLY_OPS) {
      expect(OPS).toContain(op)
      expect({ op, wire: wires.includes(op) }).toEqual({ op, wire: false })
      expect({ op, tuple: tupleChannels.includes(op) }).toEqual({
        op,
        tuple: false
      })
      expect({ op, arm: ARMS.includes(op) }).toEqual({ op, arm: false })
    }
    for (const op of OPS_WITH_CHANNEL) {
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

  it("library_init's Rust bound ends inside the sidecar's generic rustInvoke cap (G-91.1-4)", () => {
    const secs = libraryInitTimeoutSeconds(libraryRs)
    const capMs = rustInvokeCapMs(sidecarRpcTs)
    expect(secs * 1000).toBeLessThan(capMs)
    expect(TIMEOUT_CLASS.RUST_LEGENDARY_LIBRARY_INIT).toBe('bounded')
    expect(libraryInitBoundedCalls(libRs)).toBe(1)
  })

  it('the library_init bound extractors throw on a source with nothing to find', () => {
    expect(() => libraryInitTimeoutSeconds('')).toThrow(
      /LIBRARY_INIT_TIMEOUT not found/
    )
    expect(() => rustInvokeCapMs('')).toThrow(
      /RUST_INVOKE_TIMEOUT_MS not found/
    )
    // The bounded call is counted, so a source without it fails the "exactly once" check instead of throwing.
    expect(libraryInitBoundedCalls('')).toBe(0)
  })

  it('the bounded library_init call is found at any indentation and wrapping, and a second call or a commented one is counted for what it is (IN-05)', () => {
    const call = 'init_and_sweep_bounded(ctx, library::LIBRARY_INIT_TIMEOUT)'
    expect(libraryInitBoundedCalls(`        ${call}\n`)).toBe(1)
    expect(libraryInitBoundedCalls(`${call}`)).toBe(1)
    expect(
      libraryInitBoundedCalls(
        '                init_and_sweep_bounded(\n                    ctx,\n                    library::LIBRARY_INIT_TIMEOUT,\n                )'
      )
    ).toBe(1)
    expect(libraryInitBoundedCalls(`${call}\n${call}`)).toBe(2)
    expect(libraryInitBoundedCalls(`// ${call}`)).toBe(0)
    expect(
      libraryInitBoundedCalls(
        'init_and_sweep_bounded(ctx, library::OTHER_TIMEOUT)'
      )
    ).toBe(0)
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

  it('the arm extractor reads the shared rpc_legendary_op form, and an arm whose literal names another op is not counted', () => {
    const router = [
      'RustInvokeChannel::LegendaryGamesList => {',
      '    legendary_dispatch::rpc_legendary_op("legendary_games_list", args)',
      '}',
      'RustInvokeChannel::LegendaryRepair => legendary_dispatch::rpc_legendary_op("legendary_repair", args),'
    ].join('\n')
    const ops = ['legendary_games_list', 'legendary_repair']
    expect(extractArms(router, ops).sort()).toEqual(ops)
    // The op literals of two arms swapped: both arms register, neither dispatches its own op.
    const swapped = router
      .replace('"legendary_games_list"', '"__A__"')
      .replace('"legendary_repair"', '"legendary_games_list"')
      .replace('"__A__"', '"legendary_repair"')
    expect(swapped).not.toEqual(router)
    expect(() => extractArms(swapped, ops)).toThrow('no Legendary arm found')
    expect(extractLegendaryVariants(swapped)).toEqual([
      'legendary_games_list',
      'legendary_repair'
    ])
    // A literal that names an op outside `OPS` is not counted either, even for its own arm.
    expect(() => extractArms(router, ['legendary_games_list'])).not.toThrow()
    expect(extractArms(router, ['legendary_games_list'])).toEqual([
      'legendary_games_list'
    ])
  })

  it('swapping the op literals of two shared-rpc arms in a copy of the real router makes the comparison go red', () => {
    const literals = [
      ...routerRs.matchAll(/rpc_legendary_op\(\s*"(\w+)"\s*,\s*args/g)
    ].map((m) => defined(m[1], 'literal'))
    expect(literals.length).toBeGreaterThanOrEqual(2)
    const [a, b] = [defined(literals[0], 'a'), defined(literals[1], 'b')]
    const swapped = routerRs
      .replace(`"${a}"`, '"__SWAP__"')
      .replace(`"${b}"`, `"${a}"`)
      .replace('"__SWAP__"', `"${b}"`)
    expect(swapped).not.toEqual(routerRs)
    expect([...extractArms(swapped)].sort()).not.toEqual([...OPS].sort())
  })
})

/**
 * 97.1-11 (D-15): the one non-legendary channel whose ceiling is recorded here, beside the legendary ones, because the same
 * both-ways comparison guards it. `steambridge_drm_prefetch` runs the DRM downloads (the component 300 s, the runner clone's `cp` up
 * to 900 s, the Valve client 600 s) and so is `unbounded`: a finite TS ceiling would reject while Rust carried on. Rust bounds each
 * step and the op holds a `steambridge-drm` shutdown registrant.
 */
describe('steambridge_drm_prefetch ceiling (97.1-11)', () => {
  it('is on the rustInvoke allowlist, the steambridge channel list and the argument schemas', () => {
    expect(transport.RUST_STEAMBRIDGE_DRM_PREFETCH).toBe(
      'steambridge_drm_prefetch'
    )
    expect(transport.RUST_INVOKE_CHANNELS as readonly string[]).toContain(
      'steambridge_drm_prefetch'
    )
    expect(transport.RUST_STEAMBRIDGE_CHANNELS as readonly string[]).toContain(
      'steambridge_drm_prefetch'
    )
    expect(Object.keys(rustInvokeArgs)).toContain('steambridge_drm_prefetch')
  })

  it('is recorded unbounded: the sidecar lists it, with its numbered note', () => {
    expect(extractUnbounded(sidecarRpcTs)).toContain(
      'RUST_STEAMBRIDGE_DRM_PREFETCH'
    )
    expect(sidecarRpcTs).toContain(
      'Forty-fourth (Phase 97.1, 97.1-11, D-15): `steambridge_drm_prefetch`'
    )
  })

  it('the shell routes the channel to its own handler', () => {
    expect(routerRs).toMatch(
      /RustInvokeChannel::SteambridgeDrmPrefetch\s*=>\s*rpc_steambridge_drm_prefetch\(args\)/
    )
  })
})
