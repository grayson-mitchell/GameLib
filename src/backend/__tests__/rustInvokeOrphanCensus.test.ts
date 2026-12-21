/**
 * 98-13 (T-98-38, T-98-39): the rustInvoke orphan census. Every `RUST_*` channel constant exported by
 * `sidecarTransport.ts` is a way for the sidecar to reach a Rust arm, so one with no TypeScript caller left is attack
 * surface and dead wire (the `RUST_INFO_RECENT_ADD` / `RUST_INFO_UMU_GET` shape the 98 cutover found).
 *
 * A constant is live when non-test TypeScript under `src` outside the files that only declare it
 * (`common/types/sidecarTransport.ts`, `common/types/ipc/rustInvoke.ts`, `backend/sidecar/sidecarRpc.ts`,
 * `backend/storeManagers/steam/pollRust/steamPollTypes.ts`) names it, or names its wire string (the steam
 * poll and scan clients type their ops by the literal). Test files, `testUtils` and comments do not count. A constant
 * with no such reference is an orphan and must either be retired or listed in `ORPHANS_OWNED_LATER` with the sub-phase
 * whose TypeScript still has to go before the channel can, and why. A listed entry whose constant has a caller again, or
 * no longer exists, fails too, so the list cannot go stale.
 */
import { readdirSync, readFileSync } from 'fs'
import { join, relative } from 'path'

const SRC = join(__dirname, '..', '..')
const TRANSPORT = join(SRC, 'common', 'types', 'sidecarTransport.ts')

/**
 * The files that only declare the constants: the transport, the zod arg schemas, and the sidecar RPC, which names a
 * channel only in its `UNBOUNDED_RUST_CHANNELS` and `LONG_RUST_CHANNELS` timeout lists. A reference there is not a caller.
 * 98.3-12: `steamPollTypes.ts` joins them. Its `STEAMPOLL_OPS` mirrors the Rust op list wire string by wire string, so it
 * kept every `steampoll_*` channel looking called, sender or not.
 */
const DECLARING_FILES = new Set([
  'common/types/sidecarTransport.ts',
  'common/types/ipc/rustInvoke.ts',
  'backend/sidecar/sidecarRpc.ts',
  'backend/storeManagers/steam/pollRust/steamPollTypes.ts'
])

type Owner = '98.4' | '98.5'

const owned = (
  owner: Owner,
  why: string,
  names: readonly string[]
): Record<string, { owner: Owner; why: string }> =>
  Object.fromEntries(names.map((n) => [n, { owner, why }]))

/**
 * Orphaned channels a later sub-phase retires with the TypeScript it still has to delete. Each names the sub-phase and why
 * the channel outlives 98. Every one had no TypeScript sender before 98-13 ran (the Phase 98 plans' own orphans, and the three
 * `RUST_INFO_*` of the folded todo, were retired there), so none is a way for the sidecar to reach Rust that it uses; the arms
 * stay until the owner deletes the family's remaining TypeScript or, at the latest, 98.5 removes the sidecar and with it every
 * `rustInvoke` channel.
 */
