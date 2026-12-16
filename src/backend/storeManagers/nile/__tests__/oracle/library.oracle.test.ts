/**
 * The nile library oracle (92.2-07, D-13, D-15, D-18): what every `NileLibraryManager` entry point does and
 * returns over a seeded `library.json`, `installed.json`, stores and `fuel.json`, failure paths included,
 * recorded from the TypeScript before 92.2 ports it into `gamelib-nile`. Every case is a golden
 * `library/<case>--<platform>.json` under the gamelib-nile fixtures.
 *
 * No expected value is typed by hand: `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens and the default run
 * compares. Each case runs on a fresh `withNileOracleProfile` (two-profile rule, isolated arm) on an injected
 * platform, over the real runner adapter and a scripted transport. A seed is data (`CaseSeed`), recorded in the
 * golden as `input.seed` with every path spelled `<HOME>`, so the Rust replay builds the same profile from the
 * golden alone. A golden records the return or throw, the store writes in order (`nile_library`,
 * `nile_install_info`, `nileConfigStore`), the stores and files left behind, the frames sent to the renderer,
 * the sign-in probe outcomes and the general-log lines.
 *
 * The replies are the real 92.2-03 transcripts where one exists (`library-sync`, `library-sync-network-down`),
 * named by their case id and chosen per platform, and otherwise labelled synthetic replies in nile's shape.
 * The vectors of `refreshAwaitsSync`, `librarySyncLatchClear` and `installStateEntry` each map to a case here
 * (named in the comment above it). Case ids are `<what>--<platform>`.
 */
import { join } from 'path'
import type { NileGameInfo } from 'common/types/nile'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  type NileOracleProfile,
  type OraclePlatform,
  type Transcript
} from 'backend/testUtils/nileOracle/harness'
import type { NileRunnerStep } from 'backend/testUtils/nileOracle/scriptedRunner'
import {
  APP_A,
  APP_B,
  APP_C,
  APP_D,
  ORACLE_USER,
  inMemoryInstalled,
  inMemoryLibrary,
  installLogRecorder,
  installPathOf,
  installedRecord,
  libraryEntry,
  recordLibraryCase,
  runnerWrites,
  transcriptFor,
  type CaseSeed,
  type DriveContext,
  type LibraryCase
} from 'backend/testUtils/nileOracle/libraryRig'

const FAMILY = 'library'
/** The count of goldens this file records (cases x 3 platforms); lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 168

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const takeLog = installLogRecorder()

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

const PATH_A = installPathOf('Oracle App A')
const PATH_C = installPathOf('Oracle App C')

const ENTRY_A = libraryEntry(APP_A, 'Oracle App A', {
  background1: 'https://example.invalid/a/bg1.png',
  background2: 'https://example.invalid/a/bg2.png',
  logo: 'https://example.invalid/a/logo.png'
})
const ENTRY_B = libraryEntry(APP_B, 'Oracle: App B (Deluxe) & Friends!')
/** No title, and only the second background: the `???` and background fallbacks. */
const ENTRY_D = libraryEntry(APP_D, undefined, {
  background2: 'https://example.invalid/d/bg2.png'
})

const INSTALLED_A = installedRecord(APP_A, PATH_A, '1.0.0', 2048)
const INSTALLED_C = installedRecord(APP_C, PATH_C, '2.1.0', 4096)
/** nile's older records have no `size`. */
const INSTALLED_A_NO_SIZE = installedRecord(APP_A, PATH_A, '1.0.0')

/** The publisher's `fuel.json` as it ships: comments and trailing commas, which only JSON5 reads. */
const FUEL_JSON5 = `// the publisher's fuel.json
{
  "SchemaVersion": "2",
  /* the actions run after an install */
  "PostInstall": [
    { "Command": "redist/setup.exe", "Args": ["/q", "/norestart",], "ValidReturns": [0, 3010,], },
  ],
  "Main": { "Command": "OracleApp.exe", "Args": [], },
}
`

