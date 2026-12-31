/**
 * @jest-environment jsdom
 * @jest-environment-options {"customExportConditions": ["node", "require", "default"]}
 */
// The export conditions make `short-uuid`'s `uuid` resolve to its CommonJS build: under jsdom's
// default `browser` condition it resolves to an ESM build jest cannot load.
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import { MemoryRouter } from 'react-router-dom'
import type { ReactNode } from 'react'
import type { GameInfo, WineInstallation } from 'common/types'
import DownloadDialog from '../DownloadDialog'
import ThirdPartyDialog from '../ThirdPartyDialog'
import SideloadDialog from '../SideloadDialog'
import InstallOverlay from 'frontend/screens/ConsoleMode/InstallOverlay'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import { getInstallInfo, readInstallInfo } from 'frontend/helpers'

/**
 * D-981-01 (98.1-08): an install dialog saves only the keys its own controls set, so every global setting it did not
 * choose keeps reaching the game. Each dialog is rendered and its install path pressed.
 *
 * Nothing is mocked. The real stores, helpers and preload run, and the backend is faked at the one seam the Tauri
 * runtime injects, `__TAURI_INTERNALS__.invoke`, so each assertion is on the channel and arguments that leave the
 * renderer.
 *
 * Quick 261230-qo8: the same harness also covers the add-on list an install sends. legendary answers `app_name: null`
 * for an owned add-on with nothing to install, and the shell refuses a call that carries one. Whatever the reason, a
 * refused install is said to the user; the rejection itself can quote the call, so it is neither shown nor logged.
 */

// Empty resources: t(key, default) returns the English default.
void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

/** Every call the renderer made, in order, as [channel, ...args]. */
let calls: [string, ...unknown[]][] = []
const argsOf = (channel: string): unknown[][] =>
  calls.filter(([name]) => name === channel).map(([, ...args]) => args)

/** The fake backend: a channel with no answer here resolves `undefined`. */
let answers: Record<string, () => unknown> = {}

Object.assign(
  (window as unknown as { __TAURI_INTERNALS__: object }).__TAURI_INTERNALS__,
  {
    invoke: (
      _command: string,
      payload?: { channel?: string; args?: unknown[] }
    ): Promise<unknown> => {
      const channel = payload?.channel
      if (!channel) return Promise.resolve(undefined)
      calls.push([channel, ...(payload.args ?? [])])
      return new Promise((resolve) => resolve(answers[channel]?.()))
    }
  }
)

// The real Console Mode gamepad hooks poll this; jsdom has no gamepads.
Object.defineProperty(navigator, 'getGamepads', { value: () => [] })

const mockShowDialogModal = jest.fn()

const wine = {
  name: 'Wine 9',
  type: 'wine',
  bin: '/wine/bin/wine'
} as WineInstallation

const gameInfo = {
  app_name: 'game',
  runner: 'legendary',
  title: 'A Game',
  is_installed: false,
  install: {}
} as unknown as GameInfo

/** The global values a merged read would have carried into the game's own file. */
const mergedSettings = {
  wineVersion: wine,
  winePrefix: '/global/prefix',
  enviromentOptions: [{ key: 'GLOBAL', value: '1' }],
  launcherArgs: '--global'
}

/** The store's own refresh; `beforeEach` swaps in one that does nothing. */
const realRefreshLibrary = useLibraryState.getState().refreshLibrary

beforeEach(() => {
  calls = []
  answers = {
    requestGameSettings: () => mergedSettings,
    getGameSettings: () => mergedSettings,
    requestAppSettings: () => ({ defaultInstallPath: '/games' }),
    getPerGameBottleName: () => 'bottle-game',
    getPrivateBranchPassword: () => '',
    checkDiskSpace: () => ({
      free: 1000,
      diskSize: 2000,
      validPath: true,
      validFlatpakPath: true
    }),
    getGameOverride: () => null,
    getAlternativeWine: () => [wine],
    runWineCommand: () => ({}),
    runWineCommandForGame: () => ({}),
    'steamgriddb.hasApiKey': () => false,
    openDialog: () => '/tmp/setup.exe',
    getGameInfo: () => ({
      ...gameInfo,
      runner: 'sideload',
      install: { executable: '/games/x.exe', platform: 'Windows' }
    }),
    getInstallInfo: () => ({
      game: {},
      manifest: { disk_size: 100, download_size: 50 }
    })
  }
  useUiState.setState({
    platform: 'darwin',
    showDialogModal: mockShowDialogModal
  })
  useLibraryState.setState({
    libraryStatus: [],
    crossoverRatings: {},
    runsForMe: {},
    refreshLibrary: () => Promise.resolve()
  })
})