const ORPHANS_OWNED_LATER: Record<string, { owner: Owner; why: string }> = {
  // 98.3-15 (2026-12-21): the sixty-three wires 98.3's cutovers orphaned are retired, so no entry names 98.3 any more.
  // No sender before Phase 98 and no owner's TypeScript left to wait for: 98.5 removes the sidecar, which ends the wire.
  ...owned(
    '98.5',
    'no sender before Phase 98: nothing waits on it, and removing the sidecar (98.5) ends the rustInvoke wire',
    [
      'RUST_HUMBLE_ACTION_OPEN',
      'RUST_HUMBLE_ACTION_POST',
      'RUST_HUMBLE_ACTION_CLOSE',
      'RUST_INFO_WIKI_GET',
      'RUST_STEAMLIB_APPLY_ENRICHMENT',
      'RUST_STEAMLIB_INSTALL_SET',
      'RUST_STEAM_WINDOW_RAISE'
    ]
  ),
  // 98.4-06 (2026-12-21): the wires the TypeScript quit handler alone sent. The handler and its shims are deleted (the quit is
  // `quit_native.rs`, which reads Rust in process), so none has a TypeScript sender; the arms and their schemas stay until
  // 98.4-12 retires the wires with the last of the sidecar's quit-side TypeScript.
  ...owned(
    '98.4',
    'its one sender was the TypeScript quit handler, deleted at 98.4-06: 98.4-12 retires the wire',
    [
      'RUST_STEAMBRIDGE_HELPER_HOSTING',
      'RUST_LAUNCH_TRACKED_KILL_ALL',
      'RUST_LAUNCH_GAMES_RUNNING',
      'RUST_LAUNCH_GAMES_LIST',
      'RUST_DOWNLOADS_IS_RUNNING',
      'RUST_DOWNLOADS_MARK_QUITTING'
    ]
  ),
  // 98.4-08 (2026-12-21): the wires whose one sender was TypeScript 98.4-08 deleted: the Epic, GOG and Amazon routers' library and save
  // calls (`libraryShims.ts`, `saveShims.ts`), the launcher's `launchRun` and the Steam router's `launchShims.ts` (Play and Enrich). The arms and their schemas stay until 98.4-12 retires
  // the wires on both sides.
  ...owned(
    '98.4',
    'its one sender was the TypeScript store router or launcher, deleted at 98.4-08: 98.4-12 retires the wire',
    [
      'RUST_LAUNCH_RUN',
      'RUST_STEAMLAUNCH_PLAY',
      'RUST_STEAMLAUNCH_ENRICH',
      'RUST_LEGENDARY_REFRESH_INSTALLED',
      'RUST_LEGENDARY_GET_INSTALL_INFO',
      'RUST_LEGENDARY_SYNC_SAVES',
      'RUST_GOG_INSTALL_INFO',
      'RUST_GOG_REFRESH_INSTALLED',
      'RUST_GOG_SYNC_SAVES',
      'RUST_NILE_INSTALL_INFO',
      'RUST_NILE_INSTALL_STATE',
      'RUST_NILE_REFRESH_INSTALLED'
    ]
  ),
  // 98.4-09 (2026-12-21): the two wires the sidecar's `frontendReady` handler alone sent: the readopted games' announce
  // (`launchrust/funnel.ts`) and the read-only stores notice. `appShellFlowRegistration.ts` is deleted (`frontend_ready_native.rs`
  // makes both calls in process), so neither has a TypeScript sender; the arms and their schemas stay until 98.4-12 retires the
  // wires on both sides.
  ...owned(
    '98.4',
    'its one sender was the TypeScript frontendReady handler, deleted at 98.4-09: 98.4-12 retires the wire',
    ['RUST_LAUNCH_READOPTED_ANNOUNCE', 'RUST_STORE_READ_ONLY_NOTICE']
  ),
  // 98.4-10 (2026-12-21): the seven login-window wires the TypeScript login seam (`loginSeamRegistration.ts`) alone sent. The seam, the
  // OAuth capture that drove it and the user agent helper are deleted; `oauthCaptureLogin` opens and closes the window in process
  // (`oauth_native.rs`, over the `LoginWindowOpen` and `LoginWindowClose` app ops), and Humble's own Rust sign-in reaches the same
  // `rpc_humble_login_*` functions directly (`humble_login.rs`), so the functions stay and only the rustInvoke wires lose their sender. The
  // arms and their schemas stay until 98.4-12 retires the wires on both sides.
  ...owned(
    '98.4',
    'its one sender was the TypeScript login-window seam, deleted at 98.4-10: 98.4-12 retires the wire',
    [
      'RUST_HUMBLE_LOGIN_OPEN',
      'RUST_HUMBLE_LOGIN_COOKIES',
      'RUST_HUMBLE_LOGIN_COOKIES_FOR_DOMAIN',
      'RUST_HUMBLE_LOGIN_TAKE_EVENTS',
      'RUST_HUMBLE_LOGIN_CLOSE',
      'RUST_HUMBLE_LOGIN_CLEAR_COOKIES',
      'RUST_HUMBLE_LOGIN_CLEAR_STORAGE'
    ]
  ),
  // 98.4-11 (2026-12-21): the four wires whose one sender was a TypeScript boot step or its shim. The boot's `releasesInfoReady` listener
  // (the anticheat status and download) and the wine releases listener (`wineReleasesInfoReady`) and the boot's user reconcile (the Epic
  // signed-in check) are the shell's boot job now (`boot_native.rs`, in process), so no TypeScript sends them; the arms and their schemas
  // stay until 98.4-12 retires the wires on both sides.
  ...owned(
    '98.4',
    'its one sender was a TypeScript boot step, deleted at 98.4-11 (the shell runs the job in process): 98.4-12 retires the wire',
    [
      'RUST_INFO_ANTICHEAT_STATUS',
      'RUST_INFO_ANTICHEAT_DOWNLOAD',
      'RUST_WINE_RELEASES_INFO_READY',
      'RUST_LEGENDARY_IS_LOGGED_IN'
    ]
  ),
  // 98.3-12 (2026-12-21): the poll ops that had no sender before Phase 98 either, unseen until `steamPollTypes.ts`
  // stopped counting as a caller.
  ...owned(
    '98.5',
    'no sender before Phase 98, hidden by the STEAMPOLL_OPS mirror: removing the sidecar (98.5) ends the rustInvoke wire',
    [
      'RUST_STEAMPOLL_BREADCRUMB_INSTALLED_ON_DISK',
      'RUST_STEAMPOLL_ADOPTION_READ',
      'RUST_STEAMPOLL_ADOPTION_UNWATCH',
      'RUST_STEAMPOLL_ADOPTION_WATCH',
      'RUST_STEAMPOLL_BRIDGE_FINALIZED',
      'RUST_STEAMPOLL_HOLD_DISCARD',
      'RUST_STEAMPOLL_HOLD_DRAIN',
      'RUST_STEAMPOLL_INSTALL_CANCEL_DELEGATED',
      'RUST_STEAMPOLL_INSTALL_START',
      'RUST_STEAMPOLL_RUNNING_HOLD',
      'RUST_STEAMPOLL_RUNNING_LAST_APP_ID',
      'RUST_STEAMPOLL_RUNNING_RELEASE',
      'RUST_STEAMPOLL_RUNNING_START',
      'RUST_STEAMPOLL_RUNNING_STOP',
      'RUST_STEAMPOLL_STATUS',
      'RUST_STEAMPOLL_UNINSTALL_START',
      'RUST_STEAMPOLL_UNINSTALL_STOP'
    ]
  )
}

