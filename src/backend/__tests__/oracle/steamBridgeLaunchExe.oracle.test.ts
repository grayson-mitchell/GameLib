/**
 * The Steam bridge launch-exe oracle (Phase 95-06, D-14): the golden/launch_exe family the Rust
 * `gamelib-steambridge` launch-target resolution is held to, for every caller (install, update, uninstall,
 * launch, direct launch, the Refresh backfill).
 *
 * Drives the real `launchTarget.ts` (`resolveBridgeLaunchExe`, `backfillBridgeLaunchTargets`,
 * `resolveBridgeLaunchWorkingDir`, `containWorkingDir`) over the real anonymous PICS source and the real
 * session shim, a real Steam metadata store (a real StoreRoot over the fake HOME, with the disk sink) and
 * a seeded bridge bottle, so the installdir sanitiser and the path join run against real directories. The
 * Rust seam is scripted per step with what the Rust owner answers: `steamcm_anon_product_info` (the
 * anonymous read), `steamsvc_session_acquire_open` (the open-session lease), `steamcm_product_info` (the
 * lease's read) and `steamcm_session_release`, each recorded in the step's `rust`; an unscripted channel
 * rejects by name and is recorded as such. Each step records the answer (a path, a count or `null` for
 * `undefined`), the stored entry, its compact text, the store file's text and the store writes it made.
 * Cases:
 *  - every resolution arm: offline with a stored target (no channel call), the anonymous answer, anonymous
 *    `public_only` (and `missingToken`) falling to an open session, no session falling to the stored
 *    target, a failing channel at each stage, and nothing anywhere (`null`);
 *  - the launch-target write: only after a PICS answer that carries an installdir, never for a stored or
 *    offline answer, never for an identical target;
 *  - the PICS entry choice: a windows `oslist` over an untagged entry, a single untagged entry, a mac or
 *    linux tagged entry never taken, `betakey` entries skipped (and an entry naming the public branch
 *    applying), `type: default` preferred inside a tier, an entry with no executable skipped, the first
 *    match winning by numeric key;
 *  - the installdir denylist (no path is ever returned for a denylisted or escaping installdir), a blank
 *    installdir's fallback folder, the backslash executable split, and a non-numeric app id;
 *  - `containWorkingDir` and `resolveBridgeLaunchWorkingDir`;
 *  - `backfillBridgeLaunchTargets`: only ids missing a target, one bulk read, the recorded count, a failed
 *    bulk read answering 0.
 * Every scripted reply sits in the step's `input.scripted` and the starting entry in `seed.stores`, so the
 * Rust replay rebuilds the same case from the golden alone. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records
 * from the TS (write mode exists here, never from Rust); the default run recomputes and compares byte for
 * byte. Every case runs on a fresh fake HOME.
 */
import { mkdirSync, readFileSync } from 'fs'
import { join } from 'path'
import {
  backfillBridgeLaunchTargets,
  containWorkingDir,
  resolveBridgeLaunchExe,
  resolveBridgeLaunchWorkingDir
} from 'backend/storeManagers/steam/bridge/launchTarget'
import { createAnonymousPicsSource } from 'backend/storeManagers/steam/session/anonPics'
import { createRustCmClient } from 'backend/storeManagers/steam/session/leaseClient'
import { createSteamSessionShim } from 'backend/storeManagers/steam/session/sessionShim'
import { createSteamStores } from 'backend/storeManagers/steam/stores'
import { createStoreRegistry } from 'backend/stores/storeRegistry'
import type { StoreFrame } from 'backend/stores/storeFrames'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { seedBridgeBottle } from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'launch_exe'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The
 * recorded count is the floor.
 */
const LAUNCH_EXE_FLOOR = 59

/** A synthetic app id and folder name, never a real title (a case that localises a live item names its own). */
const APP = '1000000'
const INSTALLDIR = 'SyntheticGame'

type Json = Record<string, unknown>

const BASE_ENTRY: Json = {
  art_cover: '',
  art_square: '',
  extra: { reqs: [] },
  platformsCaptured: true,
  mac_arch: '64',
  mac_arch_source: 'macho'
}

const STORED: Json = { executable: 'Stored.exe', installdir: INSTALLDIR }
const withStored = (target: Json = STORED): Json => ({
  ...BASE_ENTRY,
  bridge: { launchTarget: target }
})