afterEach(cleanup)

const flush = async () => {
  await act(async () => {
    for (let turn = 0; turn < 3; turn++) {
      await new Promise((resolve) => setTimeout(resolve, 0))
    }
  })
}

const press = async (element: Element | null) => {
  if (!element) throw new Error('no such button')
  fireEvent.click(element)
  await flush()
}

const platforms = [] as never[]

const mount = (element: ReactNode) =>
  render(<MemoryRouter>{element}</MemoryRouter>)

async function mountDownload(engineOverride?: string) {
  const backdropClick = jest.fn()
  const view = mount(
    <DownloadDialog
      appName="game"
      runner="legendary"
      platformToInstall="Windows"
      availablePlatforms={platforms}
      winePrefix="/prefixes/game"
      crossoverBottle="bottle"
      wineVersion={wine}
      engineOverride={engineOverride}
      gameInfo={gameInfo}
      backdropClick={backdropClick}
    >
      {null}
    </DownloadDialog>
  )
  await flush()
  return { view, backdropClick }
}

async function mountThirdParty(engineOverride?: string) {
  const backdropClick = jest.fn()
  const view = mount(
    <ThirdPartyDialog
      appName="game"
      runner="legendary"
      platformToInstall="Windows"
      availablePlatforms={platforms}
      winePrefix="/prefixes/game"
      crossoverBottle="bottle"
      wineVersion={wine}
      engineOverride={engineOverride}
      gameInfo={gameInfo}
      backdropClick={backdropClick}
    >
      {null}
    </ThirdPartyDialog>
  )
  await flush()
  return { view, backdropClick }
}

async function mountSideload(engineOverride?: string) {
  const backdropClick = jest.fn()
  const view = mount(
    <SideloadDialog
      appName="game"
      platformToInstall="Windows"
      availablePlatforms={platforms}
      winePrefix="/prefixes/game"
      wineVersion={wine}
      engineOverride={engineOverride}
      title="A Game"
      setTitle={jest.fn()}
      backdropClick={backdropClick}
    >
      {null}
    </SideloadDialog>
  )
  await flush()
  return { view, backdropClick }
}

async function mountConsole() {
  const onDismiss = jest.fn()
  const view = mount(
    <InstallOverlay
      game={gameInfo}
      onDismiss={onDismiss}
      onExitConsole={jest.fn()}
    />
  )
  await flush()
  return { view, onDismiss }
}

const wineConfig = {
  winePrefix: '/prefixes/game',
  wineVersion: wine,
  wineCrossoverBottle: 'bottle'
}
const engineConfig = {
  engineOverride: 'automatic',
  wineCrossoverBottle: 'bottle-game'
}

const dialogs = [
  {
    name: 'DownloadDialog',
    mount: mountDownload,
    button: 'button.install'
  },
  {
    name: 'ThirdPartyDialog',
    mount: mountThirdParty,
    button: 'button.install'
  }
] as const

describe.each(dialogs)('$name', ({ mount, button }) => {
  test.each([
    ['a Wine choice', undefined, wineConfig],
    ['an engine choice', 'automatic', engineConfig]
  ])('%s saves only its own keys', async (_arm, engine, expected) => {
    const { view } = await mount(engine)
    await press(view.getByText(button))

    expect(argsOf('writeConfig')).toEqual([
      [{ appName: 'game', config: expected }]
    ])
    expect(argsOf('install')).toHaveLength(1)
    expect(argsOf('requestGameSettings')).toHaveLength(0)
  })

  test.each([
    ['Wine', undefined],
    ['engine', 'automatic']
  ])('installs only after the %s save resolves', async (_arm, engine) => {
    let finishWrite: () => void = () => undefined
    answers.writeConfig = () =>
      new Promise<void>((resolve) => (finishWrite = resolve))
    const { view } = await mount(engine)
    await press(view.getByText(button))
    expect(argsOf('writeConfig')).toHaveLength(1)
    expect(argsOf('install')).toHaveLength(0)

    finishWrite()
    await flush()
    expect(argsOf('install')).toHaveLength(1)
  })
})

