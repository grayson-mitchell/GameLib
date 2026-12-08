/**
 * The legendary library oracle, the reads that run legendary (91-08, D-13): `refresh`, `getInstallInfo`,
 * `listUpdateableGames` and `changeGameInstallPath` of the real `LegendaryLibraryManager`, recorded from the
 * TypeScript through the scripted runner of 91-06 over the real 91-03 and 91-04 transcripts. The Rust ops that
 * replace them are held to the argv, the env, the abort ids, the store writes, the frontend messages and the
 * log lines recorded here.
 *
 * Every case is a golden `library_runner/<case>.json`: the rig's record (see `libraryRig.ts`) plus
 * `runnerCalls`, the calls the scripted runner saw in the shape the Rust replay also records (argv, runner,
 * env with `LEGENDARY_CONFIG_PATH` normalised, abort id, log message prefix, whether an observer was given),
 * and `rustInvocations`, the `launch_epic_service_offline` asks. The transcript that answers each call is
 * named in the case id and delivered at the `recorded` fragmentation; a synthetic one is labelled as such in
 * its own meta (`list-network-down`). The seeds, `library_runner/seed/<seed>/`, are synthetic config trees
 * (D-03). `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes goldens and seeds; the default compares.
 *
 * A recorded answer that looks wrong is kept as recorded (D-15, D-20); the SUMMARY lists those. Among them: a
 * manifest-less `info` answer is run four times (the initial run and three retries), not three.
 */
import { join } from 'path'
import {
  assertManifest,
  expectEmptyCasesToFail,
  loadTranscript,
  syncManifest,
  syncSeeds,
  writeOrCheckSeed,
  writeOrCompareGolden,
  type Transcript
} from 'backend/testUtils/legendaryOracle/harness'
import {
  attribute,
  installedEntry,
  installedFile,
  metadataFile,
  withLibraryRig,
  type LibraryRig,
  type LibraryRigOptions
} from 'backend/testUtils/legendaryOracle/libraryRig'
import type { RunnerScriptStep } from 'backend/testUtils/legendaryOracle/scriptedRunner'

const SLICE = 'library_runner'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const RUNNER_FLOOR = 35

type Json = Record<string, unknown>
type Seed = Record<string, string>

interface RunnerCase {
  id: string
  fn: string
  seed: string
  options?: Pick<
    LibraryRigOptions,
    'setup' | 'online' | 'epicOffline' | 'script'
  >
  run: (rig: LibraryRig) => Promise<Record<string, unknown> | void>
}

// ---------------------------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------------------------

const md = (app: string, title: string, override: Json = {}): Seed => ({
  [`metadata/${app}.json`]: metadataFile(app, title, override)
})
const installed = (...entries: Json[]): Seed => ({
  'installed.json': installedFile(entries)
})
const files = (...parts: Seed[]): Seed => Object.assign({}, ...parts) as Seed
const release = (app: string, ...names: string[]): Json => ({
  releaseInfo: [{ appId: app, id: `${app}-release-id`, platform: names }]
})
/** `user.json` is only read for its existence (`LegendaryUser.isLoggedIn`). */
const LOGGED_IN: Seed = { 'user.json': '{"synthetic": true}\n' }
const asset = (app: string, version: string): Json => ({
  app_name: app,
  asset_id: app,
  build_version: version,
  catalog_item_id: `${app}-catalog-id`,
  label_name: 'Live',
  namespace: 'oracle-namespace',
  metadata: {}
})
const assetsFile = (platforms: Record<string, Json[]>): Seed => ({
  'assets.json': `${JSON.stringify(platforms, null, 2)}\n`
})
const mac = (app: string, title: string, override: Json = {}): Json =>
  installedEntry(app, title, {
    platform: 'Mac',
    executable: `${app}.app`,
    install_path: `/Applications/Oracle Games/${title}`,
    ...override
  })