const SEED_BASE: CaseSeed = {
  config: {
    'library.json': [ENTRY_A, ENTRY_B],
    'installed.json': [INSTALLED_A, INSTALLED_C]
  },
  home: { 'Games/Oracle App A/fuel.json': FUEL_JSON5 }
}

const SIGNED_IN: CaseSeed = { ...SEED_BASE, signedIn: true }

// ---------------------------------------------------------------------------------------------
// Scripted replies
// ---------------------------------------------------------------------------------------------

const SYNC_ARGV = ['library', 'sync']

/** The real `nile library sync` capture of the case's platform (the twins stand in off macOS). */
const syncStep = (
  profile: NileOracleProfile,
  extra: Partial<NileRunnerStep> = {}
): NileRunnerStep => {
  const id = transcriptFor('library-sync', profile.platform)
  return { label: id, argv: SYNC_ARGV, transcript: id, ...extra }
}

const syntheticTranscript = (
  caseId: string,
  lines: Array<{ pipe: 'stdout' | 'stderr'; text: string }>,
  exitCode: number
): Transcript => ({
  caseId,
  chunks: lines.map((line) => ({ ...line, delayMs: 0 })),
  meta: { exit: { code: exitCode, signal: null } },
  text: lines.map((line) => line.text).join('')
})

const UPDATES_ARGV = ['list-updates', '--json']
const infoArgv = (app: string) => ['install', '--info', '--json', app]

// ---------------------------------------------------------------------------------------------
// Drives
// ---------------------------------------------------------------------------------------------

/** What a case without a return reads back: the manager's in-memory view. */
const memory = ({ rig }: DriveContext) => ({
  library: inMemoryLibrary(rig.manager),
  installed: inMemoryInstalled(rig.manager)
})

const storedEntry = (app: string, installed: boolean): NileGameInfo =>
  ({
    app_name: app,
    runner: 'nile',
    title: `Stored ${app}`,
    is_installed: installed,
    install: {}
  }) as unknown as NileGameInfo

/** The nile game the holder's step hooks reach (a step is built before its rig). */
const holder: { ctx?: DriveContext } = {}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