describe('DownloadDialog, a GOG version kept for one platform', () => {
  const dialog = (platform: 'Windows' | 'linux') => (
    <MemoryRouter>
      <DownloadDialog
        appName="game"
        runner="gog"
        platformToInstall={platform}
        availablePlatforms={platforms}
        winePrefix="/prefixes/game"
        crossoverBottle="bottle"
        wineVersion={wine}
        gameInfo={{ ...gameInfo, runner: 'gog' } as GameInfo}
        backdropClick={jest.fn()}
      >
        {null}
      </DownloadDialog>
    </MemoryRouter>
  )

  test.each([
    ['Windows', 'b-new'],
    ['linux', undefined]
  ] as const)('installing for %s sends build %s', async (platform, build) => {
    answers.getInstallInfo = () => ({
      game: { branches: [null], owned_dlc: [] },
      manifest: {
        disk_size: 100,
        download_size: 50,
        languages: ['en-US'],
        builds: [
          {
            build_id: 'b-new',
            version_name: '1.1',
            branch: null,
            date_published: '2026-06-01T00:00:00Z'
          }
        ]
      }
    })
    const view = render(dialog('Windows'))
    await flush()
    await press(document.getElementById('buildsSelectorToggle'))
    view.rerender(dialog(platform))
    await flush()
    await press(view.getByText('button.install'))

    expect(argsOf('install')).toHaveLength(1)
    const [sent] = argsOf('install')[0] as [{ build?: string }]
    expect(sent.build).toBe(build)
  })
})

describe('SideloadDialog', () => {
  test('adding an app with an engine choice saves only the engine keys', async () => {
    const { view } = await mountSideload('automatic')
    await press(view.getByText('Finish'))

    expect(argsOf('writeConfig')).toEqual([
      [{ appName: 'game', config: engineConfig }]
    ])
    expect(argsOf('getGameSettings')).toHaveLength(0)
  })

  test('Finish closes the dialog without waiting for a game update check', async () => {
    useLibraryState.setState({ refreshLibrary: realRefreshLibrary })
    answers.checkGameUpdates = () => new Promise(() => undefined)
    const { view, backdropClick } = await mountSideload('automatic')
    await press(view.getByText('Finish'))

    expect(argsOf('refreshLibrary')).toEqual([['sideload', 'sideload-add-app']])
    expect(argsOf('checkGameUpdates')).toHaveLength(0)
    expect(backdropClick).toHaveBeenCalledTimes(1)
  })

  test('running an installer with a Wine choice saves only the prefix and version', async () => {
    const { view } = await mountSideload()
    await press(view.getByText('Run Installer First'))

    expect(argsOf('writeConfig')).toEqual([
      [
        {
          appName: 'game',
          config: { winePrefix: '/prefixes/game', wineVersion: wine }
        }
      ]
    ])
    // The one-off run still gets the full settings; nothing stores them.
    expect(argsOf('runWineCommand')).toEqual([
      [
        expect.objectContaining({
          gameSettings: {
            ...mergedSettings,
            winePrefix: '/prefixes/game',
            wineVersion: wine
          }
        })
      ]
    ])
  })

  test('running an installer with an engine choice saves only the engine keys', async () => {
    const { view } = await mountSideload('automatic')
    await press(view.getByText('Run Installer First'))

    expect(argsOf('writeConfig')).toEqual([
      [{ appName: 'game', config: engineConfig }]
    ])
    expect(argsOf('runWineCommandForGame')).toHaveLength(1)
    expect(argsOf('getGameSettings')).toHaveLength(0)
  })
})

describe('Console Mode', () => {
  test('saves only the Wine version', async () => {
    const { view } = await mountConsole()
    await press(view.getByText('Install'))

    expect(argsOf('writeConfig')).toEqual([
      [{ appName: 'game', config: { wineVersion: wine } }]
    ])
    expect(argsOf('install')).toHaveLength(1)
    expect(argsOf('requestGameSettings')).toHaveLength(0)
  })
})