/** The lease a Rust open session would answer (a synthetic SteamID64 in the 76561190 block). */
const LEASE = {
  ok: true,
  leaseId: 7,
  steamId: '76561190000000001',
  licenses: []
}

// ---------------------------------------------------------------------------------------------
// The scripted Rust answers
// ---------------------------------------------------------------------------------------------

/** A scripted reply, or a transport rejection (`{ reject: message }`). */
type Reply = unknown

interface Scripted {
  anon?: Reply
  acquireOpen?: Reply
  product?: Reply
  release?: Reply
}

const CHANNELS: Record<keyof Scripted, string> = {
  anon: 'steamcm_anon_product_info',
  acquireOpen: 'steamsvc_session_acquire_open',
  product: 'steamcm_product_info',
  release: 'steamcm_session_release'
}

interface LaunchEntry {
  executable?: string
  workingdir?: string
  type?: string
  config?: { oslist?: string; betakey?: string }
}

const appinfo = (
  entries: Record<string, LaunchEntry>,
  installdir: string | null = INSTALLDIR
): Json => ({
  config: {
    ...(installdir === null ? {} : { installdir }),
    launch: entries
  }
})

/** `{ ok: true, result }` over one app's PICS entry. */
const pics = (appId: string, entry: Json | null, extra: Json = {}): Json => ({
  ok: true,
  result: {
    apps: entry === null ? {} : { [appId]: { ...entry, ...extra } },
    packages: {},
    unknownApps: [],
    unknownPackages: []
  }
})

const win = (executable: string, more: LaunchEntry = {}): LaunchEntry => ({
  executable,
  config: { oslist: 'windows' },
  ...more
})
const untagged = (executable: string, more: LaunchEntry = {}): LaunchEntry => ({
  executable,
  ...more
})

/** An answer carrying one Windows launch entry (the common case). */
const answer = (
  appId: string,
  executable = 'Game.exe',
  installdir: string | null = INSTALLDIR
): Json =>
  pics(appId, { appinfo: appinfo({ '0': win(executable) }, installdir) })

/** The anonymous answer for a license-gated app: a `public_only` subset with no `config`. */
const publicOnly = (appId: string): Json =>
  pics(appId, { appinfo: { public_only: 1 } })

const productFor = (appId: string, executable = 'Game.exe'): Json =>
  answer(appId, executable)

// ---------------------------------------------------------------------------------------------
// The case runner's context
// ---------------------------------------------------------------------------------------------

interface Ctx {
  p: SteamBridgeOracleProfile
  appId: string
  /** Records a step with the entry, the file and the store writes after it. */
  step(op: string, input: unknown, result: unknown): void
  resolve(
    scripted: Scripted,
    over?: { appId?: string; offline?: boolean }
  ): Promise<string | undefined>
  backfill(
    appIds: string[],
    scripted: Scripted,
    reader?: boolean
  ): Promise<number>
  workingDir(appId?: string): string | undefined
  contain(workingdir: string | undefined): string | undefined
}

interface LaunchCase {
  id: string
  tag?: GateTag
  appId?: string
  installdir?: string
  /** The entry the case starts from: absent means `BASE_ENTRY`, `null` means no entry at all. */
  seed?: Json | null
  run(ctx: Ctx): Promise<void> | void
}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

/** Entries a PICS answer carries under one app (a convenience for the entry-choice cases). */
const choice = (
  entries: Record<string, LaunchEntry>,
  installdir: string | null = INSTALLDIR
): Scripted => ({ anon: pics(APP, { appinfo: appinfo(entries, installdir) }) })