const SEEDS: Record<string, Seed> = {
  'logged-out': md('OracleNormal', 'Oracle Normal'),
  account: files(
    LOGGED_IN,
    md(
      'OracleNormal',
      'Oracle Normal',
      release('OracleNormal', 'Mac', 'Windows')
    ),
    md('OracleSecond', 'Oracle Second', release('OracleSecond', 'Windows')),
    md('UeNamespace', 'Ue Namespace', { namespace: 'ue' }),
    md('OracleMod', 'Oracle Mod', { categories: [{ path: 'mods' }] }),
    md('OracleManaged', 'Oracle Managed', {
      customAttributes: { ThirdPartyManagedApp: attribute('Origin') }
    }),
    installed(mac('OracleNormal', 'Oracle Normal'))
  ),
  'account-broken-metadata': files(
    LOGGED_IN,
    md('AccountGood', 'Account Good', release('AccountGood', 'Windows')),
    {
      'metadata/OracleNoMetadataKey.json': `${JSON.stringify({
        app_name: 'OracleNoMetadataKey',
        app_title: 'Oracle No Metadata Key'
      })}\n`
    }
  ),
  'updates-available': files(
    LOGGED_IN,
    installed(
      installedEntry('UpdA', 'Upd A', { version: '1' }),
      mac('UpdB', 'Upd B', { version: '2' }),
      installedEntry('UpdC', 'Upd C', { version: '3' })
    ),
    assetsFile({
      Windows: [asset('UpdA', '2'), asset('UpdC', '3')],
      Mac: [asset('UpdB', '3')]
    })
  ),
  'updates-none': files(
    LOGGED_IN,
    installed(installedEntry('UpdC', 'Upd C', { version: '3' })),
    assetsFile({ Windows: [asset('UpdC', '3')] })
  ),
  'updates-one': files(
    LOGGED_IN,
    installed(installedEntry('UpdA', 'Upd A', { version: '1' })),
    assetsFile({ Windows: [asset('UpdA', '2')] })
  ),
  'updates-missing-from-assets': files(
    LOGGED_IN,
    installed(
      installedEntry('UpdA', 'Upd A', { version: '1' }),
      installedEntry('UpdE', 'Upd E', { version: '1' })
    ),
    assetsFile({ Windows: [asset('UpdA', '1')] })
  ),
  'updates-assets-lack-the-platform': files(
    LOGGED_IN,
    installed(mac('UpdB', 'Upd B', { version: '2' })),
    assetsFile({ Windows: [asset('UpdB', '9')] })
  ),
  'updates-installed-unparsable': files(
    LOGGED_IN,
    { 'installed.json': '{ "UpdA": ' },
    assetsFile({ Windows: [asset('UpdA', '2')] })
  ),
  'updates-assets-unparsable': files(
    LOGGED_IN,
    installed(installedEntry('UpdA', 'Upd A', { version: '1' })),
    { 'assets.json': '{ "Windows": [' }
  ),
  'updates-files-missing': LOGGED_IN,
  'move-installed': files(
    LOGGED_IN,
    md(
      'OracleNormal',
      'Oracle Normal',
      release('OracleNormal', 'Mac', 'Windows')
    ),
    installed(mac('OracleNormal', 'Oracle Normal'))
  )
}

// ---------------------------------------------------------------------------------------------
// Real answers
// ---------------------------------------------------------------------------------------------

const CAPTURE_APP = 'a65a0afe57db4cd1ae1d3f38e5c536a2'

/** The JSON a `legendary info --json` transcript printed on stdout. */
function infoJson(transcript: string): unknown {
  const stdout = loadTranscript(transcript)
    .chunks.filter((chunk) => chunk.pipe === 'stdout')
    .map((chunk) => chunk.text)
    .join('')
  return JSON.parse(stdout)
}

/**
 * An `info --json` answer for a title that has launch options, labelled synthetic (D-04): every committed
 * real `info` transcript with a manifest has `launch_options: []` (the one real answer with options, ARK,
 * carries no manifest, so `getInstallInfo` would retry it). This is the real Iris answer with the real ARK
 * `launch_options` laid into it, delivered as the answer for `OracleNormal`.
 */
function infoWithLaunchOptions(caseId: string): Transcript {
  const answer = infoJson('info-json-Iris') as {
    game: { launch_options: unknown }
  }
  const options = (
    infoJson('info-json-aafc587fbf654758802c8e41e4fb3255') as {
      game: { launch_options: unknown }
    }
  ).game.launch_options
  answer.game.launch_options = options
  const text = `${JSON.stringify(answer)}\n`
  return {
    caseId,
    chunks: [{ pipe: 'stdout', delayMs: 0, text }],
    meta: { source: 'synthetic', exit: { code: 0, signal: null } },
    text
  }
}

const list = (transcript: string): RunnerScriptStep => ({
  argv: ['list', '--third-party'],
  transcript
})
const info = (
  app: string,
  platform: string,
  transcript: RunnerScriptStep['transcript'],
  extra: Partial<RunnerScriptStep> = {}
): RunnerScriptStep => ({
  argv: ['info', app, '--json', '--platform', platform],
  transcript,
  ...extra
})
const infoOffline = (
  app: string,
  platform: string,
  transcript: string
): RunnerScriptStep => ({
  argv: ['info', app, '--json', '--platform', platform, '--offline'],
  transcript
})
const moveStep = (transcript: string): RunnerScriptStep => ({
  match: (parts) => parts[0] === 'move',
  transcript
})

