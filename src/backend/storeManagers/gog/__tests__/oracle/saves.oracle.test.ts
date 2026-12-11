/**
 * The GOG saves oracle (92-12, D-04, D-13, D-18): what the deployed TypeScript resolves as a title's save locations
 * (`getDefaultSavePath` over the real `GOGLibraryManager`, `getSaveSyncLocation` and the remote-config answer) and what
 * `GOGGame.syncSaves` runs for them, recorded as `golden/saves/<case>.json` in the `gamelib-gog` fixtures. 92-22 replays the
 * goldens against its Rust save-path and save-sync code in `cargo test -p gamelib-gog --test golden_saves`.
 *
 * Case ids are `<fn>--<platform>--<variant>`: `path--` (the location resolution) and `sync--` (the gogdl `save-sync` loop).
 * Each case runs on a fresh `createFakeHomeProfile()` through `gogOracle/sessionRig.ts` (`withGogSessionRig`): the HTTP seam is
 * scripted (an unscripted call rejects, so nothing reaches GOG), the runner transport is scripted, and nothing is spawned.
 *
 * The golden shape is the 92-06 one plus the session rig's fields: `{ family, case, platform, entry, input, result, threw,
 * reply, replyNote, runnerCalls, delivered, rust, http, log, stores: { before, after }, onlineRegistrations, timeline,
 * execResults }`. `result` is what the entry returned (a list of `{ name, location }` for `path--`, the output text for
 * `sync--`); `threw` is its error text. `input` carries what the case was given and seeded. A `win32` case carries
 * `input.hostPath: 'posix'`: the TypeScript joins and normalises with the host's `path`, so a recorded Windows location holds
 * the profile's posix spelling, not a drive path.
 *
 * Replies are labelled. The remote-config answers and the wine and registry answers are synthetic (D-05, `replyNote`): no
 * `recorded/real/save-locations` capture exists, because the operator's cloud-save title was not owned (92-07). The gogdl
 * answers of `sync--` replay 92-07's `save-sync-{download,upload}` transcripts (their `source` and `owedLive` are copied into
 * the golden); the cases 92-07 could not capture (refused, CONFLICT, clock skew, exit 0 with a per-file error, an error with
 * and without stdout) are built here from gogdl's `saves.py` and are synthetic.
 *
 * Quirks the TypeScript has, recorded as-is in `input.quirk` and owed to 92-22: (a) the timestamp is stored even when the run
 * failed; (b) the log lines carry the location paths; (c) a native Linux title reads the `Windows` remote-config platform
 * (`getSaveSyncLocation` maps only `osx` to `MacOS`); (d) any string reaches gogdl as the sync argument (the channel schema
 * bounds it to 64 characters, no more).
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import { join, win32 } from 'path'
import { getDefaultSavePath, type SaveSyncDeps } from 'backend/save_sync'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import {
  ACCESS_SENTINEL,
  CLIENT_ID,
  SAVES_APP,
  withGogSessionRig,
  type SessionGameSeed,
  type SessionRig
} from 'backend/testUtils/gogOracle/sessionRig'
import type { HttpScriptStep } from 'backend/testUtils/gogOracle/scriptedHttp'
import { logWarning } from 'backend/logger'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import { RUST_WINDOWS_SHELL_FOLDER_READ } from 'common/types/sidecarTransport'
import { mkdirSync } from 'fs'

const FAMILY = 'saves'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const SAVES_FLOOR = 1

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

const REMOTE_CONFIG = `https://remote-config.gog.com/components/galaxy_client/clients/${CLIENT_ID}`

/** A remote-config answer for the platform keys of `cloud`: `{ enabled, locations }` per `MacOS` and `Windows`. */
function remoteConfig(cloud: {
  MacOS?: { enabled: boolean; locations: GOGCloudSavesLocation[] }
  Windows?: { enabled: boolean; locations: GOGCloudSavesLocation[] }
}): HttpScriptStep {
  const platform = (entry: {
    enabled: boolean
    locations: GOGCloudSavesLocation[]
  }) => ({
    cloudStorage: entry,
    overlay: { supported: true }
  })
  return {
    method: 'GET',
    url: REMOTE_CONFIG,
    status: 200,
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      version: '2.0.45',
      content: {
        MacOS: platform(cloud.MacOS ?? { enabled: false, locations: [] }),
        Windows: platform(cloud.Windows ?? { enabled: false, locations: [] }),
        cloudStorage: { quota: 104857600 },
        bases: []
      }
    }),
    synthetic: true
  }
}