const CASES: LaunchCase[] = [
  // ----- the resolution arms -----------------------------------------------------------------
  {
    id: 'launch_exe--offline-stored-target-no-channel-call',
    seed: withStored(),
    run: async (c) => {
      // Offline at launch with a stored target: no CM connect, no rust call at all.
      await c.resolve({}, { offline: true })
    }
  },
  {
    id: 'launch_exe--offline-stored-target-with-a-working-dir',
    seed: withStored({ ...STORED, workingdir: 'Bin' }),
    run: async (c) => {
      await c.resolve({}, { offline: true })
      c.step('resolveBridgeLaunchWorkingDir', { appId: APP }, c.workingDir())
    }
  },
  {
    id: 'launch_exe--offline-without-a-stored-target-falls-to-the-anonymous-read',
    run: async (c) => {
      await c.resolve({ anon: answer(APP, 'Game.exe') }, { offline: true })
    }
  },
  {
    id: 'launch_exe--anonymous-answer-writes-the-launch-target',
    run: async (c) => {
      await c.resolve({ anon: answer(APP, 'Game.exe') })
    }
  },
  {
    id: 'launch_exe--avernum6-206060-untagged-single-entry-anonymous-answer',
    tag: 'verified-reinstall',
    appId: '206060',
    installdir: 'Avernum 6',
    run: async (c) => {
      // The Avernum shape (D-UAT-24-03): one launch entry with no oslist at all.
      await c.resolve({
        anon: pics('206060', {
          appinfo: appinfo({ '0': untagged('Avernum 6.exe') }, 'Avernum 6')
        })
      })
    }
  },
  {
    id: 'launch_exe--anonymous-answer-same-target-already-stored-no-write',
    seed: withStored({ executable: 'Game.exe', installdir: INSTALLDIR }),
    run: async (c) => {
      await c.resolve({ anon: answer(APP, 'Game.exe') })
    }
  },
  {
    id: 'launch_exe--anonymous-answer-replaces-a-different-stored-target',
    seed: withStored(),
    run: async (c) => {
      await c.resolve({ anon: answer(APP, 'Game.exe') })
    }
  },
  {
    id: 'launch_exe--anonymous-public-only-open-session-answers',
    run: async (c) => {
      // A license-gated app: the anonymous subset has no config, the already-open session answers, then releases.
      await c.resolve({
        anon: publicOnly(APP),
        acquireOpen: LEASE,
        product: productFor(APP, 'Licensed.exe'),
        release: {}
      })
    }
  },
  {
    id: 'launch_exe--anonymous-missing-token-treated-as-public-only',
    run: async (c) => {
      await c.resolve({
        anon: pics(
          APP,
          { appinfo: appinfo({ '0': win('Anon.exe') }) },
          { missingToken: true }
        ),
        acquireOpen: LEASE,
        product: productFor(APP, 'Licensed.exe'),
        release: {}
      })
    }
  },
  {
    id: 'launch_exe--anonymous-public-only-flag-spellings',
    run: async (c) => {
      // `public_only` as the number 1, the string "1" and the boolean true all count; "0" and 0 do not.
      for (const flag of [1, '1', true]) {
        await c.resolve({
          anon: pics(APP, {
            appinfo: { ...appinfo({ '0': win('Anon.exe') }), public_only: flag }
          }),
          acquireOpen: { ok: false }
        })
      }
      await c.resolve({
        anon: pics(APP, {
          appinfo: { ...appinfo({ '0': win('Anon.exe') }), public_only: 0 }
        })
      })
    }
  },
  {
    id: 'launch_exe--anonymous-public-only-no-open-session-falls-to-the-stored-target',
    seed: withStored(),
    run: async (c) => {
      // `{ok:false}` is a refusal: no lease, nothing to release; the stored target answers and writes nothing.
      await c.resolve({ anon: publicOnly(APP), acquireOpen: { ok: false } })
    }
  },
  {
    id: 'launch_exe--anonymous-public-only-session-refuses-with-a-reason-falls-to-stored',
    seed: withStored(),
    run: async (c) => {
      await c.resolve({
        anon: publicOnly(APP),
        acquireOpen: { ok: false, refusal: 'not-signed-in' }
      })
    }
  },
  {
    id: 'launch_exe--anonymous-public-only-no-session-no-stored-target-undefined',
    run: async (c) => {
      await c.resolve({ anon: publicOnly(APP), acquireOpen: { ok: false } })
    }
  },
  {
    id: 'launch_exe--anonymous-channel-rejects-open-session-answers',
    run: async (c) => {
      await c.resolve({
        anon: { reject: 'anonymous actor down' },
        acquireOpen: LEASE,
        product: productFor(APP, 'Licensed.exe'),
        release: {}
      })
    }
  },
  {
    id: 'launch_exe--anonymous-failure-envelope-open-session-answers',
    run: async (c) => {
      // `{ok:false,kind}` is the op's failure envelope: the read counts as public-only.
      await c.resolve({
        anon: { ok: false, kind: 'timeout' },
        acquireOpen: LEASE,
        product: productFor(APP, 'Licensed.exe'),
        release: {}
      })
    }
  },
  {
    id: 'launch_exe--anonymous-rejects-and-acquire-rejects-falls-to-the-stored-target',
    seed: withStored(),
    run: async (c) => {
      await c.resolve({
        anon: { reject: 'anonymous actor down' },
        acquireOpen: { reject: 'session service down' }
      })
    }
  },
  {
    id: 'launch_exe--anonymous-rejects-session-product-read-fails-falls-to-stored',
    seed: withStored(),
    run: async (c) => {
      // The lease is still released after a failed read.
      await c.resolve({
        anon: { reject: 'anonymous actor down' },
        acquireOpen: LEASE,
        product: { reject: 'read failed' },
        release: {}
      })
    }
  },
  {
    id: 'launch_exe--open-session-answers-public-only-too-is-still-taken',
    run: async (c) => {
      // The session read is never judged public-only: a launch entry it returns is used.
      await c.resolve({
        anon: publicOnly(APP),
        acquireOpen: LEASE,
        product: pics(APP, {
          appinfo: { ...appinfo({ '0': win('Session.exe') }), public_only: 1 }
        }),
        release: {}
      })
    }
  },
  {
    id: 'launch_exe--nothing-anywhere-undefined',
    run: async (c) => {
      await c.resolve({
        anon: pics(APP, { appinfo: { config: {} } }),
        acquireOpen: { ok: false }
      })
    }
  },
  {
    id: 'launch_exe--no-entry-for-the-app-in-the-answer-undefined',
    run: async (c) => {
      await c.resolve({ anon: pics(APP, null), acquireOpen: { ok: false } })
    }
  },
  {
    id: 'launch_exe--stored-target-is-never-written-back-from-a-stored-answer',
    seed: withStored({ ...STORED, workingdir: 'Bin' }),
    run: async (c) => {
      await c.resolve({ anon: publicOnly(APP), acquireOpen: { ok: false } })
    }
  },

  // ----- the launch-target write -------------------------------------------------------------
  {
    id: 'launch_exe--write-only-with-an-installdir-pics-answer-without-one-writes-nothing',
    run: async (c) => {
      // No `config.installdir`: the path uses the fallback folder and no target is stored.
      await c.resolve({ anon: answer(APP, 'Game.exe', null) })
    }
  },
  {
    id: 'launch_exe--write-records-the-working-dir',
    run: async (c) => {
      await c.resolve(
        choice({ '0': win('Game.exe', { workingdir: 'Binaries' }) })
      )
    }
  },
  {
    id: 'launch_exe--write-ignores-an-empty-working-dir',
    run: async (c) => {
      await c.resolve(choice({ '0': win('Game.exe', { workingdir: '' }) }))
    }
  },
  {
    id: 'launch_exe--write-refuses-an-oversized-executable-but-still-answers',
    run: async (c) => {
      // The store refuses a launch target over 512 UTF-16 units: the path is still built, nothing is stored.
      await c.resolve(choice({ '0': win(`${'a'.repeat(513)}.exe`) }))
    }
  },

  // ----- the PICS entry choice ---------------------------------------------------------------
  {
    id: 'launch_exe--entry-windows-oslist-preferred-over-an-untagged-entry',
    run: async (c) => {
      await c.resolve(
        choice({ '0': untagged('untagged.exe'), '1': win('windows.exe') })
      )
    }
  },
  {
    id: 'launch_exe--entry-single-untagged-entry-taken',
    run: async (c) => {
      await c.resolve(choice({ '0': untagged('only.exe') }))
    }
  },
  {
    id: 'launch_exe--entry-empty-oslist-counts-as-untagged',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': untagged('empty-oslist.exe', { config: { oslist: '' } })
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-mac-and-linux-tagged-entries-never-taken',
    run: async (c) => {
      await c.resolve({
        ...choice({
          '0': { executable: 'mac.app', config: { oslist: 'macos' } },
          '1': { executable: 'linux.sh', config: { oslist: 'linux' } }
        }),
        acquireOpen: { ok: false }
      })
    }
  },
  {
    id: 'launch_exe--entry-mac-tagged-skipped-untagged-taken',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': { executable: 'mac.app', config: { oslist: 'macos' } },
          '1': untagged('plain.exe')
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-multi-os-oslist-string-is-not-windows',
    run: async (c) => {
      // `oslist` is compared whole: "windows,macos" is neither `windows` nor untagged.
      await c.resolve({
        ...choice({
          '0': { executable: 'multi.exe', config: { oslist: 'windows,macos' } }
        }),
        acquireOpen: { ok: false }
      })
    }
  },
  {
    id: 'launch_exe--entry-betakey-gated-entry-skipped-gothic-shape',
    run: async (c) => {
      // A dev-only entry listed first, gated to branches that are not `public`.
      await c.resolve(
        choice({
          '0': win('G1R.exe', {
            config: {
              oslist: 'windows',
              betakey: 'calom, magicbarrier, releasebranch_dev'
            }
          }),
          '1': win('Gothic.exe')
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-betakey-naming-public-applies',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': win('Public.exe', {
            config: { oslist: 'windows', betakey: 'beta , public' }
          })
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-only-betakey-gated-entries-resolve-to-nothing',
    run: async (c) => {
      await c.resolve({
        ...choice({
          '0': win('Dev.exe', {
            config: { oslist: 'windows', betakey: 'internal' }
          })
        }),
        acquireOpen: { ok: false }
      })
    }
  },
  {
    id: 'launch_exe--entry-blank-betakey-applies-to-every-branch',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': win('Blank.exe', {
            config: { oslist: 'windows', betakey: '  ' }
          })
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-type-default-preferred-inside-a-tier',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': win('tools.exe', { type: 'config' }),
          '1': win('untyped.exe'),
          '2': win('game.exe', { type: 'default' })
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-untyped-ahead-of-another-type',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': win('editor.exe', { type: 'editor' }),
          '1': win('untyped.exe')
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-windows-tier-beats-a-default-typed-untagged-entry',
    run: async (c) => {
      // The oslist tier decides first: a windows entry wins even when an untagged entry is `default`.
      await c.resolve(
        choice({
          '0': untagged('untagged-default.exe', { type: 'default' }),
          '1': win('windows-config.exe', { type: 'config' })
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-without-an-executable-skipped',
    run: async (c) => {
      await c.resolve(
        choice({
          '0': win(''),
          '1': { config: { oslist: 'windows' } },
          '2': win('real.exe')
        })
      )
    }
  },
  {
    id: 'launch_exe--entry-first-match-wins-by-numeric-key-order',
    run: async (c) => {
      // Integer-like keys enumerate ascending whatever order they were written in: "2" before "10".
      await c.resolve(choice({ '10': win('ten.exe'), '2': win('two.exe') }))
    }
  },

  // ----- the installdir, the executable split and the guards ---------------------------------
  {
    id: 'launch_exe--xcom-200510-backslash-executable-split',
    appId: '200510',
    installdir: 'XCom',
    run: async (c) => {
      // PICS spells the executable with Windows separators; each segment becomes a path segment.
      await c.resolve({
        anon: pics('200510', {
          appinfo: appinfo(
            { '0': win('Binaries\\Win32\\XComGame.exe') },
            'XCom'
          )
        })
      })
    }
  },
  {
    id: 'launch_exe--executable-forward-slashes-and-mixed-separators',
    run: async (c) => {
      await c.resolve(choice({ '0': win('bin/x64\\Game.exe') }))
    }
  },
  {
    id: 'launch_exe--executable-with-dot-dot-segments-is-not-contained-today',
    run: async (c) => {
      // The TS joins the executable's segments without a containment check on them: the answer climbs out of the
      // install folder. Recorded as it is; the installdir, not the executable, is what the sanitiser guards.
      await c.resolve(choice({ '0': win('..\\..\\Elsewhere\\Game.exe') }))
    }
  },
  {
    id: 'launch_exe--installdir-denylist-never-yields-a-path',
    run: async (c) => {
      for (const installdir of [
        '..',
        '../escape',
        'a/b',
        'a\\b',
        '.hidden',
        'trailing.',
        'a:b',
        'with"quote',
        'ctl\u0001char',
        'del\u007fchar',
        'CON',
        'nul.txt',
        'COM1',
        'lpt9 .log',
        '/absolute'
      ]) {
        await c.resolve(choice({ '0': win('Game.exe') }, installdir))
      }
    }
  },
  {
    id: 'launch_exe--installdir-names-that-only-look-like-reserved-or-hidden-are-fine',
    run: async (c) => {
      for (const installdir of [
        'CONSOLE',
        'Command Center',
        'COM10',
        'a.b',
        'a..b',
        'My Game 2',
        'dot.in.the.middle',
        'ünï©ode'
      ]) {
        await c.resolve(choice({ '0': win('Game.exe') }, installdir))
      }
    }
  },
  {
    id: 'launch_exe--installdir-blank-or-absent-uses-the-fallback-folder',
    run: async (c) => {
      await c.resolve(choice({ '0': win('Game.exe') }, ''))
      await c.resolve(choice({ '0': win('Game.exe') }, '   '))
    }
  },
  {
    id: 'launch_exe--stored-target-with-a-denylisted-installdir-undefined',
    seed: withStored({ executable: 'Game.exe', installdir: '../escape' }),
    run: async (c) => {
      await c.resolve({}, { offline: true })
      c.step('resolveBridgeLaunchWorkingDir', { appId: APP }, c.workingDir())
    }
  },
  {
    id: 'launch_exe--non-numeric-app-id-undefined-before-any-call',
    run: async (c) => {
      for (const appId of ['not-numeric', '', '12a', ' 12', '1.5', '-1']) {
        await c.resolve({ anon: answer(APP) }, { appId })
      }
    }
  },

  // ----- the working directory ---------------------------------------------------------------
  {
    id: 'launch_exe--contain-working-dir-vectors',
    run: (c) => {
      for (const workingdir of [
        undefined,
        '',
        'Bin',
        'Bin\\x64',
        'Bin/x64',
        'Bin//x64\\\\y',
        './Bin',
        'Bin/./x64',
        '..',
        '../escape',
        'Bin\\..\\..\\escape',
        'Bin/../Other',
        'C:\\Windows',
        'c:relative',
        '/abs',
        '\\abs',
        'Bin\u0000x',
        '...',
        'a b/c d'
      ]) {
        c.step(
          'containWorkingDir',
          { workingdir: workingdir ?? null },
          c.contain(workingdir) ?? null
        )
      }
    }
  },
  {
    id: 'launch_exe--working-dir-resolution-over-the-stored-target',
    run: (c) => {
      c.step(
        'resolveBridgeLaunchWorkingDir',
        { appId: APP, name: 'no stored target' },
        c.workingDir()
      )
      c.step(
        'resolveBridgeLaunchWorkingDir',
        { appId: 'not-numeric' },
        c.workingDir('not-numeric')
      )
    }
  },
  {
    id: 'launch_exe--working-dir-stored-relative-is-contained-in-the-install-root',
    seed: withStored({ ...STORED, workingdir: 'Binaries\\x64' }),
    run: (c) => {
      c.step('resolveBridgeLaunchWorkingDir', { appId: APP }, c.workingDir())
    }
  },
  {
    id: 'launch_exe--working-dir-stored-unsafe-falls-back-to-the-install-root',
    seed: withStored({ ...STORED, workingdir: '..\\..\\escape' }),
    run: (c) => {
      c.step('resolveBridgeLaunchWorkingDir', { appId: APP }, c.workingDir())
    }
  },
  {
    id: 'launch_exe--working-dir-stored-without-a-working-dir-is-the-install-root',
    seed: withStored(),
    run: (c) => {
      c.step('resolveBridgeLaunchWorkingDir', { appId: APP }, c.workingDir())
    }
  },

  // ----- the Refresh backfill ----------------------------------------------------------------
  {
    id: 'launch_exe--backfill-only-ids-missing-a-target-one-bulk-read',
    seed: withStored({ executable: 'Kept.exe', installdir: 'Kept' }),
    run: async (c) => {
      // APP already has a target and is left out of the read; the non-numeric id never reaches it.
      const ids = [APP, '2000001', '2000002', 'not-numeric', '2000003']
      await c.backfill(ids, {
        product: {
          ok: true,
          result: {
            apps: {
              '2000001': { appinfo: appinfo({ '0': win('One.exe') }, 'One') },
              '2000002': {
                appinfo: appinfo(
                  { '0': win('Two.exe', { workingdir: 'Bin' }) },
                  'Two'
                )
              },
              '2000003': { appinfo: { config: {} } }
            },
            packages: {},
            unknownApps: [],
            unknownPackages: []
          }
        }
      })
    }
  },
  {
    id: 'launch_exe--backfill-nothing-missing-makes-no-call',
    seed: withStored(),
    run: async (c) => {
      await c.backfill([APP], {})
      await c.backfill([], {})
      await c.backfill(['not-numeric'], {})
    }
  },
  {
    id: 'launch_exe--backfill-a-failed-bulk-read-answers-zero',
    run: async (c) => {
      await c.backfill([APP, '2000001'], {
        product: { reject: 'bulk read failed' }
      })
    }
  },
  {
    id: 'launch_exe--backfill-a-failure-envelope-answers-zero',
    run: async (c) => {
      await c.backfill([APP], { product: { ok: false, kind: 'timeout' } })
    }
  },
  {
    id: 'launch_exe--backfill-an-answer-without-an-installdir-is-not-recorded',
    run: async (c) => {
      await c.backfill([APP, '2000001'], {
        product: {
          ok: true,
          result: {
            apps: {
              [APP]: { appinfo: appinfo({ '0': win('NoDir.exe') }, null) },
              '2000001': {
                appinfo: appinfo({ '0': untagged('Dir.exe') }, 'Dir')
              }
            },
            packages: {},
            unknownApps: [],
            unknownPackages: []
          }
        }
      })
    }
  },
  {
    id: 'launch_exe--backfill-entry-choice-matches-the-resolver',
    run: async (c) => {
      await c.backfill([APP, '2000001', '2000002'], {
        product: {
          ok: true,
          result: {
            apps: {
              [APP]: {
                appinfo: appinfo(
                  { '0': untagged('untagged.exe'), '1': win('windows.exe') },
                  'A'
                )
              },
              '2000001': {
                appinfo: appinfo(
                  {
                    '0': win('dev.exe', {
                      config: { oslist: 'windows', betakey: 'internal' }
                    }),
                    '1': win('game.exe', { type: 'default' })
                  },
                  'B'
                )
              },
              '2000002': {
                appinfo: appinfo(
                  {
                    '0': { executable: 'mac.app', config: { oslist: 'macos' } }
                  },
                  'C'
                )
              }
            },
            packages: {},
            unknownApps: [],
            unknownPackages: []
          }
        }
      })
    }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------------------------

async function runCase(def: LaunchCase): Promise<void> {
  await withSteamBridgeOracleProfile(async (p) => {
    const appId = def.appId ?? APP
    const installdir = def.installdir ?? INSTALLDIR
    // A real bridge bottle with the game folder, so the sanitiser and the join run against real directories.
    seedBridgeBottle(p.home, appId, { installdir })

    const frames: StoreFrame[] = []
    const root = createTestStoreRoot(p.userData, { recordFrames: frames })
    const stores = createSteamStores({ registry: createStoreRegistry(), root })
    const store = stores.steamMetadataStore
    const file = join(p.userData, 'store_cache', 'steam_metadata.json')
    const seed = def.seed === undefined ? BASE_ENTRY : def.seed
    if (seed !== null) store.set(appId, structuredClone(seed) as never)
    frames.splice(0)
    seedFiles(p, {})

    // The scripted replies of the step in flight; a channel it does not name rejects as unscripted.
    let current: Scripted = {}
    for (const key of Object.keys(CHANNELS) as Array<keyof Scripted>) {
      p.scriptRust(CHANNELS[key], () => {
        const reply = current[key]
        if (!(key in current)) {
          throw new Error(`unscripted rust channel: ${CHANNELS[key]}`)
        }
        if (
          typeof reply === 'object' &&
          reply !== null &&
          'reject' in reply &&
          typeof (reply as { reject: unknown }).reject === 'string'
        ) {
          throw new Error((reply as { reject: string }).reject)
        }
        return reply
      })
    }

    const deps = {
      stores: { steam: stores },
      anonymousClient: createAnonymousPicsSource({
        requestRustInvoke: p.requestRustInvoke
      }),
      steamUser: createSteamSessionShim({
        rustInvoke: p.rustDeps,
        stores: { steam: stores }
      }),
      config: { getSettings: () => ({}) },
      steamBottle: {
        // No CrossOver install is read: the resolver only needs the bottle name from these settings.
        resolveCrossoverWine: () => undefined
      },
      paths: { userHome: p.home },
      steamLaunchRuntime: {
        drmRunners: { getDrmBridgeRunner: () => undefined }
      }
    } as unknown as Parameters<typeof resolveBridgeLaunchExe>[0] &
      Parameters<typeof resolveBridgeLaunchWorkingDir>[0]

    const snapshot = (): Json => {
      let fileText: string | null = null
      try {
        fileText = readFileSync(file, 'utf8')
      } catch {
        fileText = null
      }
      const doc = fileText === null ? {} : (JSON.parse(fileText) as Json)
      const entry = (doc[appId] ?? null) as Json | null
      return {
        entry,
        entryText: entry === null ? null : JSON.stringify(entry),
        fileText,
        storeWrites: frames.splice(0).map((f) => ({
          store: f.store,
          op: f.op,
          key: f.key ?? null
        }))
      }
    }

    const steps: GoldenStep[] = []
    // The release is fire-and-forget: let its rejection handler and its record settle before the step closes.
    const settle = (): Promise<void> => new Promise((r) => setImmediate(r))
    const ctx: Ctx = {
      p,
      appId,
      step: (op, input, result) => {
        steps.push(
          recordStep(p, op, input, { returned: result ?? null, ...snapshot() })
        )
      },
      resolve: async (scripted, over = {}) => {
        current = scripted
        const callAppId = over.appId ?? appId
        const opts = over.offline ? { offline: true } : undefined
        const returned = await resolveBridgeLaunchExe(deps, callAppId, opts)
        await settle()
        ctx.step(
          'resolveBridgeLaunchExe',
          { appId: callAppId, opts: opts ?? null, scripted },
          returned
        )
        current = {}
        return returned
      },
      backfill: async (appIds, scripted) => {
        current = scripted
        const lease = { leaseId: 7, steamId: '76561190000000001', licenses: [] }
        const client = createRustCmClient(p.rustDeps, lease)
        const returned = await backfillBridgeLaunchTargets(deps, client, appIds)
        await settle()
        ctx.step(
          'backfillBridgeLaunchTargets',
          { appIds, lease, scripted },
          returned
        )
        current = {}
        return returned
      },
      workingDir: (callAppId = appId) =>
        resolveBridgeLaunchWorkingDir(deps, callAppId),
      contain: (workingdir) =>
        containWorkingDir(join(p.home, 'install-root'), workingdir)
    }
    mkdirSync(join(p.home, 'install-root'), { recursive: true })
    seedFiles(p, {})
    await def.run(ctx)

    writeOrCompareGolden(
      FAMILY,
      def.id,
      goldenCase(p, {
        family: FAMILY,
        case: def.id,
        tag: def.tag ?? 'none',
        seed: {
          config: { appId, installdir },
          stores: {
            steam_metadata: seed === null ? {} : { [appId]: seed }
          }
        },
        steps
      }),
      MODE
    )
  })
}

describe('steam bridge oracle: launch_exe', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await runCase(def)
  })

  it('records the denylisted installdir, the backfill and the backslash executable split', () => {
    for (const id of [
      'launch_exe--installdir-denylist-never-yields-a-path',
      'launch_exe--backfill-only-ids-missing-a-target-one-bulk-read',
      'launch_exe--backfill-a-failed-bulk-read-answers-zero',
      'launch_exe--xcom-200510-backslash-executable-split',
      'launch_exe--non-numeric-app-id-undefined-before-any-call'
    ]) {
      expect(CASE_IDS).toContain(id)
    }
  })

  it('tags the case that localises a D-04 live item', () => {
    const tagged = (tag: GateTag): string[] =>
      CASES.filter((c) => c.tag === tag).map((c) => c.id)
    expect(tagged('verified-reinstall')).toContain(
      'launch_exe--avernum6-206060-untagged-single-entry-anonymous-answer'
    )
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, LAUNCH_EXE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, LAUNCH_EXE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_EXE_FLOOR)
  })
})
