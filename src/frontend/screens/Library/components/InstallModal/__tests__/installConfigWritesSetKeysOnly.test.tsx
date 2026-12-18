/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import type { ReactNode } from 'react'
import type { GameInfo, WineInstallation } from 'common/types'
import DownloadDialog from '../DownloadDialog'
import ThirdPartyDialog from '../ThirdPartyDialog'
import SideloadDialog from '../SideloadDialog'
import InstallOverlay from 'frontend/screens/ConsoleMode/InstallOverlay'

/**
 * D-981-01 (98.1-08): an install dialog saves only the keys its own controls set, so every global setting it did not
 * choose keeps reaching the game. Each dialog is rendered and its install path pressed, with the backend mocked.
 */

// Empty resources: t(key, default) returns the English default.
void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const mockWriteConfig = jest.fn()
const mockInstall = jest.fn()
const mockGetGameSettings = jest.fn()
const mockGetGameInfo = jest.fn()
const mockGetInstallInfo = jest.fn()
const mockShowDialogModal = jest.fn()

jest.mock('frontend/helpers', () => ({
  writeConfig: (write: unknown): unknown => mockWriteConfig(write),
  install: (args: unknown): unknown => mockInstall(args),
  getGameSettings: (...args: unknown[]): unknown =>
    mockGetGameSettings(...args),
  getGameInfo: (...args: unknown[]): unknown => mockGetGameInfo(...args),
  getInstallInfo: (...args: unknown[]): unknown => mockGetInstallInfo(...args),
  getPreferredInstallLanguage: () => undefined,
  getProgress: () => 0,
  size: (bytes: number) => `${bytes} B`,
  removeSpecialcharacters: (value: string) => value
}))
jest.mock('frontend/helpers/stores', () => ({
  configStore: { get: () => '/home/u', get_nodefault: () => undefined }
}))
jest.mock('frontend/state/uiState', () => {
  const state = () => ({
    platform: 'darwin',
    showDialogModal: (request: unknown): unknown => mockShowDialogModal(request)
  })
  const hook = (select: (s: ReturnType<typeof state>) => unknown) =>
    select(state())
  return {
    __esModule: true,
    default: Object.assign(hook, { keys: () => state() })
  }
})
jest.mock('frontend/state/libraryState', () => {
  const state = {
    libraryStatus: [],
    crossoverRatings: {},
    runsForMe: {},
    refreshLibrary: () => Promise.resolve()
  }
  const hook = (select: (s: typeof state) => unknown) => select(state)
  return {
    __esModule: true,
    default: Object.assign(hook, { keys: () => state })
  }
})
jest.mock('frontend/state/InstallGameModal', () => ({
  openInstallGameModal: () => undefined,
  installSteamGame: () => Promise.resolve(),
  logSteamInstallDispatchFailure: () => () => undefined
}))
jest.mock('frontend/components/UI', () => ({
  CachedImage: () => null,
  InfoBox: () => null,
  PathSelectionBox: () => null,
  SteamGridDBPicker: () => null,
  TextInputField: () => null,
  ToggleSwitch: () => null,
  WarningMessage: () => null
}))
jest.mock('frontend/components/UI/Dialog', () => {
  const pass = ({ children }: { children?: ReactNode }) => <div>{children}</div>
  return { DialogContent: pass, DialogFooter: pass, DialogHeader: pass }
})
jest.mock('frontend/components/UI/Anticheat', () => () => null)
jest.mock('frontend/components/UI/TextInputWithIconField', () => () => null)
jest.mock('frontend/hooks/hasAnticheatInfo', () => ({
  hasAnticheatInfo: () => null
}))
jest.mock('frontend/hooks/hasProgress', () => ({
  hasProgress: () => [{}]
}))
jest.mock(
  'frontend/hooks/useOpenDialog',
  () => () => () => Promise.resolve('/tmp/setup.exe')
)
// Under jsdom its `uuid` dependency resolves to the browser ESM build.
jest.mock('short-uuid', () => ({
  __esModule: true,
  default: { generate: () => 'generated' }
}))
jest.mock('react-router-dom', () => ({
  useNavigate: () => () => undefined,
  NavLink: () => null
}))
jest.mock(
  'frontend/screens/Library/components/InstallModal/steamEligibilityProbe',
  () => ({ useSteamBottleEligibility: () => null })
)
jest.mock('frontend/screens/ConsoleMode/controller', () => ({
  getActionButtonIndex: () => 0,
  getBackButtonIndex: () => 1
}))
jest.mock('frontend/screens/ConsoleMode/hooks', () => ({
  useGamepadButtonPress: () => undefined,
  useGamepadInfo: () => ({ layout: '', mapping: '' })
}))
jest.mock(
  'frontend/screens/ConsoleMode/InstallOverlay/consoleSteamTarget',
  () => ({
    consoleSteamWindowsChosen: () => false,
    handOffSteamClientSetupToDesktop: () => undefined,
    isConsoleSteamDualBuild: () => false,
    probeSteamQuickInstallTarget: () => Promise.resolve({ ok: false }),
    releaseUnclaimedSteamClientSetup: () => undefined,
    resolveConsoleActionIntent: () => 'none',
    resolveConsoleSteamPlatformOffer: () => ({
      offered: false,
      options: ['Mac']
    }),
    steamBlockedMessage: () => ['', '']
  })
)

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