/** A refused or failed `writeConfig` rejects: every caller says so and stays usable. */
describe('a save that fails', () => {
  const saveFailed: unknown = expect.objectContaining({
    showDialog: true,
    type: 'ERROR',
    title: 'Settings not saved'
  })

  const refuse = () => Promise.reject(new Error('writeConfig: Io'))
  const accept = () => undefined

  beforeEach(() => {
    answers.writeConfig = refuse
  })

  test.each(dialogs)(
    '$name says so and does not install',
    async ({ mount, button }) => {
      const { view } = await mount()
      await press(view.getByText(button))

      expect(mockShowDialogModal).toHaveBeenCalledWith(saveFailed)
      expect(argsOf('install')).toHaveLength(0)
      expect(argsOf('logError')).not.toHaveLength(0)
    }
  )

  test('ThirdPartyDialog stays open for another try', async () => {
    const { view, backdropClick } = await mountThirdParty()
    await press(view.getByText('button.install'))
    expect(backdropClick).not.toHaveBeenCalled()

    answers.writeConfig = accept
    await press(view.getByText('button.install'))
    expect(argsOf('install')).toHaveLength(1)
  })

  test('SideloadDialog Finish says so and can be pressed again', async () => {
    const { view, backdropClick } = await mountSideload('automatic')
    await press(view.getByText('Finish'))

    expect(mockShowDialogModal).toHaveBeenCalledWith(saveFailed)
    expect(backdropClick).not.toHaveBeenCalled()
    expect(view.getByText('Finish').closest('button')?.disabled).toBe(false)
  })

  test.each([undefined, 'automatic'])(
    'SideloadDialog runs no installer (engine %s)',
    async (engine) => {
      const { view } = await mountSideload(engine)
      await press(view.getByText('Run Installer First'))

      expect(mockShowDialogModal).toHaveBeenCalledWith(saveFailed)
      expect(argsOf('runWineCommand')).toHaveLength(0)
      expect(argsOf('runWineCommandForGame')).toHaveLength(0)
      expect(
        view.getByText('Run Installer First').closest('button')?.disabled
      ).toBe(false)
    }
  )

  // No DialogHandler is mounted under /console, so the overlay says it itself.
  test('Console Mode says so in the overlay and stays open', async () => {
    const { view, onDismiss } = await mountConsole()
    expect(view.queryByRole('alert')).toBeNull()
    await press(view.getByText('Install'))

    expect(view.getByRole('alert').textContent).toContain('A Game')
    expect(onDismiss).not.toHaveBeenCalled()
    expect(argsOf('install')).toHaveLength(0)

    answers.writeConfig = accept
    await press(view.getByText('Install'))
    expect(argsOf('install')).toHaveLength(1)
    expect(onDismiss).toHaveBeenCalled()
  })
})

/** Quick 261230-qo8: the shell can refuse an install call; the user reads that the install did not start. */
describe('an install call that is refused', () => {
  const planted = 'PLANTED-MARKER'
  const notStarted =
    "GameLib couldn't start the install of A Game, so nothing was downloaded. Try again. If it keeps failing, the log has the details."

  const refuse = () => Promise.reject(new Error(planted))
  const accept = () => undefined

  beforeEach(() => {
    mockShowDialogModal.mockClear()
    answers.install = refuse
  })

  test.each(dialogs)('$name says so in a dialog', async ({ mount, button }) => {
    const { view } = await mount()
    await press(view.getByText(button))

    expect(argsOf('install')).toHaveLength(1)
    expect(mockShowDialogModal.mock.calls).toEqual([
      [
        {
          showDialog: true,
          type: 'ERROR',
          title: 'Installation Failed',
          message: notStarted
        }
      ]
    ])
    expect(argsOf('logError')).toHaveLength(1)
    const logged = JSON.stringify(argsOf('logError'))
    expect(logged).toContain('game')
    expect(logged).toContain('legendary')
    expect(logged).not.toContain(planted)
    expect(JSON.stringify(mockShowDialogModal.mock.calls)).not.toContain(
      planted
    )
  })

  // No DialogHandler is mounted under /console, so the overlay says it itself.
  test('Console Mode says so in the overlay and stays open', async () => {
    const { view, onDismiss } = await mountConsole()
    expect(view.queryByRole('alert')).toBeNull()
    await press(view.getByText('Install'))

    expect(view.getByRole('alert').textContent).toBe(notStarted)
    expect(onDismiss).not.toHaveBeenCalled()
    expect(argsOf('logError')).toHaveLength(1)
    expect(JSON.stringify(argsOf('logError'))).not.toContain(planted)

    answers.install = accept
    await press(view.getByText('Install'))
    expect(argsOf('install')).toHaveLength(2)
    expect(onDismiss).toHaveBeenCalled()
    expect(view.queryByRole('alert')).toBeNull()
  })

  test.each(dialogs)(
    '$name shows no dialog for an accepted install',
    async ({ mount, button }) => {
      answers.install = accept
      const { view } = await mount()
      await press(view.getByText(button))

      expect(argsOf('install')).toHaveLength(1)
      expect(mockShowDialogModal).not.toHaveBeenCalled()
      expect(argsOf('logError')).toHaveLength(0)
    }
  )

  test('Console Mode dismisses an accepted install with no line', async () => {
    answers.install = accept
    const { view, onDismiss } = await mountConsole()
    await press(view.getByText('Install'))

    expect(argsOf('install')).toHaveLength(1)
    expect(onDismiss).toHaveBeenCalled()
    expect(view.queryByRole('alert')).toBeNull()
    expect(argsOf('logError')).toHaveLength(0)
  })
})

