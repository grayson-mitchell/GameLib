/**
 * Phase 91 (plan 91-19, README section 3 item 5), extended by 91.1-12: the gamelib-legendary `OPS` (the ops with an app channel),
 * the `RUST_LEGENDARY_*` channel wire names and their zod argument tuples must not drift. An op in `OPS` has all three; an op in
 * `CLI_ONLY_OPS` has none of them until its own plan gives it a channel. Each channel's timeout class (bounded or unbounded) is a
 * recorded decision, compared both ways with the sidecar's `UNBOUNDED_RUST_CHANNELS`, so a channel added without one fails.
 * Phase 98.5 deleted the shell's router arms, and their pins here. Static reads only, no spawn.
 *
 * Each extractor is proved able to fail: it throws on a source with nothing to find.
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { defined } from 'backend/testUtils/indexed'
import * as transport from '../../common/types/sidecarTransport'
import { rustInvokeArgs } from '../../common/types/ipc/rustInvoke'

const ROOT = join(__dirname, '..', '..', '..')
const libRs = readFileSync(
  join(ROOT, 'src-tauri/crates/gamelib-legendary/src/lib.rs'),
  'utf8'
)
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
 *   - change_install_path (91.1-23): runs a legendary command to its end.
 *   - sync_saves (91.1-23): uploads or downloads save files.
 *   - import (91.1-23): verifies an imported folder.
 *   - move_install (91.1-23): copies a whole install.
 *   - repair (91.1-23): verifies and re-downloads an install.
 *   - extra_info (91.1-26, G-91.1-4): up to three sequential HTTP fetches (product slug, store-content API, GraphQL sandbox).
 *   - launch_options (91.1-26, G-91.1-4): the cached install info, else `legendary info` up to four times, each a network call.
 *   - list_updateable (91.1-26, G-91.1-4): runs a network update check.
 *   - get_install_info (91.1-26, G-91.1-4): `legendary info` up to four times (a manifest-less answer is asked for again three times).
 *   - game_info (91.1-23): reads one metadata file.
 *   - refresh_installed (91.1-23): reads two files.
 */
const TIMEOUT_CLASS: Readonly<Record<string, 'bounded' | 'unbounded'>> = {
  // 98.4-12: `sync_saves`, `get_install_info`, `refresh_installed` and `is_logged_in` are retired as channels (the quit, boot and link
  // paths call them in process), so the one channel left is the boot pull.
  RUST_LEGENDARY_LIBRARY_SNAPSHOT: 'bounded'
}

/**
 * Ops in `OPS` that have no `rustInvoke` channel by design: the shell's sign-in owner calls them in process (`signin_dispatch.rs`), and
 * the native game channels call four more (98-13), and 98.2-02 retired three whose channel had no sender.
 * `legendary_probe` lost its channel in 92.3-19, when the TypeScript sign-in probe pass that called it was deleted. Such an op has no
 * wire constant or tuple.
 */
const IN_PROCESS_ONLY_OPS: readonly string[] = [
  'legendary_probe',
  // 98.2-13: the import is native; `import_native.rs` calls the op in process.
  'legendary_import',
  // 98-13: native since 98-11 and 98-12 (the game page's extra info, launch options and info reads, and change-install-path); the shell
  // calls each in process (`game_native.rs`), and no TypeScript sends them, so their `rustInvoke` channels are retired.
  'legendary_change_install_path',
  'legendary_extra_info',
  'legendary_game_info',
  'legendary_launch_options',
  // 98.2-02 (2026-12-19): no sidecar sender; `legendary_native.rs` calls it in process.
  'legendary_games_list',
  // 98.2-02 (2026-12-19): no sidecar sender and no caller by op name. The shell's boot init and arch sweep call the crate's library
  // functions in process (`legendary_dispatch.rs`); the crate ops stay, and its own golden tests run them.
  'legendary_apply_mac_arch',
  // 98.2-11 (2026-12-19): uninstall is native. `uninstall_native.rs` calls the op in process, and the launch hook calls the
  // force-uninstall in process; neither has a TypeScript sender.
  'legendary_uninstall',
  'legendary_force_uninstall',
  // 98.2-16: the library refresh is native; `refresh_native.rs` calls the op in process.
  'legendary_refresh',
  // 98.2-20: moveInstall is native; `move_native.rs` calls the op in process.
  'legendary_move_install',
  // 98.2-22: the update check is native; `updates_native.rs` calls the op in process.
  'legendary_list_updateable',
  'legendary_library_init',
  // 98.2-23: clearCache is native; `clear_cache_native.rs` calls both ops in process.
  'legendary_clear_cache',
  'legendary_cleanup',
  // 98.3-15: the download queue runs the install and the update in process (`downloads_runners.rs`); their channels are retired.
  'legendary_install',
  'legendary_update',
  // 98.3-15: Verify is the native `repair` channel, run in process by `game_control_native`; its channel is retired.
  'legendary_repair',
  // 98.4-12: the four ops whose one sender was TypeScript 98.4 deleted. The boot job asks `is_logged_in` and the sign-in owner does too
  // (`boot_native.rs`, `signin_dispatch.rs`); the other three have no caller by op name left, and the crate keeps them for its own goldens.
  'legendary_get_install_info',
  'legendary_is_logged_in',
  'legendary_refresh_installed',
  'legendary_sync_saves'
]