interface Channel {
  name: string
  wire: string
}

/** The one `RUST_` export that names no channel: the `kind` tag of a sidecar frame. */
const NOT_A_CHANNEL = new Set(['RUST_INVOKE_KIND'])

/** The channel constants (`export const RUST_X = 'wire' as const`, on one line or two) in the transport's text. */
function channelConstants(transportText: string): Channel[] {
  return [
    ...transportText.matchAll(
      /^export const (RUST_[A-Z0-9_]+) =\s*'([^']+)' as const/gm
    )
  ]
    .map((m) => ({ name: m[1] as string, wire: m[2] as string }))
    .filter((c) => !NOT_A_CHANNEL.has(c.name))
}

/** Text with block comments, whole-line comments and trailing `//` comments blanked (line count kept). */
function withoutComments(text: string): string {
  return text
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))
    .split('\n')
    .map((line) =>
      line.trimStart().startsWith('//')
        ? ''
        : line.replace(/\s\/\/[^'"`]*$/, '')
    )
    .join('\n')
}

/** The channels no text in `sources` names (by constant or by wire string). */
function findOrphans(
  channels: readonly Channel[],
  sources: readonly string[]
): string[] {
  return channels
    .filter(
      ({ name, wire }) =>
        !sources.some(
          (text) =>
            new RegExp(`\\b${name}\\b`).test(text) ||
            text.includes(`'${wire}'`) ||
            text.includes(`"${wire}"`)
        )
    )
    .map((c) => c.name)
}

/** The orphans with no `owned` entry: what the census fails on. */
function ownerless(
  orphans: readonly string[],
  owned: Readonly<Record<string, unknown>>
): string[] {
  return orphans.filter((n) => !(n in owned))
}

/** The `owned` entries that name no channel, or a channel that has a caller again: a stale allow-list. */
function staleEntries(
  owned: Readonly<Record<string, unknown>>,
  channels: readonly Channel[],
  orphans: readonly string[]
): string[] {
  const names = new Set(channels.map((c) => c.name))
  return Object.keys(owned).filter((n) => !names.has(n) || !orphans.includes(n))
}

function productionSources(): string[] {
  const out: string[] = []
  const walk = (dir: string) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name)
      const rel = relative(SRC, p).split('\\').join('/')
      if (e.isDirectory()) {
        if (e.name !== 'node_modules' && e.name !== '__tests__') walk(p)
      } else if (
        /\.(ts|tsx|cts|mts|js|cjs|mjs)$/.test(e.name) &&
        !/\.(test|spec)\./.test(e.name) &&
        !rel.startsWith('backend/testUtils/') &&
        !DECLARING_FILES.has(rel)
      ) {
        out.push(withoutComments(readFileSync(p, 'utf8')))
      }
    }
  }
  walk(SRC)
  return out
}