const CASES: LibraryCase[] = [
  // --- loadGamesInAccount ---
  {
    name: 'load-games',
    entry: 'NileLibraryManager.loadGamesInAccount',
    seed: SEED_BASE,
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      ctx.rig.manager.loadGamesInAccount()
      return memory(ctx)
    }
  },
  {
    name: 'load-games-fallbacks',
    entry: 'NileLibraryManager.loadGamesInAccount',
    seed: {
      config: {
        'library.json': [ENTRY_D, ENTRY_A],
        'installed.json': [INSTALLED_A_NO_SIZE]
      }
    },
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      ctx.rig.manager.loadGamesInAccount()
      return memory(ctx)
    }
  },
  {
    name: 'load-games-no-library-file',
    entry: 'NileLibraryManager.loadGamesInAccount',
    seed: { config: { 'installed.json': [INSTALLED_A] } },
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      ctx.rig.manager.loadGamesInAccount()
      return memory(ctx)
    }
  },

  // --- init, getGame ---
  {
    name: 'init',
    entry: 'NileLibraryManager.init',
    input: { signedIn: false },
    seed: SEED_BASE,
    drive: async ({ rig }) => {
      const refresh = jest.spyOn(rig.manager, 'refresh')
      await rig.manager.init()
      return { refreshed: await refresh.mock.results[0]?.value }
    }
  },
  {
    name: 'init-signed-in',
    entry: 'NileLibraryManager.init',
    input: { signedIn: true },
    seed: SIGNED_IN,
    script: (profile) => [syncStep(profile)],
    drive: async ({ rig }) => {
      const refresh = jest.spyOn(rig.manager, 'refresh')
      await rig.manager.init()
      // init() does not await its refresh: wait on the promise it started.
      return { refreshed: await refresh.mock.results[0]?.value }
    }
  },
  {
    name: 'init-migrates-global-config',
    entry: 'NileLibraryManager.init',
    input: { signedIn: 'by the migrated current_user.json' },
    seed: {
      removeConfigDir: true,
      appData: {
        'nile/current_user.json': ORACLE_USER,
        'nile/library.json': [ENTRY_A, ENTRY_B],
        'nile/installed.json': [INSTALLED_A]
      }
    },
    script: (profile) => [syncStep(profile)],
    drive: async ({ rig }) => {
      const refresh = jest.spyOn(rig.manager, 'refresh')
      await rig.manager.init()
      return { refreshed: await refresh.mock.results[0]?.value }
    }
  },
  {
    name: 'get-game-cached',
    entry: 'NileLibraryManager.getGame',
    input: { appName: APP_A, calls: 2 },
    seed: SEED_BASE,
    drive: ({ rig }) => ({
      same: rig.manager.getGame(APP_A) === rig.manager.getGame(APP_A),
      other: rig.manager.getGame(APP_B) === rig.manager.getGame(APP_A)
    })
  },

  // --- refresh (refreshAwaitsSync, librarySyncLatchClear) ---
  {
    name: 'refresh',
    entry: 'NileLibraryManager.refresh',
    seed: SIGNED_IN,
    script: (profile) => [syncStep(profile)],
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // refreshAwaitsSync: signed out returns the default result without running the sync.
    name: 'refresh-signed-out',
    entry: 'NileLibraryManager.refresh',
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // Two refreshes at once: the TypeScript has no single flight, so it spawns `library sync` twice.
    name: 'refresh-concurrent',
    entry: 'NileLibraryManager.refresh x2',
    input: { calls: 2 },
    seed: SIGNED_IN,
    script: (profile) => [syncStep(profile), syncStep(profile)],
    drive: ({ rig }) =>
      Promise.all([rig.manager.refresh(), rig.manager.refresh()])
  },
  {
    // refreshAwaitsSync: the list published is the one read after the sync resolved.
    name: 'refresh-reads-library-after-sync',
    entry: 'NileLibraryManager.refresh',
    input: { syncWrites: { 'library.json': [ENTRY_A, ENTRY_B, ENTRY_D] } },
    seed: SIGNED_IN,
    script: (profile) => [
      syncStep(profile, {
        match: runnerWrites(profile, {
          'library.json': [ENTRY_A, ENTRY_B, ENTRY_D]
        })
      })
    ],
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // An ERROR line on exit 0 is still a spawn that exited cleanly: the verdict is unknown, the list is published.
    name: 'refresh-sync-fails',
    entry: 'NileLibraryManager.refresh',
    seed: { ...SIGNED_IN, expired: true },
    script: [
      {
        label: 'synthetic: nile logs an ERROR line and exits 0',
        argv: SYNC_ARGV,
        transcript: syntheticTranscript(
          'synthetic-library-sync-error-line',
          [
            {
              pipe: 'stderr',
              text: 'INFO [LIBRARY]:\t Synchronizing library\n'
            },
            {
              pipe: 'stderr',
              text: 'ERROR [LIBRARY]:\t synthetic: the sync was refused\n'
            }
          ],
          0
        )
      }
    ],
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // refreshAwaitsSync: a sync error still publishes the cached list and resolves.
    name: 'refresh-sync-errors',
    entry: 'NileLibraryManager.refresh',
    seed: { ...SIGNED_IN, expired: true },
    script: (profile) => {
      const id = transcriptFor('library-sync-network-down', profile.platform)
      return [{ label: id, argv: SYNC_ARGV, transcript: id }]
    },
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    name: 'refresh-aborted',
    entry: 'NileLibraryManager.refresh',
    seed: { ...SIGNED_IN, expired: true },
    script: [
      {
        label: 'synthetic: the sync is cancelled by the app quit',
        argv: SYNC_ARGV,
        reply: { stdout: '', stderr: '', abort: true }
      }
    ],
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // refreshAwaitsSync: a rejected promise still publishes the cached list (no scripted step: the call rejects).
    name: 'refresh-runner-rejects',
    entry: 'NileLibraryManager.refresh',
    seed: SIGNED_IN,
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // librarySyncLatchClear: a clean sync carrying the success phrase deletes `expired`, marks healthy, publishes once.
    name: 'refresh-latch-clear',
    entry: 'NileLibraryManager.refresh',
    seed: { ...SIGNED_IN, expired: true },
    script: (profile) => [syncStep(profile)],
    drive: ({ rig }) => rig.manager.refresh()
  },
  {
    // librarySyncLatchClear: a sign-in landing mid-spawn makes the verdict stale (T-49-10): nothing is cleared or published.
    name: 'refresh-epoch-bump',
    entry: 'NileLibraryManager.refresh',
    input: { signInLandsDuringSync: true },
    seed: { ...SIGNED_IN, expired: true },
    script: (profile) => [
      syncStep(profile, {
        match: () => {
          holder.ctx?.rig.deps.signIn.epochs.bump('nile')
          return true
        }
      })
    ],
    prepare: (ctx) => {
      holder.ctx = ctx
    },
    drive: ({ rig }) => rig.manager.refresh()
  },

  // --- refreshInstalled, getInstallMetadata ---
  {
    name: 'refresh-installed',
    entry: 'NileLibraryManager.refreshInstalled',
    seed: SEED_BASE,
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      return memory(ctx)
    }
  },
  {
    name: 'refresh-installed-corrupt',
    entry: 'NileLibraryManager.refreshInstalled',
    input: { shape: 'empty file' },
    seed: { config: { 'installed.json': '' } },
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      return memory(ctx)
    }
  },
  {
    name: 'install-metadata',
    entry: 'NileLibraryManager.getInstallMetadata',
    input: { appName: APP_A },
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.getInstallMetadata(APP_A)
  },
  {
    name: 'install-metadata-unknown',
    entry: 'NileLibraryManager.getInstallMetadata',
    input: { appName: APP_B },
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.getInstallMetadata(APP_B)
  },
  {
    name: 'install-metadata-missing-file',
    entry: 'NileLibraryManager.getInstallMetadata',
    input: { appName: APP_A },
    drive: ({ rig }) => rig.manager.getInstallMetadata(APP_A)
  },
  {
    name: 'install-metadata-corrupt',
    entry: 'NileLibraryManager.getInstallMetadata',
    input: { appName: APP_A, shape: 'empty file' },
    seed: { config: { 'installed.json': '' } },
    drive: ({ rig }) => rig.manager.getInstallMetadata(APP_A)
  },

  // --- getInstallInfo ---
  {
    name: 'install-info-hit',
    entry: 'NileLibraryManager.getInstallInfo',
    input: { appName: APP_A },
    seed: {
      ...SEED_BASE,
      installStore: {
        [APP_A]: {
          game: { id: APP_A, app_name: APP_A, version: 'cached' },
          manifest: { download_size: 1, disk_size: 1 }
        }
      }
    },
    drive: ({ rig }) => rig.manager.getInstallInfo(APP_A)
  },
  {
    name: 'install-info-miss',
    entry: 'NileLibraryManager.getInstallInfo',
    input: { appName: APP_A, libraryLoaded: true },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    script: [
      {
        label: 'synthetic: the install size nile reports',
        argv: infoArgv(APP_A),
        reply: { stdout: '{"download_size": 2048}', stderr: '' }
      }
    ],
    drive: ({ rig }) => rig.manager.getInstallInfo(APP_A)
  },
  {
    // A game that is owned and not installed: no metadata, so `...metadata` adds nothing.
    name: 'install-info-not-installed',
    entry: 'NileLibraryManager.getInstallInfo',
    input: { appName: APP_B, libraryLoaded: true },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    script: [
      {
        label: 'synthetic: the install size nile reports',
        argv: infoArgv(APP_B),
        reply: { stdout: '{"download_size": 4096}', stderr: '' }
      }
    ],
    drive: ({ rig }) => rig.manager.getInstallInfo(APP_B)
  },
  {
    name: 'install-info-error',
    entry: 'NileLibraryManager.getInstallInfo',
    input: { appName: APP_A, libraryLoaded: true, reply: 'empty output' },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    script: [
      {
        label: 'synthetic: nile prints nothing, the parse fails',
        argv: infoArgv(APP_A),
        reply: { stdout: '', stderr: '' }
      }
    ],
    drive: ({ rig }) => rig.manager.getInstallInfo(APP_A)
  },
  {
    // The game is not in the library: the empty answer, no nile call.
    name: 'install-info-unknown-game',
    entry: 'NileLibraryManager.getInstallInfo',
    input: { appName: APP_D, libraryLoaded: true },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    drive: ({ rig }) => rig.manager.getInstallInfo(APP_D)
  },

  // --- installState, syncEntryInstallFields (installStateEntry) ---
  {
    // installed: the entry and the stored entry carry the install fields, one store write, the other entry untouched.
    name: 'install-state-true',
    entry: 'NileLibraryManager.installState',
    input: { appName: APP_A, state: true },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': []
        }
      },
      config: { 'installed.json': [INSTALLED_A] }
    },
    drive: (ctx) => {
      ctx.rig.manager.installState(APP_A, true)
      return memory(ctx)
    }
  },
  {
    // not installed: both drop the install fields and `installStore.delete` still runs.
    name: 'install-state-false',
    entry: 'NileLibraryManager.installState',
    input: { appName: APP_A, state: false },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': [INSTALLED_A]
        }
      },
      config: { 'installed.json': [] },
      installStore: {
        [APP_A]: {
          game: { id: APP_A, app_name: APP_A, version: 'cached' },
          manifest: { download_size: 1, disk_size: 1 }
        }
      }
    },
    drive: (ctx) => {
      ctx.rig.manager.installState(APP_A, false)
      return memory(ctx)
    }
  },
  {
    // writes nothing when the stored entry already holds the same fields.
    name: 'install-state-unchanged',
    entry: 'NileLibraryManager.installState x2',
    input: { appName: APP_A, state: true, calls: 2 },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': []
        }
      },
      config: { 'installed.json': [INSTALLED_A] }
    },
    drive: (ctx) => {
      ctx.rig.manager.installState(APP_A, true)
      ctx.rig.manager.installState(APP_A, true)
      return memory(ctx)
    }
  },
  {
    // writes nothing when the stored list lacks the game, and still updates the in-memory entry.
    name: 'install-state-list-lacks-game',
    entry: 'NileLibraryManager.installState',
    input: { appName: APP_A, state: true },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': []
        }
      },
      config: { 'installed.json': [INSTALLED_A] },
      libraryStore: [storedEntry(APP_B, false)]
    },
    drive: (ctx) => {
      ctx.rig.manager.installState(APP_A, true)
      return memory(ctx)
    }
  },
  {
    // never writes the in-memory map: before the first refresh the stored list keeps every entry.
    name: 'install-state-before-refresh',
    entry: 'NileLibraryManager.installState',
    input: { appName: APP_A, state: true },
    seed: {
      config: { 'installed.json': [INSTALLED_A] },
      libraryStore: [storedEntry(APP_A, false), storedEntry(APP_B, false)]
    },
    drive: (ctx) => {
      ctx.rig.manager.installState(APP_A, true)
      return memory(ctx)
    }
  },
  {
    // changes nothing and logs the error when installed.json has no metadata for the game.
    name: 'install-state-no-metadata',
    entry: 'NileLibraryManager.installState',
    input: { appName: APP_A, state: true },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': []
        }
      },
      config: { 'installed.json': [] }
    },
    drive: (ctx) => {
      ctx.rig.manager.installState(APP_A, true)
      return memory(ctx)
    }
  },
  {
    // `syncEntryInstallFields` is private: it is reached directly after `installed.json` moved on.
    name: 'sync-entry-install-fields',
    entry: 'NileLibraryManager.syncEntryInstallFields',
    input: { appName: APP_A },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': []
        }
      },
      config: { 'installed.json': [INSTALLED_A] }
    },
    drive: (ctx) => {
      ctx.rig.manager.refreshInstalled()
      ;(
        ctx.rig.manager as unknown as {
          syncEntryInstallFields(app: string): void
        }
      ).syncEntryInstallFields(APP_A)
      return memory(ctx)
    }
  },

  // --- changeGameInstallPath, removeFromInstalledConfig ---
  {
    name: 'change-install-path',
    entry: 'NileLibraryManager.changeGameInstallPath',
    input: { appName: APP_A, newAppPath: installPathOf('Moved/Oracle App A') },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    drive: async (ctx) => {
      await ctx.rig.manager.changeGameInstallPath(
        APP_A,
        join(ctx.profile.home, 'Games', 'Moved', 'Oracle App A')
      )
      return memory(ctx)
    }
  },
  {
    // Neither the library nor installed.json knows the game: two warnings, installed.json is still rewritten.
    name: 'change-install-path-unknown-game',
    entry: 'NileLibraryManager.changeGameInstallPath',
    input: { appName: APP_D, newAppPath: installPathOf('Moved/Unknown') },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    drive: async (ctx) => {
      await ctx.rig.manager.changeGameInstallPath(
        APP_D,
        join(ctx.profile.home, 'Games', 'Moved', 'Unknown')
      )
      return memory(ctx)
    }
  },
  {
    name: 'change-install-path-no-installed-file',
    entry: 'NileLibraryManager.changeGameInstallPath',
    input: { appName: APP_A, newAppPath: installPathOf('Moved/Oracle App A') },
    seed: {
      warm: { config: { 'library.json': [ENTRY_A, ENTRY_B] } }
    },
    drive: async (ctx) => {
      await ctx.rig.manager.changeGameInstallPath(
        APP_A,
        join(ctx.profile.home, 'Games', 'Moved', 'Oracle App A')
      )
      return memory(ctx)
    }
  },
  {
    name: 'remove-from-installed-config',
    entry: 'NileLibraryManager.removeFromInstalledConfig',
    input: { appName: APP_A },
    seed: SEED_BASE,
    drive: (ctx) => {
      ctx.rig.manager.removeFromInstalledConfig(APP_A)
      return memory(ctx)
    }
  },
  {
    name: 'remove-from-installed-config-corrupt',
    entry: 'NileLibraryManager.removeFromInstalledConfig',
    input: { appName: APP_A, shape: 'empty file' },
    seed: { config: { 'installed.json': '' } },
    drive: (ctx) => {
      ctx.rig.manager.removeFromInstalledConfig(APP_A)
      return memory(ctx)
    }
  },
  {
    name: 'remove-from-installed-config-missing-file',
    entry: 'NileLibraryManager.removeFromInstalledConfig',
    input: { appName: APP_A },
    drive: (ctx) => {
      ctx.rig.manager.removeFromInstalledConfig(APP_A)
      return memory(ctx)
    }
  },

  // --- fetchFuelJSON (JSON5) ---
  {
    name: 'fuel-json',
    entry: 'NileLibraryManager.fetchFuelJSON',
    input: { appName: APP_A },
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.fetchFuelJSON(APP_A)
  },
  {
    name: 'fuel-json-explicit-path',
    entry: 'NileLibraryManager.fetchFuelJSON',
    input: { appName: APP_A, installedPath: PATH_A },
    seed: SEED_BASE,
    drive: ({ rig, profile }) =>
      rig.manager.fetchFuelJSON(
        APP_A,
        join(profile.home, 'Games', 'Oracle App A')
      )
  },
  {
    name: 'fuel-json-missing',
    entry: 'NileLibraryManager.fetchFuelJSON',
    input: { appName: APP_A, fuelJson: 'absent' },
    seed: { config: SEED_BASE.config },
    drive: ({ rig }) => rig.manager.fetchFuelJSON(APP_A)
  },
  {
    name: 'fuel-json-bad',
    entry: 'NileLibraryManager.fetchFuelJSON',
    input: { appName: APP_A, fuelJson: 'truncated' },
    seed: {
      config: SEED_BASE.config,
      home: { 'Games/Oracle App A/fuel.json': '{ "SchemaVersion": "2", ' }
    },
    drive: ({ rig }) => rig.manager.fetchFuelJSON(APP_A)
  },
  {
    // owned, not installed: no install path.
    name: 'fuel-json-no-path',
    entry: 'NileLibraryManager.fetchFuelJSON',
    input: { appName: APP_B },
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.fetchFuelJSON(APP_B)
  },

  // --- listUpdateableGames ---
  {
    name: 'list-updates',
    entry: 'NileLibraryManager.listUpdateableGames',
    seed: SIGNED_IN,
    script: [
      {
        label: 'synthetic: one game has an update',
        argv: UPDATES_ARGV,
        reply: { stdout: `["${APP_A}"]`, stderr: '' }
      }
    ],
    drive: ({ rig }) => rig.manager.listUpdateableGames()
  },
  {
    name: 'list-updates-none',
    entry: 'NileLibraryManager.listUpdateableGames',
    input: { stdout: 'empty' },
    seed: SIGNED_IN,
    script: [
      {
        label: 'synthetic: nile prints nothing (nothing installed)',
        argv: UPDATES_ARGV,
        reply: { stdout: '', stderr: '' }
      }
    ],
    drive: ({ rig }) => rig.manager.listUpdateableGames()
  },
  {
    name: 'list-updates-empty-array',
    entry: 'NileLibraryManager.listUpdateableGames',
    input: { stdout: '[]' },
    seed: SIGNED_IN,
    script: [
      {
        label: 'synthetic: nothing to update',
        argv: UPDATES_ARGV,
        reply: { stdout: '[]', stderr: '' }
      }
    ],
    drive: ({ rig }) => rig.manager.listUpdateableGames()
  },
  {
    name: 'list-updates-signed-out',
    entry: 'NileLibraryManager.listUpdateableGames',
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.listUpdateableGames()
  },

  // --- getListOfGames, getGameInfo, changeVersionPinnedStatus ---
  {
    name: 'list-of-games',
    entry: 'NileLibraryManager.getListOfGames',
    seed: {
      libraryStore: [storedEntry(APP_A, true), storedEntry(APP_B, false)]
    },
    drive: ({ rig }) => rig.manager.getListOfGames()
  },
  {
    name: 'list-of-games-empty',
    entry: 'NileLibraryManager.getListOfGames',
    drive: ({ rig }) => rig.manager.getListOfGames()
  },
  {
    // a game the in-memory map lacks is read from the metadata files; `forceReload` discards the map entry.
    name: 'game-info-reload',
    entry: 'NileLibraryManager.getGameInfo',
    input: { appName: APP_D, then: { appName: APP_A, forceReload: true } },
    seed: {
      warm: {
        config: {
          'library.json': [ENTRY_A, ENTRY_B],
          'installed.json': [INSTALLED_A]
        }
      },
      config: {
        'library.json': [ENTRY_A, ENTRY_B, ENTRY_D],
        'installed.json': [INSTALLED_A_NO_SIZE]
      }
    },
    drive: ({ rig }) => ({
      reloaded: rig.manager.getGameInfo(APP_D),
      forced: rig.manager.getGameInfo(APP_A, true)
    })
  },
  {
    name: 'game-info-cached',
    entry: 'NileLibraryManager.getGameInfo',
    input: { appName: APP_A },
    seed: { ...SEED_BASE, warm: { config: SEED_BASE.config ?? {} } },
    drive: ({ rig }) => rig.manager.getGameInfo(APP_A)
  },
  {
    name: 'game-info-missing',
    entry: 'NileLibraryManager.getGameInfo',
    input: { appName: APP_C },
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.getGameInfo(APP_C)
  },
  {
    name: 'version-pinned',
    entry: 'NileLibraryManager.changeVersionPinnedStatus',
    input: { appName: APP_A, status: true },
    seed: SEED_BASE,
    drive: ({ rig }) => rig.manager.changeVersionPinnedStatus(APP_A, true)
  }
]

const caseIds = CASES.flatMap((c) => PLATFORMS.map((p) => `${c.name}--${p}`))

describe('golden/library', () => {
  it.each(
    CASES.flatMap((c) =>
      PLATFORMS.map(
        (platform) => [`${c.name}--${platform}`, c, platform] as const
      )
    )
  )('%s', async (caseId, c, platform) => {
    await recordLibraryCase(FAMILY, caseId, c, platform, takeLog)
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR)
    assertManifest(FAMILY, caseIds, CASE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