/** Runs `fn` with the rig, then asserts every non-repeating script step was used. */
const withScript = async (
  rig: LibraryRig,
  fn: () => Promise<void>
): Promise<void> => {
  await fn()
  rig.runner?.expectAllConsumed()
}

// ---------------------------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------------------------

const refreshCase = (
  branch: string,
  seed: string,
  options: RunnerCase['options']
): RunnerCase => ({
  id: `library_runner--refresh--${branch}`,
  fn: 'refresh',
  seed,
  options,
  run: async (rig) => {
    await withScript(rig, async () => {
      await rig.call('refresh()', () => rig.manager.refresh())
    })
  }
})

const installInfoCase = (
  branch: string,
  app: string,
  platform: 'Windows' | 'Mac',
  options: RunnerCase['options']
): RunnerCase => ({
  id: `library_runner--getinstallinfo--${branch}`,
  fn: 'getInstallInfo',
  seed: 'account',
  options,
  run: async (rig) => {
    await withScript(rig, async () => {
      await rig.call(
        `getInstallInfo(${JSON.stringify(app)}, ${platform})`,
        () => rig.manager.getInstallInfo(app, platform)
      )
    })
    // The retry case pins how many `info` runs one call makes (the initial one and three retries).
    return { infoRunnerCalls: rig.runner?.calls.length ?? 0 }
  }
})

const launchOptionsCase = (
  branch: string,
  app: string,
  platform: 'Windows' | 'Mac',
  options: RunnerCase['options']
): RunnerCase => ({
  id: `library_runner--getlaunchoptions--${branch}`,
  fn: 'getLaunchOptions',
  seed: 'account',
  options,
  run: async (rig) => {
    await rig.boot()
    await withScript(rig, async () => {
      await rig.call(`getLaunchOptions(${JSON.stringify(app)})`, () =>
        rig.manager.getLaunchOptions(app)
      )
    })
    return {
      synthetic: true,
      installPlatform: platform,
      infoRunnerCalls: rig.runner?.calls.length ?? 0
    }
  }
})

const updatesCase = (
  branch: string,
  seed: string,
  options: RunnerCase['options']
): RunnerCase => ({
  id: `library_runner--listupdateablegames--${branch}`,
  fn: 'listUpdateableGames',
  seed,
  options,
  run: async (rig) => {
    await withScript(rig, async () => {
      await rig.call('listUpdateableGames()', () =>
        rig.manager.listUpdateableGames()
      )
    })
  }
})

const NEW_PATH_PARTS = ['Games', 'Moved', 'Oracle Normal'] as const

const changePathCase = (
  branch: string,
  seed: string,
  options: RunnerCase['options'],
  app: string,
  prepare: (rig: LibraryRig) => Promise<void> | void = () => undefined
): RunnerCase => ({
  id: `library_runner--changegameinstallpath--${branch}`,
  fn: 'changeGameInstallPath',
  seed,
  options,
  run: async (rig) => {
    await prepare(rig)
    const newPath = join(rig.profile.home, ...NEW_PATH_PARTS)
    await withScript(rig, async () => {
      await rig.call(
        `changeGameInstallPath(${JSON.stringify(app)}, <HOME>/${NEW_PATH_PARTS.join('/')})`,
        () => rig.manager.changeGameInstallPath(app, newPath)
      )
    })
  }
})