describe('rustInvoke orphan census (98-13)', () => {
  const channels = channelConstants(readFileSync(TRANSPORT, 'utf8'))
  const sources = productionSources()
  const orphans = findOrphans(channels, sources)

  it('anti-vacuity: the transport declares channels and the source walk reads files', () => {
    // 98.1-15 (2026-12-19): 250 -> 247, three shortcut channels retired; the census reads 248.
    // 98.1-16 (2026-12-19): 247 -> 245, `wine_valid` and `wine_discover_crossover` retired; the census reads 246.
    // 98.2-02 (2026-12-19): 245 -> 233, twelve launch-path channels retired; the census reads 234.
    // 98.2-02 (2026-12-19): 233 -> 226, seven more retired (library, known-fix, runner call); the census reads 227.
    // 98.2-04 (2026-12-19): 226 -> 223, three Steam game-page action channels retired; the census reads 224.
    // 98.2-04: 223 -> 222, the GOG achievement clear retired; the census reads 223.
    // 98.2-10 (2026-12-19): 222 -> 223, app_uninstall added; the census reads 224.
    // 98.2-11 (2026-12-19): 223 -> 210, the twelve uninstall channels and the notice-sequence
    // channel retired; the census reads 211.
    // 98.2-13 (2026-12-19): 210 -> 202, the eight channels the TS import left unsent retired; the census reads 203.
    // 98.2-16 (2026-12-20): 202 -> 196, the six refresh channels retired; the census reads 197.
    // 98.2-20 (2026-12-20): 196 -> 190, the move, Steam helper and Steam reconcile channels retired; the census reads 191.
    // 98.2-22 (2026-12-20): 190 -> 186, the four update-list channels retired; the census reads 187.
    // 98.2-23 (2026-12-20): 186 -> 182, the four clear-cache channels retired; the census reads 183.
    // 98.3-07 (2026-12-21): 182 -> 181, downloads_run_settled retired; the census reads 182.
    // 98.3-12 (2026-12-21): 181 -> 180, app_uninstall retired; the census reads 181.
    // 98.3-15 (2026-12-21): 181 -> 161, the twenty hand-off, install and update wires owned by 98.3 since Phase 98 retired; the census reads 161.
    // 98.3-15 (2026-12-21): 161 -> 118, the forty-three wires 98.3's cutovers orphaned retired; no entry names 98.3 now. The census reads 118.
    // 98.3-16 (2026-12-21): 118 -> 117, engine_bottle_remove_bridge retired with bridgeBottleLifecycle.ts; the census reads 117.
    // 98.3-16 (2026-12-21): 117 -> 111, the six `steampoll_acf_*` wires `library/acfState.ts` alone sent are retired; the census reads 111.
    expect(channels.length).toBeGreaterThan(110)
    expect(sources.length).toBeGreaterThan(500)
  })

  it('every channel constant has a non-test caller or an ORPHANS_OWNED_LATER entry', () => {
    // An orphan with no owner: retire the channel (constant, schema, unbounded entry, shell arm) or list it with its sub-phase.
    expect({
      ownerless: ownerless(orphans, ORPHANS_OWNED_LATER)
    }).toEqual({ ownerless: [] })
  })

  it('no ORPHANS_OWNED_LATER entry is stale: each names an existing constant that still has no caller', () => {
    const stale = staleEntries(ORPHANS_OWNED_LATER, channels, orphans)
    expect(stale).toEqual([])
  })

  it('every entry names its sub-phase and a reason', () => {
    for (const [name, { owner, why }] of Object.entries(ORPHANS_OWNED_LATER)) {
      expect({ name, owner: /^98\.[3-5]$/.test(owner) }).toEqual({
        name,
        owner: true
      })
      expect({ name, why: why.trim().length > 10 }).toEqual({
        name,
        why: true
      })
    }
  })

  describe('self-tests', () => {
    const planted: Channel[] = [
      { name: 'RUST_PLANTED_ORPHAN', wire: 'planted_orphan' },
      { name: 'RUST_PLANTED_LIVE', wire: 'planted_live' },
      { name: 'RUST_PLANTED_BY_WIRE', wire: 'planted_by_wire' }
    ]

    it('reads one-line and two-line declarations', () => {
      expect(
        channelConstants(
          "export const RUST_A = 'a_b' as const\nexport const RUST_LONG_NAME =\n  'long_name' as const\nexport const RUST_ARR = [\n  RUST_A\n] as const\n"
        )
      ).toEqual([
        { name: 'RUST_A', wire: 'a_b' },
        { name: 'RUST_LONG_NAME', wire: 'long_name' }
      ])
    })

    it('a planted constant with no caller is an orphan; a name or a wire-string caller keeps it live', () => {
      expect(findOrphans(planted, ['const x = RUST_PLANTED_LIVE'])).toEqual([
        'RUST_PLANTED_ORPHAN',
        'RUST_PLANTED_BY_WIRE'
      ])
      expect(
        findOrphans(planted, [
          "call('planted_by_wire')",
          'const x = RUST_PLANTED_LIVE'
        ])
      ).toEqual(['RUST_PLANTED_ORPHAN'])
    })

    it('a longer name does not keep a shorter one live, and comments do not count', () => {
      expect(
        findOrphans(
          [{ name: 'RUST_PLANTED_ORPHAN', wire: 'planted_orphan' }],
          [withoutComments('const x = RUST_PLANTED_ORPHAN_MORE')]
        )
      ).toEqual(['RUST_PLANTED_ORPHAN'])
      expect(
        findOrphans(planted.slice(0, 1), [
          withoutComments(
            '// RUST_PLANTED_ORPHAN\n/* RUST_PLANTED_ORPHAN */\nconst y = 1 // RUST_PLANTED_ORPHAN\n'
          )
        ])
      ).toEqual(['RUST_PLANTED_ORPHAN'])
    })

    it('a planted orphan with no entry fails the census', () => {
      expect(
        ownerless(['RUST_PLANTED_ORPHAN', 'RUST_PLANTED_OWNED'], {
          RUST_PLANTED_OWNED: 1
        })
      ).toEqual(['RUST_PLANTED_ORPHAN'])
    })

    it('a planted entry whose constant has a caller, or no longer exists, is stale', () => {
      const orphansNow = findOrphans(planted, ['RUST_PLANTED_LIVE'])
      expect(
        staleEntries(
          { RUST_PLANTED_LIVE: 1, RUST_GONE: 1, RUST_PLANTED_ORPHAN: 1 },
          planted,
          orphansNow
        )
      ).toEqual(['RUST_PLANTED_LIVE', 'RUST_GONE'])
    })
  })
})
