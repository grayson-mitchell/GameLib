/**
 * The GOG runner oracle (92-06, D-13, D-18): what the deployed TypeScript sends to Rust for each gogdl subcommand on each
 * host platform, recorded as `golden/runner/<case>.json` in the `gamelib-gog` fixtures.
 *
 * Every case drives the real entry point at its call site (`getInstallInfo`, `GOGUser.login`, `GOGGame.install`, ...) over
 * the real `runRunnerCommand` and the real `createRunnerAdapter`, whose `requestRustInvoke` is the scripted transport of
 * `gogOracle/scriptedRunner.ts`. What a golden pins is therefore exactly the `launch_runner_call` request Rust's
 * `call_runner` receives (argv with `--auth-config-path`, env pairs with `GOGDL_CONFIG_PATH`, the runner, the log targets,
 * `logMessagePrefix`, `logSanitizer`, `abortId`, `observe`), the `ExecResult` the call settled with, and the chunks the
 * caller's `onOutput` received. Each reply is a labelled synthetic one (D-05) that ends the flow right after the call: the
 * flows themselves belong to 92-08 through 92-12.
 *
 * The golden shape is `{ family, case, platform, entry, input, reply, runnerCalls, delivered, result, rust }`. 92-13 and 92-14
 * replay it, so change it in both places or neither. `reply`, `delivered` and `result.execResults` are aligned with
 * `runnerCalls`. `input` is `{ args, seed }`: what the entry was given and what the profile was seeded with. `result.returned`
 * is what the entry returned, or `result.threw` the error text. A call that is not `launch_runner_call` is in `rust`.
 *
 * The "redacted log line" of 88 D-14 is Rust's since 88.2-22 (`call_runner.rs` builds and redacts it, gamelib-launch
 * `golden/runner` pins it), so these goldens pin the line's INPUTS: the argv, the env pairs, `logMessagePrefix` and the
 * `logSanitizer` name. 92-14 asserts the seam passes them on.
 *
 * Launch is not here: it is recorded in 92-10's `golden/launch`, because its pre-call path is the launch funnel.
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens; the default compares.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden,
  withGogOracleProfile,
  type GogOracleProfile,
  type GogOracleProfileOptions,
  type OraclePlatform
} from 'backend/testUtils/gogOracle/harness'
import type {
  RunnerReply,
  RunnerScriptStep
} from 'backend/testUtils/gogOracle/scriptedRunner'
import type { VersionProbeDeps } from 'backend/utils/helperBinaries'
import { GOGUser } from 'backend/storeManagers/gog/user'
import { updateRedist } from 'backend/storeManagers/gog/redist'
import type { InstallPlatform } from 'common/types'
import type {
  GogGameInfo,
  GOGCredentials,
  GogInstallPlatform
} from 'common/types/gog'

/**
 * `getGogdlVersion` as the sidecar ran it before 92.1-04 made the channel native (the Rust `gog_version`): `gogdl --version` over
 * the GOG manager's runner, its text, or `invalid` when the run failed. The helper left `utils/helperBinaries` with its sidecar
 * registration, so the recorded `version` and `alt-bin` cases keep their entry point here until 92.1-16 deletes this harness.
 */
async function getGogdlVersion(deps: VersionProbeDeps): Promise<string> {
  const { stdout, error } = await deps.libraryManagers['gog'].runRunnerCommand(
    ['--version'],
    { abortId: 'gogdl-version' }
  )
  if (error) return 'invalid'
  return stdout
}

const FAMILY = 'runner'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const RUNNER_FLOOR = 33

const APP = '1000000001'

// ---------------------------------------------------------------------------------------------
// Synthetic replies, labelled as such (D-05). None of them is a capture.
// ---------------------------------------------------------------------------------------------

/** Clean exit, nothing printed: the flow under test ends right after the call. */
const NOTHING: RunnerReply = { source: 'synthetic', chunks: [] }

/** A failed run that printed one line of progress-free text, so `onOutput` has something to deliver. */
const FAILS_AFTER_ONE_LINE: RunnerReply = {
  source: 'synthetic',
  chunks: [{ pipe: 'stderr', text: 'synthetic gogdl line\n' }],
  exit: { code: 1, signal: null }
}