/** Quick 261230-qo8: an owned add-on with no app name has nothing to install, and `[null]` is refused by the shell. */
describe('an add-on with no app name', () => {
  const namelessTitle = "Spacer's Choice Upgrade Path audience"
  const nameless = { app_name: null, title: namelessTitle, installable: [] }
  const named = { app_name: 'addon', title: 'A Named Add-on' }

  const installInfoWith = (owned_dlc: unknown[]) => () => ({
    game: { owned_dlc },
    manifest: { disk_size: 100, download_size: 50 }
  })

  const sentDlcs = () =>
    argsOf('install').map(
      (args) => (args[0] as { installDlcs: unknown[] }).installDlcs
    )

  const allDlcsSwitch = () =>
    document.getElementById('allDlcsSwitch') as HTMLInputElement | null

  test('is neither listed nor sent, and the named one is selected', async () => {
    answers.getInstallInfo = installInfoWith([nameless, named])
    const { view } = await mountDownload()

    expect(view.getByText(named.title)).toBeTruthy()
    expect(view.queryByText(namelessTitle)).toBeNull()
    expect(allDlcsSwitch()?.checked).toBe(true)

    await press(view.getByText('button.install'))
    expect(sentDlcs()).toEqual([['addon']])
  })

  test('on its own shows no add-on list and sends an empty selection', async () => {
    answers.getInstallInfo = installInfoWith([nameless])
    const { view } = await mountDownload()

    expect(allDlcsSwitch()).toBeNull()
    expect(view.queryByText(namelessTitle)).toBeNull()

    await press(view.getByText('button.install'))
    expect(sentDlcs()).toEqual([[]])
  })

  test('getInstallInfo leaves out an empty or missing app name too', async () => {
    const other = { app_name: 'other', title: 'Another' }
    answers.getInstallInfo = installInfoWith([
      named,
      nameless,
      { app_name: '', title: 'Empty' },
      { title: 'Missing' },
      other
    ])

    await expect(
      getInstallInfo('game', 'legendary', 'Windows')
    ).resolves.toEqual(installInfoWith([named, other])())
  })

  test.each([
    ['null', null],
    ['no game', { manifest: { disk_size: 1 } }],
    ['no owned_dlc', { game: { title: 'A Game' } }]
  ])(
    'getInstallInfo returns an answer with %s as it was',
    async (_arm, info) => {
      answers.getInstallInfo = () => info

      await expect(
        getInstallInfo('game', 'legendary', 'Windows')
      ).resolves.toEqual(info)
    }
  )
})

/** Quick 261231-dm2: a failed read can name its cause, which only a screen that says it gets to see. */
describe('an install-info read refused for a certificate', () => {
  const refused = { failure: 'certificate' }

  test('getInstallInfo answers null', async () => {
    answers.getInstallInfo = () => refused

    await expect(
      getInstallInfo('game', 'legendary', 'Windows')
    ).resolves.toBeNull()
  })

  test('readInstallInfo answers the failure as it is', async () => {
    answers.getInstallInfo = () => refused

    await expect(
      readInstallInfo('game', 'legendary', 'Windows')
    ).resolves.toEqual(refused)
  })

  test('readInstallInfo leaves out an add-on with no app name too', async () => {
    const named = { app_name: 'addon', title: 'A Named Add-on' }
    answers.getInstallInfo = () => ({
      game: { owned_dlc: [{ app_name: null, title: 'Nameless' }, named] }
    })

    await expect(
      readInstallInfo('game', 'legendary', 'Windows')
    ).resolves.toEqual({ game: { owned_dlc: [named] } })
  })
})