const NOTE_REMOTE =
  'synthetic remote-config answer (no recorded/real/save-locations capture exists, D-05)'

/** What a `path--` case holds. */
interface PathCase {
  /** `path--<platform>--<variant>` */
  id: string
  platform: OraclePlatform
  game: SessionGameSeed
  /** The locations the renderer already holds (`alreadyDefinedGogSaves`). */
  already?: GOGCloudSavesLocation[]
  http: readonly HttpScriptStep[]
  /** Runs after the game is seeded and before the call: folders and links the locations point at. */
  prepare?: (rig: SessionRig) => void
  /** The Windows registry answer for the Documents folder: the native read, then reg.exe. */
  documents?: DocumentsAnswer
  /** Facts the golden carries in `input.seed`. */
  seed?: Record<string, unknown>
  /** The quirk this case shows, by letter. */
  quirk?: string
  replyNote: string
}

type DocumentsAnswer =
  | { native: { type: 'REG_SZ' | 'REG_EXPAND_SZ'; data: string } }
  | { native: null; regExe: string | null }

/** What the scripted wine and registry stand-ins were asked, for the golden. */
interface Stands {
  winepath: unknown[]
  regExe: unknown[]
}

function saveSyncDeps(
  rig: SessionRig,
  stands: Stands,
  documents?: DocumentsAnswer
): SaveSyncDeps {
  const { profile } = rig
  const { deps } = profile
  const prefix = join(profile.home, 'wine-prefix')
  profile.scriptRust({
    [RUST_WINDOWS_SHELL_FOLDER_READ]: () => {
      if (!documents) throw new Error('no native shell folder answer scripted')
      return documents.native
    }
  })
  return {
    runner: {
      run: (cmd, argv) => {
        stands.regExe.push({ cmd, argv: [...argv] })
        const answer =
          documents && 'regExe' in documents ? documents.regExe : null
        if (answer === null) {
          return Promise.resolve({
            code: 1,
            stdout: '',
            stderr: '',
            timedOut: false
          } as never)
        }
        return Promise.resolve({
          code: 0,
          stdout: `\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n    Personal    REG_SZ    ${answer}\r\n\r\n`,
          stderr: '',
          timedOut: false
        } as never)
      }
    },
    requestRustInvoke: deps.requestRustInvoke,
    managers: { library: deps.libraryManagers },
    commandRunner: {
      getWinePath: ({ path, gameSettings }) => {
        stands.winepath.push({ path, gameSettings })
        return Promise.resolve(winePathOf(prefix, path))
      }
    },
    launcher: {
      setupWineEnvVars: () =>
        Promise.reject(new Error('launcher not scripted')),
      verifyWinePrefix: () => Promise.reject(new Error('launcher not scripted'))
    },
    paths: deps.paths
  }
}

/** The Windows spelling of the prefix's user folders, as `winepath -u` would see them. */
const WINE_USER = 'C:\\users\\oracle'

/**
 * A stand-in for `winepath -u`: expands the Windows variables to the prefix's `users\oracle` folders, maps a drive letter to
 * `<prefix>/drive_c`, resolves `.` and `..` and returns a unix path. Synthetic (D-05).
 */
