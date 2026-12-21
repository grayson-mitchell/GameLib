/**
 * The recorder of the Phase 98.4 `links` goldens (98.4-01): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected or spied. `GAMELIB_WRITE_LINKS_GOLDEN=1` writes the goldens, a plain run compares.
 */
import i18next from 'i18next'
import * as logger from 'backend/logger'
import * as protocol from 'backend/protocol'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  FAMILY,
  goldenOptions,
  messageOf,
  plain,
  renderLog,
  textToken,
  type Answer,
  type CaseSpec,
  type Golden,
  type LibraryGame,
  type RunnerName
} from '../harness'

/** The fewest cases the family may hold (the crate test carries the same number: `LINKS_CASE_FLOOR`). */
const FLOOR = 107

type LoadedModules = {
  protocol: typeof protocol
  logger: typeof logger
  i18next: typeof i18next
}

/** The modules as the default registry loads them: `isCLINoGui` is false. */
const GUI: LoadedModules = { protocol, logger, i18next }

/**
 * `isCLINoGui` is a module constant read from `process.argv` at import, so the `--no-gui` arms load `protocol.ts` (and the
 * logger and i18next it uses) in an isolated registry with the flag on `process.argv`.
 */
function loadNoGui(): LoadedModules {
  const argv = process.argv
  process.argv = [...argv, '--no-gui']
  try {
    let loaded: LoadedModules | undefined
    jest.isolateModules(() => {
      /* eslint-disable @typescript-eslint/no-require-imports */
      const i18nModule = require('i18next') as {
        default?: typeof i18next
      } & typeof i18next
      loaded = {
        protocol: require('backend/protocol') as typeof protocol,
        logger: require('backend/logger') as typeof logger,
        i18next: i18nModule.default ?? i18nModule
      }
      /* eslint-enable @typescript-eslint/no-require-imports */
    })
    if (!loaded) throw new Error('the isolated registry did not load')
    return loaded
  } finally {
    process.argv = argv
  }
}

const NO_GUI = loadNoGui()

// ----- the fixed library -----------------------------------------------------------------------------------------

const QUAIL = 'Quail'
const GOG_ID = '1207658924'
const NILE_ID = 'amzn1.adg.product.oracle'
const SIDELOAD_ID = 'sideload-app'
const STEAM_ID = '730'

const game = (title: string, installPath: string): LibraryGame => ({
  title,
  installed: true,
  installPath
})

const LIBRARY: NonNullable<CaseSpec['library']> = {
  legendary: { [QUAIL]: game('Quail', '/games/Quail') },
  gog: { [GOG_ID]: game('Oracle GOG', '/games/gog/Oracle GOG') },
  nile: { [NILE_ID]: game('Oracle Nile', '/games/nile/Oracle Nile') },
  sideload: {
    [SIDELOAD_ID]: game('Oracle Sideload', '/games/sideload/Oracle Sideload')
  },
  steam: { [STEAM_ID]: game('Oracle Steam', '/games/steam/Oracle Steam') }
}

/** The same library with `runner`'s one game not installed. */
const notInstalled = (runner: RunnerName): CaseSpec['library'] => ({
  ...LIBRARY,
  [runner]: Object.fromEntries(
    Object.entries(LIBRARY[runner] ?? {}).map(([id, entry]) => [
      id,
      { ...entry, installed: false }
    ])
  )
})

const launchUrl = (query: string) => `gamelib://launch?${query}`
const QUAIL_LEGENDARY = `appName=${QUAIL}&runner=legendary`
const enc = encodeURIComponent
const ALT_EXE = enc('/games/Quail/bin/alt.exe')

/** One character from each escaped range of `quoteForDisplay`, between plain letters, plus a plain astral one. */
const EVERY_RANGE =
  'a\u0001\n\u007f\u0080\u009f\u2028\u2029\u200e\u200f\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069b\u{1F600}c'

const DONE: Answer = { reply: { status: 'done' } }