const CASES: readonly RunnerCase[] = [
  // --- refresh ----------------------------------------------------------------------------
  refreshCase('not-logged-in-runs-nothing', 'logged-out', {
    script: []
  }),
  refreshCase('epic-offline-skips-the-list-and-reloads-from-disk', 'account', {
    script: [],
    epicOffline: true
  }),
  refreshCase('list-third-party-real-transcript', 'account', {
    script: [list('list-third-party')],
    epicOffline: false
  }),
  refreshCase('list-expired-token-logs-and-still-reloads', 'account', {
    script: [list('list-third-party-expired-token')],
    epicOffline: false
  }),
  refreshCase('list-network-down-synthetic-logs-and-still-reloads', 'account', {
    script: [list('list-network-down')],
    epicOffline: false
  }),
  refreshCase('list-empty-config-traceback-logs-and-still-reloads', 'account', {
    script: [
      { argv: ['list', '--third-party'], transcript: 'list-empty-config' }
    ],
    epicOffline: false
  }),
  refreshCase(
    'load-all-throws-is-logged-and-the-partial-library-stored',
    'account-broken-metadata',
    {
      script: [list('list-third-party')],
      epicOffline: false
    }
  ),

  // --- getInstallInfo ---------------------------------------------------------------------
  installInfoCase('cached-with-manifest-asks-nothing', CAPTURE_APP, 'Windows', {
    script: [],
    epicOffline: false,
    setup: (rig) => {
      rig.deps.stores.legendary.installStore.set(
        CAPTURE_APP,
        infoJson('info-json-installed') as never
      )
    }
  }),
  installInfoCase(
    'cache-without-manifest-asks-legendary',
    CAPTURE_APP,
    'Windows',
    {
      script: [
        info(
          CAPTURE_APP,
          'Windows',
          'info-json-a65a0afe57db4cd1ae1d3f38e5c536a2'
        )
      ],
      epicOffline: false,
      setup: (rig) => {
        rig.deps.stores.legendary.installStore.set(
          CAPTURE_APP,
          infoJson('info-json-unknown-app') as never
        )
      }
    }
  ),
  installInfoCase('real-info-windows', CAPTURE_APP, 'Windows', {
    script: [
      info(CAPTURE_APP, 'Windows', 'info-json-a65a0afe57db4cd1ae1d3f38e5c536a2')
    ],
    epicOffline: false
  }),
  installInfoCase('real-info-mac', 'Iris', 'Mac', {
    script: [info('Iris', 'Mac', 'info-json-Iris')],
    epicOffline: false
  }),
  installInfoCase('real-info-of-a-title-with-dlc', 'IrisContent', 'Mac', {
    script: [info('IrisContent', 'Mac', 'info-json-IrisContent')],
    epicOffline: false
  }),
  installInfoCase(
    'epic-offline-adds-the-offline-flag',
    CAPTURE_APP,
    'Windows',
    {
      script: [
        infoOffline(
          CAPTURE_APP,
          'Windows',
          'info-json-a65a0afe57db4cd1ae1d3f38e5c536a2'
        )
      ],
      epicOffline: true
    }
  ),
  installInfoCase(
    'manifest-less-answer-retries-then-throws',
    'gamelibunknownapp',
    'Windows',
    {
      script: [
        info('gamelibunknownapp', 'Windows', 'info-json-unknown-app', {
          repeat: true
        })
      ],
      epicOffline: false
    }
  ),
  installInfoCase(
    'manifest-less-answer-then-a-manifest-succeeds',
    CAPTURE_APP,
    'Windows',
    {
      script: [
        info(CAPTURE_APP, 'Windows', 'info-json-unknown-app'),
        info(
          CAPTURE_APP,
          'Windows',
          'info-json-a65a0afe57db4cd1ae1d3f38e5c536a2'
        )
      ],
      epicOffline: false
    }
  ),
  installInfoCase('unparsable-answer-throws', CAPTURE_APP, 'Windows', {
    script: [info(CAPTURE_APP, 'Windows', 'list-third-party')],
    epicOffline: false
  }),
  installInfoCase(
    'error-exit-with-empty-stdout-logs-and-throws',
    CAPTURE_APP,
    'Windows',
    {
      script: [info(CAPTURE_APP, 'Windows', 'list-empty-config')],
      epicOffline: false
    }
  ),

  // --- listUpdateableGames ----------------------------------------------------------------
  // --- getLaunchOptions -------------------------------------------------------------------
  // A title with no cached install info runs `legendary info <app> --json` and answers from that reply.
  launchOptionsCase('uncached-runs-info', 'OracleNormal', 'Mac', {
    script: [
      info(
        'OracleNormal',
        'Mac',
        infoWithLaunchOptions('info-with-launch-options')
      )
    ],
    epicOffline: false
  }),

  updatesCase('not-logged-in-is-empty', 'logged-out', { script: [] }),
  updatesCase('app-offline-is-empty', 'updates-available', {
    script: [],
    online: false
  }),
  updatesCase('epic-offline-is-empty-and-warns', 'updates-available', {
    script: [],
    epicOffline: true
  }),
  updatesCase('legendary-error-is-empty-and-logged', 'updates-available', {
    script: [list('list-third-party-expired-token')],
    epicOffline: false
  }),
  updatesCase('update-available-by-platform', 'updates-available', {
    script: [list('list-third-party')],
    epicOffline: false
  }),
  updatesCase('nothing-to-update', 'updates-none', {
    script: [list('list-third-party')],
    epicOffline: false
  }),
  updatesCase('one-game-to-update', 'updates-one', {
    script: [list('list-third-party')],
    epicOffline: false
  }),
  updatesCase(
    'installed-app-missing-from-assets-warns',
    'updates-missing-from-assets',
    {
      script: [list('list-third-party')],
      epicOffline: false
    }
  ),
  updatesCase(
    'assets-lacking-the-installed-platform-never-update',
    'updates-assets-lack-the-platform',
    {
      script: [list('list-third-party')],
      epicOffline: false
    }
  ),
  updatesCase(
    'installed-json-unparsable-warns',
    'updates-installed-unparsable',
    {
      script: [list('list-third-party')],
      epicOffline: false
    }
  ),
  updatesCase('assets-json-unparsable-warns', 'updates-assets-unparsable', {
    script: [list('list-third-party')],
    epicOffline: false
  }),
  updatesCase('both-files-missing-warns-twice', 'updates-files-missing', {
    script: [list('list-third-party')],
    epicOffline: false
  }),
  {
    id: 'library_runner--listupdateablegames--aborted-run-is-empty',
    fn: 'listUpdateableGames',
    seed: 'updates-available',
    options: {
      script: [{ ...list('list-third-party'), fragment: 'line' }],
      epicOffline: false
    },
    run: async (rig) => {
      await rig.call(
        'listUpdateableGames() aborted while legendary runs',
        async () => {
          const pending = rig.manager.listUpdateableGames()
          // The runner call is recorded as the run starts; one piece has been delivered by then.
          for (let turn = 0; turn < 1000; turn += 1) {
            if ((rig.runner?.calls.length ?? 0) > 0) break
            await Promise.resolve()
          }
          rig.runner?.aborts.call('legendary-check-updates')
          return pending
        }
      )
      rig.runner?.expectAllConsumed()
      return { abortCalls: [...(rig.runner?.aborts.calledIds ?? [])] }
    }
  },

  // --- changeGameInstallPath --------------------------------------------------------------
  changePathCase(
    'updates-memory-and-runs-move-skip-move',
    'move-installed',
    { script: [moveStep('move-skip-move')], epicOffline: false },
    'OracleNormal',
    async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleNormal")',
        () => rig.manager.getGameInfo('OracleNormal')?.install.install_path
      )
    }
  ),
  changePathCase(
    'library-entry-not-loaded-warns',
    'move-installed',
    { script: [moveStep('move-skip-move')], epicOffline: false },
    'OracleNormal',
    async (rig) => {
      await rig.boot()
    }
  ),
  changePathCase(
    'unknown-game-warns-twice-and-still-runs-move',
    'move-installed',
    { script: [moveStep('move-skip-move')], epicOffline: false },
    'NotInstalled',
    async (rig) => {
      await rig.boot()
    }
  ),
  changePathCase(
    'runner-error-is-logged',
    'move-installed',
    { script: [moveStep('install-unknown-app')], epicOffline: false },
    'OracleNormal',
    async (rig) => {
      await rig.boot()
      await rig.call(
        'getGameInfo("OracleNormal")',
        () => rig.manager.getGameInfo('OracleNormal')?.install.install_path
      )
    }
  )
]