const OPS = extractConst(libRs, 'OPS')
const OPS_WITH_CHANNEL = OPS.filter((op) => !IN_PROCESS_ONLY_OPS.includes(op))
const CLI_ONLY = extractConst(libRs, 'CLI_ONLY_OPS')
const WIRE = extractWireNames(transport)

describe('legendary channel parity (91-19, D-12)', () => {
  it('anti-vacuity: each extractor found the known names and throws on a source with none', () => {
    expect(OPS).toEqual(
      expect.arrayContaining(['legendary_install', 'legendary_update'])
    )
    expect(CLI_ONLY.length).toBeGreaterThanOrEqual(1)
    expect([...WIRE.values()]).toEqual(
      expect.arrayContaining(['legendary_library_snapshot'])
    )
    expect(() => extractConst('nothing here', 'OPS')).toThrow('OPS not found')
    expect(() => extractWireNames({ RUST_OTHER: 'x' })).toThrow(
      'no RUST_LEGENDARY_ constant found'
    )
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

  it('OPS equals the RUST_LEGENDARY_* wire names', () => {
    expect([...WIRE.values()].sort()).toEqual([...OPS_WITH_CHANNEL].sort())
  })

  it('every OPS op has a wire constant and a zod tuple; no CLI-only op has either', () => {
    const wires = [...WIRE.values()]
    const tupleChannels = Object.keys(rustInvokeArgs)
    for (const op of IN_PROCESS_ONLY_OPS) {
      expect(OPS).toContain(op)
      expect({ op, wire: wires.includes(op) }).toEqual({ op, wire: false })
      expect({ op, tuple: tupleChannels.includes(op) }).toEqual({
        op,
        tuple: false
      })
    }
    for (const op of OPS_WITH_CHANNEL) {
      expect({ op, wire: wires.includes(op) }).toEqual({ op, wire: true })
      expect({ op, tuple: tupleChannels.includes(op) }).toEqual({
        op,
        tuple: true
      })
    }
    for (const op of CLI_ONLY) {
      expect({ op, wire: wires.includes(op) }).toEqual({ op, wire: false })
      expect({ op, tuple: tupleChannels.includes(op) }).toEqual({
        op,
        tuple: false
      })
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

  it('the legendary_library_init op runs its init and sweep under the one bound (G-91.1-4)', () => {
    // 98.2-02: its sidecar channel is retired, so there is no longer a rustInvoke cap for the bound to end inside.
    expect(libraryInitBoundedCalls(libRs)).toBe(1)
    // A source without the call fails the "exactly once" check.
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

  it('the timeout comparison goes red for a new constant', () => {
    // A channel constant added without a recorded decision is not in `TIMEOUT_CLASS`.
    expect(Object.keys(TIMEOUT_CLASS).sort()).not.toEqual(
      [...WIRE.keys(), 'RUST_LEGENDARY_NEW'].sort()
    )
  })
})

// 98.3-15 (2026-12-21): the `steambridge_drm_prefetch` ceiling block (97.1-11) is gone with its channel; the shell prefetches the DRM components in process.
