/**
 * The nile runner oracle (92.2-04, D-13, D-15, D-18): what nile is asked to run.
 *
 * Every case drives the real TypeScript entry that sends a nile subcommand, through the real
 * `runRunnerCommand` and the real `createRunnerAdapter`, over a scripted `requestRustInvoke`, and records the
 * exact `launch_runner_call` request (argv, the `NILE_CONFIG_PATH` env, `logMessagePrefix`, `logSanitizer`,
 * `abortId`, `observe`) as a golden `runner/<case>.json` under the gamelib-nile fixtures. No expected value is
 * typed by hand: `GAMELIB_WRITE_NILE_GOLDEN=1` writes the goldens from the TypeScript and the default run
 * compares, so a hand edit of a golden fails.
 *
 * Each case runs on a fresh `withNileOracleProfile` (two-profile rule, the isolated arm) on an injected
 * platform. The replies are labelled synthetic: they only end each flow right after the call (the flows
 * themselves are 92.2-06 to 92.2-08), so what is pinned is the request. Case ids are `<what>--<platform>`.
 */
import { writeFileSync } from 'fs'
import { join } from 'path'
import { NileUser } from 'backend/storeManagers/nile/user'
import { deriveNilePaths } from 'backend/storeManagers/nile/constants'
import type {
  NileInstallMetadataInfo,
  NileLibraryEntry,
  NileRegisterData,
  NileUserData
} from 'common/types/nile'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withNileOracleProfile,
  writeOrCompareGolden,
  type NileOracleProfile,
  type Transcript,
  type OraclePlatform
} from 'backend/testUtils/nileOracle/harness'
import {
  createNileCaseRig,
  nileGolden,
  settle,
  type NileCaseRig,
  type NileRunnerStep
} from 'backend/testUtils/nileOracle/scriptedRunner'
import type { AppSettings } from 'common/types'

/**
 * `getNileVersion` as it stood before 92.3-15 made it the native `nile_version` channel: the one `--version` run the oracle records. A local copy,
 * so the oracle keeps its recording while `utils/helperBinaries` no longer carries the function (92.3-16 deletes this suite with the TypeScript it proves).
 */
async function getNileVersion(deps: {
  libraryManagers: {
    nile: { runRunnerCommand: (...args: any[]) => Promise<any> }
  }
}): Promise<string> {
  const { stdout, error } = await deps.libraryManagers['nile'].runRunnerCommand(
    ['--version'],
    { abortId: 'nile-version' }
  )
  if (error) return 'invalid'
  return stdout
}

const FAMILY = 'runner'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 42

const PLATFORMS: readonly OraclePlatform[] = ['darwin', 'linux', 'win32']

interface RunnerCase {
  /** The case id without its platform suffix. */
  name: string
  /** The entry driven, as `Class.method`. */
  entry: string
  input:
    | Record<string, unknown>
    | ((profile: NileOracleProfile) => Record<string, unknown>)
  /** The labelled synthetic reply (or replies) that end the flow right after the call. */
  script:
    | readonly NileRunnerStep[]
    | ((profile: NileOracleProfile) => readonly NileRunnerStep[])
  settings?: Partial<AppSettings>
  /** Seeds the profile (files under the nile config dir, the signed-in user) before the entry runs. */
  prepare?(profile: NileOracleProfile, rig: NileCaseRig): void
  drive(rig: NileCaseRig, profile: NileOracleProfile): Promise<unknown>
}

const APP = 'oracle-app-0001'
const USER: NileUserData = { user_id: 'synthetic-user', name: 'Synthetic User' }
const REGISTER: NileRegisterData = {
  code: 'synthetic-code-0001',
  code_verifier: 'synthetic-verifier-0001',
  serial: 'synthetic-serial-0001',
  client_id: 'synthetic-client-0001'
}

const EMPTY = { stdout: '', stderr: '' }

/** A signed-in user: the persisted config the flows check before they run nile. */
function signIn(rig: NileCaseRig): void {
  rig.deps.stores.nile.configStore.set('userData', USER)
}

/** `library.json` and `installed.json` for one installed game, the files `getGameInfo` loads. */
function seedInstalledGame(profile: NileOracleProfile): string {
  const installPath = join(profile.home, 'Games', 'Oracle App')
  const entry: NileLibraryEntry = {
    id: APP,
    product: {
      id: APP,
      title: 'Oracle App',
      productDetail: {
        iconUrl: 'https://example.invalid/icon.png',
        details: {
          backgroundUrl1: '',
          backgroundUrl2: '',
          developer: 'Synthetic Dev',
          esrbRatins: '',
          gameModes: [],
          genres: ['Synthetic'],
          keywords: [],
          legacyProductIds: [],
          logoUrl: '',
          otherDevelopers: [],
          pegiRating: '',
          pgCrownImageUrl: '',
          publisher: 'Synthetic Pub',
          releaseDate: '2020-01-01',
          screenshots: [],
          shortDescription: 'A synthetic game',
          trailerImageUrl: '',
          uskRating: '',
          videos: [],
          websites: { official: null, steam: null, support: null, gog: null }
        }
      }
    }
  }
  const installed: NileInstallMetadataInfo[] = [
    { id: APP, version: '1.0.0', path: installPath, size: 1024 }
  ]
  const dir = deriveNilePaths(profile.paths).nileConfigPath
  writeFileSync(join(dir, 'library.json'), JSON.stringify([entry]))
  writeFileSync(join(dir, 'installed.json'), JSON.stringify(installed))
  return installPath
}