/** The credentials object `gogdl auth` prints, with every secret as `<TOKEN>` and the user id as `<USER_ID>`. */
const CREDENTIALS: GOGCredentials = {
  access_token: '<TOKEN>',
  expires_in: 3600,
  token_type: 'bearer',
  scope: '',
  session_id: '<TOKEN>',
  refresh_token: '<TOKEN>',
  user_id: '<USER_ID>',
  loginType: 0
}

const authReply = (): RunnerReply => ({
  source: 'synthetic',
  chunks: [{ pipe: 'stdout', text: `${JSON.stringify(CREDENTIALS)}\n` }]
})

// ---------------------------------------------------------------------------------------------
// Platforms
// ---------------------------------------------------------------------------------------------

interface PlatformFacts {
  /** What `getInstallInfo` and the game's `install.platform` call the platform. */
  gog: GogInstallPlatform
  /** What `install()` is asked to install. */
  install: InstallPlatform
}

const PLATFORMS: Readonly<Record<OraclePlatform, PlatformFacts>> = {
  darwin: { gog: 'osx', install: 'Mac' },
  linux: { gog: 'linux', install: 'linux' },
  win32: { gog: 'windows', install: 'Windows' }
}

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

/** A library entry for a made-up title; `installed` adds the install record `repair`, `update` and `save-sync` read. */
function libraryGame(
  profile: GogOracleProfile,
  installed?: GogInstallPlatform
): GogGameInfo {
  return {
    runner: 'gog',
    app_name: APP,
    title: 'Oracle Quest',
    art_cover: '',
    art_square: '',
    folder_name: 'Oracle Quest',
    install: installed
      ? {
          platform: installed,
          install_path: join(profile.home, 'Games', 'Oracle Quest'),
          executable: '',
          install_size: '1 GB',
          is_dlc: false,
          version: '1.0',
          language: 'en-US',
          buildId: '1000',
          installedDLCs: [],
          installedWithDLCs: false
        }
      : {},
    is_installed: installed !== undefined,
    canRunOffline: false
  }
}

/** What a case's profile is seeded with, as the golden's `input.seed` records it. */
interface Seed {
  loggedIn?: boolean
  library?: 'known' | 'installed'
  credentials?: 'cached'
  privateBranchPassword?: '<TOKEN>'
  settings?: GogOracleProfileOptions['settings']
}

interface RunnerCase {
  /** `<command>--<platform>[--<variant>]` */
  id: string
  platform: OraclePlatform
  /** The entry point under test, as the golden names it. */
  entry: string
  seed: Seed
  /** What the entry is given; path-normalised into the golden. */
  args: (profile: GogOracleProfile) => Record<string, unknown>
  /** The runner script: each step is a labelled synthetic reply. */
  script: readonly RunnerScriptStep[]
  run: (
    profile: GogOracleProfile,
    args: Record<string, unknown>
  ) => Promise<unknown>
}

function seedProfile(
  profile: GogOracleProfile,
  seed: Seed,
  gog: GogInstallPlatform
) {
  if (seed.loggedIn) {
    profile.deps.stores.gog.configStore.set('isLoggedIn', true)
  }
  if (seed.library === 'known') profile.seedLibrary([libraryGame(profile)])
  if (seed.library === 'installed') {
    profile.seedLibrary([libraryGame(profile, gog)])
  }
  if (seed.credentials === 'cached') {
    profile.deps.gogRuntime.credentials.put(CREDENTIALS)
  }
  if (seed.privateBranchPassword !== undefined) {
    profile.deps.stores.gog.privateBranchesStore.set(
      APP,
      seed.privateBranchPassword
    )
  }
}

/** One command's case on one platform. */
type CaseBody = Omit<RunnerCase, 'id' | 'platform'>

const everyPlatform = (
  command: string,
  build: (facts: PlatformFacts, platform: OraclePlatform) => CaseBody
): RunnerCase[] =>
  (Object.keys(PLATFORMS) as OraclePlatform[]).map((platform) => ({
    id: `${command}--${platform}`,
    platform,
    ...build(PLATFORMS[platform], platform)
  }))

const INFO_SEED: Seed = { loggedIn: true, library: 'known' }