const runCase = async (c: RunnerCase) => {
  const seedDir = writeOrCheckSeed(SLICE, c.seed, SEEDS[c.seed] ?? {})
  await withLibraryRig({ ...c.options, seedDir }, async (rig) => {
    const extra = (await c.run(rig)) ?? {}
    writeOrCompareGolden(SLICE, c.id, {
      case: c.id,
      fn: c.fn,
      seed: c.seed,
      ...rig.record(extra)
    })
  })
}

describe('legendary library oracle (runner reads)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await runCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, RUNNER_FLOOR)
    syncSeeds(
      SLICE,
      CASES.map((c) => c.seed)
    )
    assertManifest(SLICE, ids, RUNNER_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, RUNNER_FLOOR)
  })

  it('every case runs over a seed this file builds, and every seed has a case', () => {
    for (const c of CASES) expect(SEEDS[c.seed]).toBeDefined()
    expect(
      Object.keys(SEEDS).filter((id) => !CASES.some((c) => c.seed === id))
    ).toEqual([])
  })

  it('every transcript a case scripts is committed and says whether it is real', () => {
    const names = new Set<string>()
    for (const c of CASES) {
      for (const step of c.options?.script ?? []) {
        if (typeof step.transcript === 'string') names.add(step.transcript)
      }
    }
    expect(names.size).toBeGreaterThan(0)
    for (const name of names) {
      expect(['real', 'synthetic']).toContain(loadTranscript(name).meta.source)
    }
  })
})