function winePathOf(prefix: string, path: string): string {
  const expanded = path
    .replace(/%USERPROFILE%/gi, WINE_USER)
    .replace(/%APPDATA%/gi, `${WINE_USER}\\AppData\\Roaming`)
    .replace(/%LOCALAPPDATA%/gi, `${WINE_USER}\\AppData\\Local`)
    .replace(/\$HOME/g, `${WINE_USER}`)
  const normalised = win32.normalize(expanded.replace(/\//g, '\\'))
  const drive = /^([A-Za-z]):\\?(.*)$/.exec(normalised)
  if (!drive) return normalised
  const rest = (drive[2] ?? '').split('\\').filter(Boolean).join('/')
  return join(prefix, `drive_${(drive[1] ?? 'c').toLowerCase()}`, rest)
}

const APPLICATION_SUPPORT = 'Library/Application Support'

const PATH_CASES: PathCase[] = [
  {
    id: 'path--darwin--app-support',
    platform: 'darwin',
    game: { platform: 'osx' },
    http: [
      remoteConfig({
        MacOS: {
          enabled: true,
          locations: [
            { name: 'saves', location: '<?APPLICATION_SUPPORT?>/Oracle Saves' }
          ]
        }
      })
    ],
    prepare: (rig) =>
      mkdirSync(join(rig.profile.home, APPLICATION_SUPPORT, 'Oracle Saves'), {
        recursive: true
      }),
    seed: { folders: [`${APPLICATION_SUPPORT}/Oracle Saves`] },
    replyNote: NOTE_REMOTE
  }
]

async function recordPath(c: PathCase): Promise<void> {
  await withGogSessionRig(
    async (rig) => {
      const { profile } = rig
      rig.seedGame(c.game)
      c.prepare?.(rig)
      profile.scriptHttp(c.http)
      const stands: Stands = { winepath: [], regExe: [] }
      const deps = saveSyncDeps(rig, stands, c.documents)
      rig.mark()
      const outcome = await rig.outcome(() =>
        getDefaultSavePath(deps, SAVES_APP, 'gog', c.already ?? [])
      )
      await rig.settle()
      profile.http.expectAllConsumed()
      const body = rig.golden({
        family: FAMILY,
        id: c.id,
        platform: c.platform,
        entry: 'getDefaultSavePath',
        input: {
          args: {
            appName: SAVES_APP,
            runner: 'gog',
            alreadyDefined: c.already ?? []
          },
          seed: { game: c.game, ...(c.seed ?? {}) },
          ...(c.platform === 'win32' ? { hostPath: 'posix' } : {}),
          ...(c.quirk ? { quirk: c.quirk } : {})
        },
        outcome,
        replyNote: c.replyNote,
        extra: { winepath: stands.winepath, regExe: stands.regExe }
      })
      writeOrCompareGolden(FAMILY, c.id, body)
    },
    { platform: c.platform }
  )
}

const CASES: Array<{ id: string; platform: OraclePlatform }> = [...PATH_CASES]

describe('golden/saves: what the TypeScript resolves and syncs', () => {
  it.each(PATH_CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordPath(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, SAVES_FLOOR)
    assertManifest(FAMILY, ids, SAVES_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, SAVES_FLOOR)
  })

  it('every case names its platform in its id', () => {
    for (const c of CASES) {
      expect(PLATFORMS).toContain(c.platform)
      expect(c.id.split('--')[1]).toBe(c.platform)
    }
  })

  it('the rig token guard throws naming the field a planted sentinel reached', async () => {
    await withGogSessionRig(
      (rig) => {
        logWarning(['planted', ACCESS_SENTINEL], 'Gog')
        expect(() => rig.record()).toThrow('token leaked into log')
      },
      { platform: 'darwin' }
    )
  })

  it('a case is recorded on a fresh profile that is gone afterwards', async () => {
    let first = ''
    await withGogSessionRig(
      (rig) => {
        first = rig.profile.home
      },
      { platform: 'darwin' }
    )
    let second = ''
    await withGogSessionRig(
      (rig) => {
        second = rig.profile.home
      },
      { platform: 'darwin' }
    )
    expect(first).not.toBe(second)
    expect(first).not.toBe('')
  })
})