/** An error exit in the transcript shape: the flow ends on `res.error` right after the call. */
function failingTranscript(
  caseId: string,
  chunks: Transcript['chunks']
): Transcript {
  return {
    caseId,
    chunks,
    meta: { exit: { code: 1, signal: null } },
    text: chunks.map((c) => c.text).join('')
  }
}

const CASES: RunnerCase[] = [
  {
    name: 'version',
    entry: 'getNileVersion',
    input: {},
    script: [
      {
        label: 'synthetic: nile prints its version on stdout',
        argv: ['--version'],
        reply: { stdout: '1.2.0', stderr: '' }
      }
    ],
    drive: (rig) => getNileVersion(rig.deps)
  },
  {
    name: 'library-sync',
    entry: 'NileLibraryManager.refresh',
    input: { signedIn: true },
    script: [
      {
        label: 'synthetic: a sync that prints one line and exits 0',
        argv: ['library', 'sync'],
        transcript: {
          caseId: 'synthetic-library-sync',
          chunks: [
            { pipe: 'stderr', delayMs: 0, text: 'synthetic sync line\n' }
          ],
          meta: { exit: { code: 0, signal: null } },
          text: 'synthetic sync line\n'
        }
      }
    ],
    prepare: (_profile, rig) => signIn(rig),
    drive: (rig) => rig.manager.refresh()
  },
  {
    name: 'list-updates',
    entry: 'NileLibraryManager.listUpdateableGames',
    input: { signedIn: true },
    script: [
      {
        label: 'synthetic: nothing to update',
        argv: ['list-updates', '--json'],
        reply: { stdout: '[]', stderr: '' }
      }
    ],
    prepare: (_profile, rig) => signIn(rig),
    drive: (rig) => rig.manager.listUpdateableGames()
  },
  {
    name: 'install-info',
    entry: 'NileLibraryManager.getInstallInfo',
    input: { appName: APP },
    script: [
      {
        label: 'synthetic: the install size nile reports',
        argv: ['install', '--info', '--json', APP],
        reply: { stdout: '{"download_size": 2048}', stderr: '' }
      }
    ],
    prepare: (profile) => void seedInstalledGame(profile),
    drive: (rig) => {
      rig.manager.loadGamesInAccount()
      return rig.manager.getInstallInfo(APP)
    }
  },
  {
    name: 'install',
    entry: 'NileGame.install',
    input: (p) => ({ appName: APP, path: join(p.home, 'Games') }),
    script: (p) => [
      {
        label: 'synthetic: an install that fails right after one progress line',
        argv: ['install', '--base-path', join(p.home, 'Games'), APP],
        transcript: failingTranscript('synthetic-install', [
          { pipe: 'stderr', delayMs: 0, text: 'synthetic install line\n' }
        ])
      }
    ],
    drive: (rig, profile) =>
      rig.manager.getGame(APP).install({
        path: join(profile.home, 'Games'),
        platformToInstall: 'Windows'
      })
  },
  {
    name: 'install-max-workers',
    entry: 'NileGame.install',
    input: (p) => ({
      appName: APP,
      path: join(p.home, 'Games'),
      maxWorkers: 4
    }),
    settings: { maxWorkers: 4 },
    script: (p) => [
      {
        label: 'synthetic: an install that fails right after one progress line',
        argv: [
          'install',
          '--base-path',
          join(p.home, 'Games'),
          '--max-workers',
          '4',
          APP
        ],
        transcript: failingTranscript('synthetic-install', [
          { pipe: 'stderr', delayMs: 0, text: 'synthetic install line\n' }
        ])
      }
    ],
    drive: (rig, profile) =>
      rig.manager.getGame(APP).install({
        path: join(profile.home, 'Games'),
        platformToInstall: 'Windows'
      })
  },
  {
    name: 'import',
    entry: 'NileGame.importGame',
    input: (p) => ({
      appName: APP,
      folderPath: join(p.home, 'Games', 'Oracle App')
    }),
    script: (p) => [
      {
        label: 'synthetic: an import cancelled by the app quit',
        argv: ['import', '--path', join(p.home, 'Games', 'Oracle App'), APP],
        reply: { ...EMPTY, abort: true }
      }
    ],
    drive: (rig, profile) =>
      rig.manager
        .getGame(APP)
        .importGame(join(profile.home, 'Games', 'Oracle App'))
  },
  {
    name: 'verify',
    entry: 'NileGame.repair',
    input: { appName: APP },
    script: (p) => [
      {
        label: 'synthetic: a verify that fails',
        argv: ['verify', '--path', join(p.home, 'Games', 'Oracle App'), APP],
        reply: { ...EMPTY, error: 'Process exited with code 1' }
      }
    ],
    prepare: (profile) => void seedInstalledGame(profile),
    drive: (rig) => rig.manager.getGame(APP).repair()
  },
  {
    name: 'uninstall',
    entry: 'NileGame.uninstall',
    input: { appName: APP },
    script: [
      {
        label: 'synthetic: an uninstall that fails',
        argv: ['uninstall', APP],
        reply: { ...EMPTY, error: 'Process exited with code 1' }
      }
    ],
    drive: (rig) => rig.manager.getGame(APP).uninstall()
  },
  {
    name: 'update',
    entry: 'NileGame.update',
    input: { appName: APP },
    script: [
      {
        label: 'synthetic: an update cancelled by the app quit',
        argv: ['update', APP],
        reply: { ...EMPTY, abort: true }
      }
    ],
    drive: (rig) => rig.manager.getGame(APP).update()
  },
  {
    name: 'update-max-workers',
    entry: 'NileGame.update',
    input: { appName: APP, maxWorkers: 4 },
    settings: { maxWorkers: 4 },
    script: [
      {
        label: 'synthetic: an update cancelled by the app quit',
        argv: ['update', '--max-workers', '4', APP],
        reply: { ...EMPTY, abort: true }
      }
    ],
    drive: (rig) => rig.manager.getGame(APP).update()
  },
  {
    name: 'login-data',
    entry: 'NileUser.getLoginData',
    input: {},
    script: [
      {
        label: 'synthetic: the PKCE login data nile prints (fake values)',
        argv: ['auth', '--login', '--non-interactive'],
        reply: {
          stdout: JSON.stringify({
            url: 'https://example.invalid/ap/signin?synthetic=1',
            client_id: REGISTER.client_id,
            code_verifier: REGISTER.code_verifier,
            serial: REGISTER.serial
          }),
          stderr: ''
        }
      }
    ],
    drive: (rig) => NileUser.getLoginData(rig.deps)
  },
  {
    name: 'register',
    entry: 'NileUser.login',
    input: { ...REGISTER },
    script: [
      {
        label: 'synthetic: a register that prints no success line',
        argv: [
          'register',
          '--code',
          REGISTER.code,
          '--code-verifier',
          REGISTER.code_verifier,
          '--serial',
          REGISTER.serial,
          '--client-id',
          REGISTER.client_id
        ],
        reply: { stdout: '', stderr: 'synthetic: no success line' }
      }
    ],
    drive: (rig) => NileUser.login(rig.deps, REGISTER)
  },
  {
    name: 'logout',
    entry: 'NileUser.logout',
    input: {},
    script: [
      {
        label: 'synthetic: a sign-out that succeeds',
        argv: ['auth', '--logout'],
        reply: { ...EMPTY }
      }
    ],
    prepare: (_profile, rig) => signIn(rig),
    drive: (rig) => NileUser.logout(rig.deps)
  }
]