const CASES: RunnerCase[] = [
  ...everyPlatform('version', () => ({
    entry: 'getGogdlVersion',
    seed: {},
    args: () => ({}),
    script: [
      {
        subcommand: '--version',
        reply: {
          source: 'synthetic',
          chunks: [{ pipe: 'stdout', text: '0.0.0-synthetic\n' }]
        }
      }
    ],
    run: (profile) =>
      getGogdlVersion({ libraryManagers: profile.deps.libraryManagers })
  })),

  ...everyPlatform('auth-refresh', () => ({
    entry: 'GOGUser.getCredentialsWithVerdict',
    seed: {},
    args: () => ({}),
    script: [{ subcommand: 'auth', reply: authReply() }],
    run: (profile) => GOGUser.getCredentialsWithVerdict(profile.deps)
  })),

  ...everyPlatform('auth-code', () => ({
    entry: 'GOGUser.login',
    seed: {},
    args: () => ({ code: '<TOKEN>' }),
    script: [
      {
        subcommand: 'auth',
        argv: ['--code'],
        reply: {
          source: 'synthetic',
          chunks: [{ pipe: 'stdout', text: '{"error": true}\n' }]
        }
      }
    ],
    run: (profile) => GOGUser.login(profile.deps, '<TOKEN>')
  })),

  ...everyPlatform('info', ({ gog }) => ({
    entry: 'GOGLibraryManager.getInstallInfo',
    seed: INFO_SEED,
    args: () => ({ appName: APP, installPlatform: gog }),
    script: [{ subcommand: 'info', reply: NOTHING }],
    run: (profile) => profile.gog.getInstallInfo(APP, gog)
  })),
  {
    id: 'info--darwin--branch-build',
    platform: 'darwin',
    entry: 'GOGLibraryManager.getInstallInfo',
    seed: INFO_SEED,
    args: () => ({
      appName: APP,
      installPlatform: 'osx',
      branch: 'beta',
      build: '12345'
    }),
    script: [
      { subcommand: 'info', argv: ['--branch', '--build'], reply: NOTHING }
    ],
    run: (profile) =>
      profile.gog.getInstallInfo(APP, 'osx', { branch: 'beta', build: '12345' })
  },
  {
    id: 'info--darwin--private-branch-password',
    platform: 'darwin',
    entry: 'GOGLibraryManager.getInstallInfo',
    seed: { ...INFO_SEED, privateBranchPassword: '<TOKEN>' },
    args: () => ({ appName: APP, installPlatform: 'osx' }),
    script: [{ subcommand: 'info', argv: ['--password'], reply: NOTHING }],
    run: (profile) => profile.gog.getInstallInfo(APP, 'osx')
  },

  ...everyPlatform('import', () => ({
    entry: 'GOGGame.importGame',
    seed: { library: 'known' },
    args: (profile) => ({
      appName: APP,
      folderPath: join(profile.home, 'Games', 'Oracle Quest')
    }),
    script: [{ subcommand: 'import', reply: NOTHING }],
    run: (profile, args) =>
      profile.game(APP).importGame(args.folderPath as string)
  })),

  ...everyPlatform('redist', () => ({
    entry: 'updateRedist',
    seed: { settings: { maxWorkers: 2 } },
    args: () => ({ redistToSync: ['ISI'] }),
    script: [{ subcommand: 'redist', reply: FAILS_AFTER_ONE_LINE }],
    run: (profile) => updateRedist(profile.deps, ['ISI'])
  })),

  ...everyPlatform('download', ({ install }) => ({
    entry: 'GOGGame.install',
    seed: { library: 'known' },
    args: (profile) => ({
      appName: APP,
      path: join(profile.home, 'Games'),
      platformToInstall: install,
      installLanguage: 'en-US'
    }),
    // The credentials `gogdl auth` runs first, because nothing is cached; then the download itself.
    script: [
      { subcommand: 'auth', reply: authReply() },
      { subcommand: 'download', reply: FAILS_AFTER_ONE_LINE }
    ],
    run: (profile, args) =>
      profile.game(APP).install({
        path: args.path as string,
        installDlcs: [],
        platformToInstall: install,
        installLanguage: 'en-US'
      })
  })),

  ...everyPlatform('repair', ({ gog }) => ({
    entry: 'GOGGame.repair',
    seed: { library: 'installed', credentials: 'cached' },
    args: () => ({ appName: APP, installPlatform: gog }),
    script: [{ subcommand: 'repair', reply: NOTHING }],
    run: (profile) => profile.game(APP).repair()
  })),

  ...everyPlatform('update', ({ gog }) => ({
    entry: 'GOGGame.update',
    seed: { library: 'installed', credentials: 'cached' },
    args: () => ({ appName: APP, installPlatform: gog }),
    script: [{ subcommand: 'update', reply: FAILS_AFTER_ONE_LINE }],
    run: (profile) => profile.game(APP).update()
  })),

  ...everyPlatform('save-sync', ({ gog }) => ({
    entry: 'GOGGame.syncSaves',
    seed: { library: 'installed', credentials: 'cached' },
    args: (profile) => ({
      appName: APP,
      arg: '--skip-upload',
      gogSaves: [{ name: 'saves', location: join(profile.home, 'Saves') }],
      installPlatform: gog
    }),
    script: [
      {
        subcommand: 'save-sync',
        reply: {
          source: 'synthetic',
          chunks: [{ pipe: 'stdout', text: '1700000000.0\n' }]
        }
      }
    ],
    run: (profile, args) =>
      profile
        .game(APP)
        .syncSaves(
          args.arg as string,
          join(profile.home, 'Saves'),
          args.gogSaves as Array<{ name: string; location: string }>
        )
  })),

  {
    id: 'alt-bin--darwin',
    platform: 'darwin',
    entry: 'getGogdlVersion',
    seed: { settings: { altGogdlBin: '/opt/gogdl-alt/gogdl' } },
    args: () => ({}),
    script: [
      {
        subcommand: '--version',
        reply: {
          source: 'synthetic',
          chunks: [{ pipe: 'stdout', text: '0.0.0-synthetic\n' }]
        }
      }
    ],
    run: (profile) =>
      getGogdlVersion({ libraryManagers: profile.deps.libraryManagers })
  }
]