const windowApi = {
  requestGameSettings: jest.fn(),
  requestAppSettings: jest.fn(),
  getPerGameBottleName: jest.fn(),
  getPrivateBranchPassword: jest.fn(),
  checkDiskSpace: jest.fn(),
  getGameOverride: jest.fn(),
  getAlternativeWine: jest.fn(),
  addNewApp: jest.fn(),
  runWineCommand: jest.fn(),
  runWineCommandForGame: jest.fn(),
  logError: jest.fn(),
  steamgriddb: { hasApiKey: jest.fn() }
}

/** The global values a merged read would have carried into the game's own file. */
const mergedSettings = {
  wineVersion: wine,
  winePrefix: '/global/prefix',
  enviromentOptions: [{ key: 'GLOBAL', value: '1' }],
  launcherArgs: '--global'
}

beforeEach(() => {
  Object.assign(window, { api: windowApi })
  windowApi.requestGameSettings.mockResolvedValue(mergedSettings)
  windowApi.requestAppSettings.mockResolvedValue({
    defaultInstallPath: '/games'
  })
  windowApi.getPerGameBottleName.mockResolvedValue('bottle-game')
  windowApi.getPrivateBranchPassword.mockResolvedValue('')
  windowApi.checkDiskSpace.mockResolvedValue({
    free: 1000,
    diskSize: 2000,
    validPath: true,
    validFlatpakPath: true
  })
  windowApi.getGameOverride.mockResolvedValue(null)
  windowApi.getAlternativeWine.mockResolvedValue([wine])
  windowApi.addNewApp.mockReturnValue(undefined)
  windowApi.runWineCommand.mockResolvedValue({})
  windowApi.runWineCommandForGame.mockResolvedValue({})
  windowApi.steamgriddb.hasApiKey.mockResolvedValue(false)
  mockWriteConfig.mockResolvedValue(undefined)
  mockInstall.mockResolvedValue(undefined)
  mockGetGameSettings.mockResolvedValue(mergedSettings)
  mockGetGameInfo.mockResolvedValue({
    ...gameInfo,
    runner: 'sideload',
    install: { executable: '/games/x.exe', platform: 'Windows' }
  })
  mockGetInstallInfo.mockResolvedValue({
    game: {},
    manifest: { disk_size: 100, download_size: 50 }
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

async function mountDownload(engineOverride?: string) {
  const backdropClick = jest.fn()
  const view = render(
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
  const view = render(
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
  const view = render(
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
  const view = render(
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

    expect(mockWriteConfig.mock.calls).toEqual([
      [{ appName: 'game', config: expected }]
    ])
    expect(mockInstall).toHaveBeenCalledTimes(1)
    expect(windowApi.requestGameSettings).not.toHaveBeenCalled()
  })

  test.each([
    ['Wine', undefined],
    ['engine', 'automatic']
  ])('installs only after the %s save resolves', async (_arm, engine) => {
    let finishWrite: () => void = () => undefined
    mockWriteConfig.mockReturnValue(
      new Promise<void>((resolve) => (finishWrite = resolve))
    )
    const { view } = await mount(engine)
    await press(view.getByText(button))
    expect(mockWriteConfig).toHaveBeenCalledTimes(1)
    expect(mockInstall).not.toHaveBeenCalled()

    finishWrite()
    await flush()
    expect(mockInstall).toHaveBeenCalledTimes(1)
  })
})

describe('SideloadDialog', () => {
  test('adding an app with an engine choice saves only the engine keys', async () => {
    const { view } = await mountSideload('automatic')
    await press(view.getByText('Finish'))

    expect(mockWriteConfig.mock.calls).toEqual([
      [{ appName: 'game', config: engineConfig }]
    ])
    expect(mockGetGameSettings).not.toHaveBeenCalled()
  })

  test('running an installer with a Wine choice saves only the prefix and version', async () => {
    const { view } = await mountSideload()
    await press(view.getByText('Run Installer First'))

    expect(mockWriteConfig.mock.calls).toEqual([
      [
        {
          appName: 'game',
          config: { winePrefix: '/prefixes/game', wineVersion: wine }
        }
      ]
    ])
    // The one-off run still gets the full settings; nothing stores them.
    expect(windowApi.runWineCommand).toHaveBeenCalledWith(
      expect.objectContaining({
        gameSettings: {
          ...mergedSettings,
          winePrefix: '/prefixes/game',
          wineVersion: wine
        }
      })
    )
  })

  test('running an installer with an engine choice saves only the engine keys', async () => {
    const { view } = await mountSideload('automatic')
    await press(view.getByText('Run Installer First'))

    expect(mockWriteConfig.mock.calls).toEqual([
      [{ appName: 'game', config: engineConfig }]
    ])
    expect(windowApi.runWineCommandForGame).toHaveBeenCalledTimes(1)
    expect(mockGetGameSettings).not.toHaveBeenCalled()
  })
})

describe('Console Mode', () => {
  test('saves only the Wine version', async () => {
    const { view } = await mountConsole()
    await press(view.getByText('Install'))

    expect(mockWriteConfig.mock.calls).toEqual([
      [{ appName: 'game', config: { wineVersion: wine } }]
    ])
    expect(mockInstall).toHaveBeenCalledTimes(1)
    expect(windowApi.requestGameSettings).not.toHaveBeenCalled()
  })
})

/** A refused or failed `writeConfig` rejects: every caller says so and stays usable. */
describe('a save that fails', () => {
  const saveFailed: unknown = expect.objectContaining({
    showDialog: true,
    type: 'ERROR',
    title: 'Settings not saved'
  })

  beforeEach(() => {
    mockWriteConfig.mockRejectedValue(new Error('writeConfig: Io'))
  })

  test.each(dialogs)(
    '$name says so and does not install',
    async ({ mount, button }) => {
      const { view } = await mount()
      await press(view.getByText(button))

      expect(mockShowDialogModal).toHaveBeenCalledWith(saveFailed)
      expect(mockInstall).not.toHaveBeenCalled()
      expect(windowApi.logError).toHaveBeenCalled()
    }
  )

  test('ThirdPartyDialog stays open for another try', async () => {
    const { view, backdropClick } = await mountThirdParty()
    await press(view.getByText('button.install'))
    expect(backdropClick).not.toHaveBeenCalled()

    mockWriteConfig.mockResolvedValue(undefined)
    await press(view.getByText('button.install'))
    expect(mockInstall).toHaveBeenCalledTimes(1)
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
      expect(windowApi.runWineCommand).not.toHaveBeenCalled()
      expect(windowApi.runWineCommandForGame).not.toHaveBeenCalled()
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
    expect(mockInstall).not.toHaveBeenCalled()

    mockWriteConfig.mockResolvedValue(undefined)
    await press(view.getByText('Install'))
    expect(mockInstall).toHaveBeenCalledTimes(1)
    expect(onDismiss).toHaveBeenCalled()
  })
})