const caseIds = CASES.flatMap((c) => PLATFORMS.map((p) => `${c.name}--${p}`))

describe('golden/runner', () => {
  it.each(
    CASES.flatMap((c) =>
      PLATFORMS.map(
        (platform) => [`${c.name}--${platform}`, c, platform] as const
      )
    )
  )('%s', async (caseId, c, platform) => {
    await withNileOracleProfile(
      async (profile) => {
        const script =
          typeof c.script === 'function' ? c.script(profile) : c.script
        const input = typeof c.input === 'function' ? c.input(profile) : c.input
        const rig = createNileCaseRig(profile, script, {
          settings: c.settings
        })
        c.prepare?.(profile, rig)
        const result = await settle(() => c.drive(rig, profile))
        rig.runner.expectAllConsumed()
        writeOrCompareGolden(
          FAMILY,
          caseId,
          nileGolden(
            profile,
            rig,
            { family: FAMILY, caseId, entry: c.entry, input },
            result
          )
        )
      },
      { platform }
    )
  })

  it('records the manifest and holds one golden per case', () => {
    syncManifest(FAMILY, caseIds, CASE_FLOOR)
    assertManifest(FAMILY, caseIds, CASE_FLOOR)
  })

  it('an empty case list fails the floor guard', () => {
    expectEmptyCasesToFail(FAMILY, CASE_FLOOR)
  })
})