async function recordCase(c: RunnerCase): Promise<void> {
  await withGogOracleProfile(
    async (profile) => {
      profile.scriptRunner(c.script)
      seedProfile(profile, c.seed, PLATFORMS[c.platform].gog)
      const args = c.args(profile)
      let result: Record<string, unknown>
      try {
        result = { returned: (await c.run(profile, args)) ?? null }
      } catch (error) {
        result = { threw: String(error) }
      }
      profile.rust.expectAllConsumed()
      const recorded = profile.takeRecorded()
      writeOrCompareGolden(FAMILY, c.id, {
        family: FAMILY,
        case: c.id,
        platform: c.platform,
        entry: c.entry,
        input: { args: profile.normaliseValue(args), seed: c.seed },
        reply: recorded.replies,
        runnerCalls: recorded.runnerCalls,
        delivered: recorded.delivered,
        result: {
          ...profile.normaliseValue(result),
          execResults: recorded.execResults
        },
        rust: recorded.rust
      })
    },
    {
      platform: c.platform,
      ...(c.seed.settings ? { settings: c.seed.settings } : {})
    }
  )
}

describe('golden/runner: what the TS asks gogdl to do', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, RUNNER_FLOOR)
    assertManifest(FAMILY, ids, RUNNER_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, RUNNER_FLOOR)
  })

  it('every case names its platform in its id, and each subcommand runs on all three platforms', () => {
    for (const c of CASES) expect(c.id.split('--')[1]).toBe(c.platform)
    const commands = new Set(CASES.map((c) => c.id.split('--')[0]))
    expect([...commands].sort()).toEqual([
      'alt-bin',
      'auth-code',
      'auth-refresh',
      'download',
      'import',
      'info',
      'redist',
      'repair',
      'save-sync',
      'update',
      'version'
    ])
    for (const command of commands) {
      if (command === 'alt-bin') continue
      for (const platform of Object.keys(PLATFORMS)) {
        expect(CASES.map((c) => c.id)).toContain(`${command}--${platform}`)
      }
    }
  })

  it('launch is not recorded here: golden/launch (92-10) owns it', () => {
    expect(CASES.filter((c) => c.id.startsWith('launch'))).toEqual([])
  })
})