/** The cases that run with the default registry (`isCLINoGui` false) and with `--no-gui`. */
const guiCases: CaseSpec[] = [
  // ----- what is a link, what is not -----
  { name: 'ping', argv: ['gamelib://ping?x=1'] },
  { name: 'ping-ignores-other-argv', argv: ['--flag', 'gamelib://ping'] },
  { name: 'no-gamelib-url', argv: ['--no-gui', '/some/file'] },
  { name: 'empty-argv', argv: [] },
  { name: 'unparsable-url', argv: ['gamelib://['] },
  { name: 'unknown-host', argv: ['gamelib://nothing/Quail'] },
  {
    name: 'first-gamelib-argument-wins',
    argv: ['gamelib://ping', 'gamelib://launch/legendary/Quail']
  },
  { name: 'launch-bare-slash', argv: ['gamelib://launch/'] },
  { name: 'launch-no-path-no-query', argv: ['gamelib://launch'] },
  {
    name: 'launch-query-without-appname',
    argv: [launchUrl('runner=legendary')]
  },
  {
    name: 'launch-empty-appname',
    argv: [launchUrl('appName=&runner=legendary')]
  },

  // ----- the path form -----
  {
    name: 'path-form-legendary',
    argv: ['gamelib://launch/legendary/Quail'],
    library: LIBRARY
  },
  {
    name: 'path-form-gog',
    argv: [`gamelib://launch/gog/${GOG_ID}`],
    library: LIBRARY
  },
  {
    name: 'path-form-nile',
    argv: [`gamelib://launch/nile/${NILE_ID}`],
    library: LIBRARY
  },
  {
    name: 'path-form-sideload',
    argv: [`gamelib://launch/sideload/${SIDELOAD_ID}`],
    library: LIBRARY
  },
  {
    name: 'path-form-steam',
    argv: [`gamelib://launch/steam/${STEAM_ID}`],
    library: LIBRARY
  },
  {
    name: 'path-form-without-runner',
    argv: ['gamelib://launch/Quail'],
    library: LIBRARY
  },
  {
    name: 'path-form-trailing-slash',
    argv: ['gamelib://launch/legendary/Quail/'],
    library: LIBRARY
  },
  {
    name: 'path-form-invalid-runner',
    argv: ['gamelib://launch/epic/Quail'],
    library: LIBRARY
  },
  {
    name: 'path-form-ignores-the-query',
    argv: [
      `gamelib://launch/legendary/Quail?arg=--x&altExe=${ALT_EXE}&gui=false`
    ],
    library: LIBRARY
  },

  // ----- the query form and the library lookup -----
  {
    name: 'query-form-legendary',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY
  },
  {
    name: 'query-form-steam',
    argv: [launchUrl(`appName=${STEAM_ID}&runner=steam`)],
    library: LIBRARY
  },
  {
    name: 'query-form-invalid-runner',
    argv: [launchUrl(`appName=${QUAIL}&runner=epic`)],
    library: LIBRARY
  },
  {
    name: 'query-runner-loop-finds-gog',
    argv: [launchUrl(`appName=${GOG_ID}`)],
    library: LIBRARY
  },
  {
    name: 'query-runner-loop-finds-nile',
    argv: [launchUrl(`appName=${NILE_ID}`)],
    library: LIBRARY
  },
  {
    name: 'query-runner-loop-finds-sideload',
    argv: [launchUrl(`appName=${SIDELOAD_ID}`)],
    library: LIBRARY
  },
  {
    name: 'query-runner-loop-finds-steam',
    argv: [launchUrl(`appName=${STEAM_ID}`)],
    library: LIBRARY
  },
  {
    name: 'query-runner-loop-first-match-wins',
    argv: [launchUrl(`appName=${QUAIL}`)],
    library: {
      ...LIBRARY,
      gog: { [QUAIL]: game('Quail on GOG', '/games/gog/Quail') }
    }
  },
  {
    name: 'query-runner-given-searches-only-that-runner',
    argv: [launchUrl(`appName=${QUAIL}&runner=gog`)],
    library: LIBRARY
  },
  {
    name: 'query-unknown-game-with-runner',
    argv: [launchUrl('appName=Nothing&runner=legendary')],
    library: LIBRARY
  },
  {
    name: 'query-unknown-game-without-runner',
    argv: [launchUrl('appName=Nothing')],
    library: LIBRARY
  },

  // ----- link-supplied arguments and executables (D-06) -----
  {
    name: 'args-confirm-accepted',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=--foo&arg=bar`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'args-confirm-declined',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=--foo&arg=bar`)],
    library: LIBRARY,
    dialog: [0]
  },
  {
    name: 'args-confirm-dismissed',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=--foo&arg=bar`)],
    library: LIBRARY,
    dialog: ['dismiss']
  },
  {
    name: 'args-confirm-dialog-rejects',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=x`)],
    library: LIBRARY,
    dialog: []
  },
  {
    name: 'args-decoded-twice',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=%2541`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'args-lone-percent-throws',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=100%25`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'alt-exe-confirm-accepted',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&altExe=${ALT_EXE}`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'alt-exe-confirm-declined',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&altExe=${ALT_EXE}`)],
    library: LIBRARY,
    dialog: [0]
  },
  {
    name: 'alt-exe-and-args-confirm-accepted',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&altExe=${ALT_EXE}&arg=-v&arg=two`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'alt-exe-outside-install-folder',
    argv: [
      launchUrl(`${QUAIL_LEGENDARY}&altExe=${enc('/games/other/evil.exe')}`)
    ],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'alt-exe-sibling-with-shared-prefix',
    argv: [
      launchUrl(`${QUAIL_LEGENDARY}&altExe=${enc('/games/Quail-evil/x.exe')}`)
    ],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'alt-exe-dot-dot-traversal',
    argv: [
      launchUrl(`${QUAIL_LEGENDARY}&altExe=${enc('/games/Quail/../evil.exe')}`)
    ],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'alt-exe-install-has-no-path',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&altExe=${ALT_EXE}`)],
    library: {
      ...LIBRARY,
      legendary: { [QUAIL]: { title: 'Quail', installed: true } }
    },
    dialog: [1]
  },
  {
    name: 'alt-exe-relative-path-is-ignored',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&altExe=${enc('bin/alt.exe')}`)],
    library: LIBRARY
  },
  {
    name: 'alt-exe-empty-is-ignored',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&altExe=`)],
    library: LIBRARY
  },
  {
    name: 'confirm-escapes-every-range',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=${enc(EVERY_RANGE)}`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'confirm-title-with-markup-is-raw',
    argv: [launchUrl(`appName=${QUAIL}&runner=legendary&arg=x`)],
    library: {
      ...LIBRARY,
      legendary: { [QUAIL]: game('Q & <b>"A"</b>', '/games/Quail') }
    },
    dialog: [1]
  },
  {
    name: 'gog-dash-args-dropped-others-confirmed',
    argv: [
      launchUrl(`appName=${GOG_ID}&runner=gog&arg=--wrapper%3Dx&arg=ok&arg=-v`)
    ],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'gog-all-dash-args-launch-without-confirm',
    argv: [launchUrl(`appName=${GOG_ID}&runner=gog&arg=--a&arg=-b`)],
    library: LIBRARY
  },
  {
    name: 'gog-alt-exe-and-dash-args',
    argv: [
      launchUrl(
        `appName=${GOG_ID}&runner=gog&arg=--a&altExe=${enc('/games/gog/Oracle GOG/g.exe')}`
      )
    ],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'legendary-dash-args-are-passed',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=--a&arg=-b`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'nile-args-confirm-accepted',
    argv: [launchUrl(`appName=${NILE_ID}&runner=nile&arg=--x`)],
    library: LIBRARY,
    dialog: [1]
  },
  {
    name: 'sideload-args-confirm-declined',
    argv: [launchUrl(`appName=${SIDELOAD_ID}&runner=sideload&arg=--x`)],
    library: LIBRARY,
    dialog: [0]
  },

  // ----- Steam: never given args, never confirms -----
  {
    name: 'steam-args-and-alt-exe-are-never-passed-on',
    argv: [
      launchUrl(
        `appName=${STEAM_ID}&runner=steam&arg=--x&altExe=${enc('/games/steam/Oracle Steam/s.exe')}`
      )
    ],
    library: LIBRARY
  },
  {
    name: 'steam-launch-fails',
    argv: [launchUrl(`appName=${STEAM_ID}&runner=steam`)],
    library: LIBRARY,
    steamLaunch: false
  },

  // ----- not installed -----
  {
    name: 'not-installed-yes',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: notInstalled('legendary'),
    dialog: [0]
  },
  {
    name: 'not-installed-no',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: notInstalled('legendary'),
    dialog: [1]
  },
  {
    name: 'not-installed-dismissed',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: notInstalled('legendary'),
    dialog: ['dismiss']
  },
  {
    name: 'not-installed-steam-yes',
    argv: [launchUrl(`appName=${STEAM_ID}&runner=steam`)],
    library: notInstalled('steam'),
    dialog: [0]
  },
  {
    name: 'not-installed-dialog-rejects',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: notInstalled('legendary'),
    dialog: []
  },

  // ----- the launch itself -----
  {
    name: 'launch-result-is-passed-through',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    launch: { reply: { status: 'abort' } }
  },
  {
    name: 'launch-callback-rejects',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    launch: { reject: 'launch failed' }
  },
  {
    name: 'ignore-game-updates-skips-the-version-check',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    ignoreGameUpdates: true
  },

  // ----- cold start and warm start -----
  {
    name: 'cold-frontend-not-ready-refreshes-the-given-runner',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    frontendReady: false
  },
  {
    name: 'cold-frontend-not-ready-refreshes-gog-for-gog',
    argv: [launchUrl(`appName=${GOG_ID}&runner=gog`)],
    library: LIBRARY,
    frontendReady: false
  },
  {
    name: 'cold-without-runner-refreshes-legendary-then-gog',
    argv: [launchUrl(`appName=${NILE_ID}`)],
    library: LIBRARY,
    frontendReady: false
  },
  {
    name: 'cold-nile-refreshes-nothing',
    argv: [launchUrl(`appName=${NILE_ID}&runner=nile`)],
    library: LIBRARY,
    frontendReady: false
  },
  {
    name: 'cold-refresh-rejects-and-the-link-goes-on',
    argv: [launchUrl(`appName=${GOG_ID}`)],
    library: LIBRARY,
    frontendReady: false,
    refresh: {
      gog: { reject: 'gog_refresh_installed:failed' },
      legendary: { reject: 'legendary_refresh_installed:failed' }
    }
  },
  {
    name: 'uptime-14-9-is-cold',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    uptime: 14.9
  },
  {
    name: 'uptime-15-0-is-warm',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    uptime: 15.0
  },

  // ----- hiding the window (`hideWindowOnProtocolLaunch`, `gui=false`) -----
  {
    name: 'hide-cold-start-setting-on',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    frontendReady: false,
    hideOnProtocolLaunch: true
  },
  {
    name: 'hide-warm-start-setting-on-leaves-the-window',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    hideOnProtocolLaunch: true
  },
  {
    name: 'hide-cold-start-setting-off',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    frontendReady: false,
    hideOnProtocolLaunch: false
  },
  {
    name: 'hide-cold-start-setting-absent',
    argv: [launchUrl(QUAIL_LEGENDARY)],
    library: LIBRARY,
    frontendReady: false
  },
  {
    name: 'gui-false-hides-a-warm-launch',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=false`)],
    library: LIBRARY
  },
  {
    name: 'gui-0-hides',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=0`)],
    library: LIBRARY
  },
  {
    name: 'gui-no-hides',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=no`)],
    library: LIBRARY
  },
  {
    name: 'gui-true-does-not-hide',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=true`)],
    library: LIBRARY
  },
  {
    name: 'gui-false-on-a-cold-start-never-reads-the-setting',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=false`)],
    library: LIBRARY,
    frontendReady: false,
    hideOnProtocolLaunch: true
  },
  {
    name: 'hide-then-confirm-declined-never-hides',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&arg=x&gui=false`)],
    library: LIBRARY,
    dialog: [0]
  },
  {
    name: 'hide-not-installed-yes-raises-the-window',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=false`)],
    library: notInstalled('legendary'),
    dialog: [0]
  },
  {
    name: 'hide-not-installed-no-leaves-it-hidden',
    argv: [launchUrl(`${QUAIL_LEGENDARY}&gui=false`)],
    library: notInstalled('legendary'),
    dialog: [1]
  },
  {
    name: 'hide-steam-gui-false',
    argv: [launchUrl(`appName=${STEAM_ID}&runner=steam&gui=false`)],
    library: LIBRARY
  }
]

/** The `--no-gui` arms: a Steam shortcut launch, which exits the app when it ends with no game session. */
type NoGuiSpec = Partial<CaseSpec> & {
  name: string
  query?: string
  notInstalled?: RunnerName
}

const noGuiSpecs: NoGuiSpec[] = [
  { name: 'no-gui-launch-done-stays-with-the-launcher', launch: DONE },
  {
    name: 'no-gui-launch-installing-stays',
    launch: { reply: { status: 'installing' } }
  },
  { name: 'no-gui-launch-error-quits', launch: { reply: { status: 'error' } } },
  { name: 'no-gui-launch-abort-quits', launch: { reply: { status: 'abort' } } },
  { name: 'no-gui-launch-returns-nothing-quits', launch: { reply: undefined } },
  { name: 'no-gui-launch-throws-then-quits', launch: { reject: 'boom' } },
  {
    name: 'no-gui-in-app-dialog-raised-stays-open',
    launch: { reply: { status: 'error' } },
    raiseCounts: [0, 1]
  },
  {
    name: 'no-gui-in-app-dialog-raised-after-done',
    launch: DONE,
    raiseCounts: [0, 1]
  },
  {
    name: 'no-gui-in-app-dialog-raised-before-the-link-does-not-count',
    launch: { reply: { status: 'error' } },
    raiseCounts: [2, 2]
  },
  {
    name: 'no-gui-confirm-declined-quits',
    query: `${QUAIL_LEGENDARY}&arg=x`,
    dialog: [0]
  },
  {
    name: 'no-gui-confirm-accepted-launches',
    query: `${QUAIL_LEGENDARY}&arg=x`,
    dialog: [1],
    launch: DONE
  },
  {
    name: 'no-gui-alt-exe-refused-quits',
    query: `${QUAIL_LEGENDARY}&altExe=${enc('/games/other/evil.exe')}`
  },
  { name: 'no-gui-unknown-game-quits', query: 'appName=Nothing' },
  { name: 'no-gui-missing-appname-quits', query: 'runner=legendary' },
  {
    name: 'no-gui-install-yes-raises-the-window-and-stays',
    notInstalled: 'legendary',
    dialog: [0]
  },
  {
    name: 'no-gui-install-declined-quits',
    notInstalled: 'legendary',
    dialog: [1]
  },
  {
    name: 'no-gui-install-dialog-rejects-then-quits',
    notInstalled: 'legendary',
    dialog: []
  },
  {
    name: 'no-gui-steam-launch-done',
    query: `appName=${STEAM_ID}&runner=steam`
  },
  {
    name: 'no-gui-steam-launch-fails-quits',
    query: `appName=${STEAM_ID}&runner=steam`,
    steamLaunch: false
  },
  {
    name: 'no-gui-cold-start-hides-the-window',
    frontendReady: false,
    hideOnProtocolLaunch: true,
    launch: DONE
  },
  { name: 'no-gui-gui-false-hides', query: `${QUAIL_LEGENDARY}&gui=false` },
  { name: 'no-gui-ping-does-not-quit', argv: ['gamelib://ping'] },
  {
    name: 'no-gui-unknown-host-does-not-quit',
    argv: ['gamelib://nothing/Quail']
  }
]

const noGuiCases: CaseSpec[] = noGuiSpecs.map(
  ({ query, notInstalled: missing, ...rest }) => ({
    argv: [launchUrl(query ?? QUAIL_LEGENDARY)],
    library: missing ? notInstalled(missing) : LIBRARY,
    ...rest,
    noGui: true
  })
)

const CASES: CaseSpec[] = [...guiCases, ...noGuiCases]

// ----- the recorder ------------------------------------------------------------------------------------------------

const ICON = '/icon.png'

/** Records `effect`, then answers as `answer` says, writing the reply or the rejection into the same entry. */
function answerCall(
  effects: Record<string, unknown>[],
  effect: Record<string, unknown>,
  answer: Answer | undefined
): Promise<unknown> {
  effects.push(effect)
  if (!answer) {
    effect.reply = null
    return Promise.resolve(undefined)
  }
  if ('reject' in answer) {
    effect.reject = answer.reject
    return Promise.reject(new Error(answer.reject))
  }
  effect.reply = plain(answer.reply)
  return Promise.resolve(answer.reply)
}

function gameInfoOf(runner: RunnerName, appName: string, entry: LibraryGame) {
  return {
    app_name: appName,
    runner,
    title: entry.title,
    is_installed: entry.installed,
    ...(entry.hasInstall === false
      ? {}
      : { install: { install_path: entry.installPath } })
  }
}

async function record(spec: CaseSpec): Promise<Golden> {
  const loaded = spec.noGui ? NO_GUI : GUI
  const effects: Record<string, unknown>[] = []
  const frontendReady = spec.frontendReady ?? true
  const uptime = spec.uptime ?? 600
  const dialogs = [...(spec.dialog ?? [])]
  const raiseCounts = [...(spec.raiseCounts ?? [0])]

  const spies: jest.SpyInstance[] = []
  const logLine =
    (level: 'debug' | 'info' | 'warning' | 'error') =>
    (message: unknown, options?: unknown) => {
      const prefix =
        typeof options === 'string'
          ? options
          : (options as { prefix?: string } | undefined)?.prefix
      effects.push({
        log: { level, prefix: prefix ?? null, message: renderLog(message) }
      })
    }
  spies.push(
    jest
      .spyOn(loaded.logger, 'logDebug')
      .mockImplementation(logLine('debug') as typeof loaded.logger.logDebug),
    jest
      .spyOn(loaded.logger, 'logInfo')
      .mockImplementation(logLine('info') as typeof loaded.logger.logInfo),
    jest
      .spyOn(loaded.logger, 'logWarning')
      .mockImplementation(
        logLine('warning') as typeof loaded.logger.logWarning
      ),
    jest
      .spyOn(loaded.logger, 'logError')
      .mockImplementation(logLine('error') as typeof loaded.logger.logError),
    jest
      .spyOn(loaded.i18next, 't')
      .mockImplementation(((key: string, second: unknown) =>
        textToken(key, second)) as never),
    jest.spyOn(process, 'uptime').mockReturnValue(uptime)
  )

  const manager = (runner: RunnerName) => ({
    getGame: (appName: string) => ({
      getGameInfo: () => {
        effects.push({ lookup: 'getGameInfo', runner, appName })
        const entry = spec.library?.[runner]?.[appName]
        return entry ? gameInfoOf(runner, appName, entry) : {}
      },
      getSettings: () => {
        effects.push({ lookup: 'getSettings', runner, appName })
        return Promise.resolve({
          ignoreGameUpdates: spec.ignoreGameUpdates === true
        })
      },
      launch: (...args: unknown[]) => {
        effects.push({ steamLaunch: appName, argc: args.length })
        return Promise.resolve(spec.steamLaunch ?? true)
      }
    }),
    refreshInstalled: () =>
      answerCall(
        effects,
        { refreshInstalled: runner },
        spec.refresh?.[runner as 'gog' | 'legendary']
      )
  })

  const deps = {
    managers: {
      library: {
        legendary: manager('legendary'),
        gog: manager('gog'),
        nile: manager('nile'),
        sideload: manager('sideload'),
        steam: manager('steam')
      }
    },
    launcher: {
      launchEventCallback: (request: unknown) =>
        answerCall(effects, { launch: plain(request) }, spec.launch ?? DONE)
    },
    config: {
      getSettings: () => {
        effects.push({ config: 'getSettings' })
        return spec.hideOnProtocolLaunch === undefined
          ? {}
          : { hideWindowOnProtocolLaunch: spec.hideOnProtocolLaunch }
      }
    },
    dialogs: {
      showMessageBox: (options: { cancelId?: number }) => {
        const effect: Record<string, unknown> = { dialog: plain(options) }
        effects.push(effect)
        const answer = dialogs.shift()
        if (answer === undefined) {
          effect.reject = 'unscripted dialog'
          return Promise.reject(new Error('unscripted dialog'))
        }
        const response = answer === 'dismiss' ? options.cancelId : answer
        if (answer === 'dismiss') effect.dismissed = true
        effect.response = response
        return Promise.resolve({ response })
      }
    },
    appState: {
      inAppDialogRaiseCount: () => {
        const count =
          raiseCounts.length > 1
            ? (raiseCounts.shift() as number)
            : raiseCounts[0]
        effects.push({ inAppDialogRaiseCount: count })
        return count
      },
      quit: () => void effects.push({ window: 'quit' }),
      hideMainWindow: () => void effects.push({ window: 'hide' }),
      raiseMainWindow: () => void effects.push({ window: 'raise' })
    },
    sendFrontendMessage: (...args: unknown[]) =>
      void effects.push({ send: plain(args) }),
    appRuntime: {
      protocol: {
        isFrontendReady: () => frontendReady,
        markFrontendReady: () => undefined
      }
    },
    paths: { windowIcon: ICON }
  } as unknown as Parameters<typeof protocol.handleProtocol>[0]

  try {
    let settle: Golden['settle'] = 'resolved'
    let returned: unknown
    try {
      returned = await loaded.protocol.handleProtocol(deps, spec.argv)
    } catch (error) {
      settle = { rejected: messageOf(error) }
    }
    const { name, ...rest } = spec
    return {
      case: name,
      input: plain({ noGui: false, frontendReady, uptime, ...rest }),
      effects,
      settle,
      returned: plain(returned)
    }
  } finally {
    for (const spy of spies) spy.mockRestore()
  }
}

describe('the links goldens', () => {
  const ids = CASES.map((spec) => spec.name)

  it('holds every case the recorder has', () => {
    syncManifest(FAMILY, ids, FLOOR, goldenOptions())
    assertManifest(FAMILY, ids, FLOOR, goldenOptions())
    expectEmptyCasesToFail(FAMILY, FLOOR, goldenOptions())
  })

  it.each(CASES)('$name', async (spec) => {
    writeOrCompareGolden(FAMILY, spec.name, await record(spec), goldenOptions())
  })
})
