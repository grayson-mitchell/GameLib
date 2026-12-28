/**
 * @jest-environment jsdom
 */
/**
 * quick 261229-c3f: a GOG game's version is chosen on the Version row, not
 * behind Size > Modify…, and the row says that the game is pinned. The real
 * Version and Size rows and both dialogs render over a fake window.api.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { GameInfo, Runner } from 'common/types'
import type { BuildItem, GogInstallInfo } from 'common/types/gog'
import type { GameContextType } from 'frontend/types'
import { installActionGates } from '../../../actions/installActionGates'

const mockGetInstallInfo = jest.fn()
const mockUpdateGame = jest.fn()
const mockPin = jest.fn()

const GameContext = jest.requireActual<
  typeof import('../../../../GameContext')
>('../../../../GameContext').default
const VersionRow =
  jest.requireActual<typeof import('../VersionRow')>('../VersionRow').default
const SizeRow =
  jest.requireActual<typeof import('../SizeRow')>('../SizeRow').default
// Importing the helpers attaches the real API, so the fake goes in afterwards.
Object.assign(window, {
  api: {
    getInstallInfo: mockGetInstallInfo,
    updateGame: mockUpdateGame,
    changeGameVersionPinnedStatus: mockPin,
    gamepadAction: () => Promise.resolve(undefined),
    getPrivateBranchPassword: () => Promise.resolve(''),
    logError: () => undefined,
    logInfo: () => undefined
  }
})

void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const APP = '1207658930'
const FAILURE = "Couldn't load the install details. Details are in the log."
const KEEP = 'buildsSelectorToggle'

const build = (
  build_id: string,
  version_name: string,
  date_published: string,
  branch: string | null = null
) => ({ build_id, version_name, date_published, branch }) as BuildItem

const OLD = build('b-old', '1.0', '2026-01-01T00:00:00Z')
const NEW = build('b-new', '1.1', '2026-06-01T00:00:00Z')
const BETA = build('b-beta', '1.2-beta', '2026-09-01T00:00:00Z', 'beta')

const details = (
  builds: BuildItem[] = [OLD, NEW, BETA],
  branches: Array<string | null> = [null, 'beta']
) =>
  ({
    game: { branches, owned_dlc: [] },
    manifest: { languages: ['en-US', 'de-DE'], builds }
  }) as unknown as GogInstallInfo

const installed = (
  install: Partial<GameInfo['install']> = {},
  runner: Runner = 'gog'
) =>
  ({
    app_name: APP,
    runner,
    title: 'Balrum',
    is_installed: true,
    install: {
      platform: 'windows',
      version: '1.1',
      buildId: 'b-new',
      language: 'en-US',
      install_size: '2 GiB',
      installedDLCs: [],
      ...install
    }
  }) as unknown as GameInfo

const onOld = (install: Partial<GameInfo['install']> = {}) =>
  installed({ version: '1.0', buildId: 'b-old', ...install })

const IDLE = {
  updating: false,
  moving: false,
  installing: false,
  reparing: false
} as unknown as GameContextType['is']

interface RowsProps {
  gameInfo: GameInfo
  is?: GameContextType['is']
  hasUpdate?: boolean
  handleUpdate?: () => void
  installInfo?: GogInstallInfo | null
}

function Rows({
  gameInfo,
  is = IDLE,
  hasUpdate = false,
  handleUpdate = () => undefined,
  installInfo = details()
}: RowsProps) {
  const gates = installActionGates({
    is,
    runner: gameInfo.runner,
    isInstalled: true,
    isThirdPartyManaged: false,
    hasWinePrefix: false,
    hasChangelog: false,
    cloudSavesAvailable: false
  })
  const context = {
    appName: gameInfo.app_name,
    runner: gameInfo.runner,
    gameInfo,
    gameInstallInfo: installInfo,
    is
  } as unknown as GameContextType

  return (
    <GameContext.Provider value={context}>
      <VersionRow
        gameInfo={gameInfo}
        gates={gates}
        handleUpdate={handleUpdate}
        hasUpdate={hasUpdate}
      />
      <SizeRow gameInfo={gameInfo} gates={gates} />
    </GameContext.Provider>
  )
}

const settle = async () => act(() => Promise.resolve())

const show = async (props: RowsProps) => {
  render(<Rows {...props} />)
  await settle()
}

/** One event, then whatever it started. */
const then = async (event: () => void) => {
  await act(() => {
    event()
    return Promise.resolve()
  })
  await settle()
}

const press = async (name: string) =>
  then(() => fireEvent.click(screen.getByText(name)))

const changeButton = () => screen.queryByText('Change version…')

const keepSwitch = () =>
  document.getElementById(KEEP) as HTMLInputElement | null

const flipKeep = async () => then(() => fireEvent.click(keepSwitch()!))

const openSelect = async (id: string) =>
  then(() => fireEvent.mouseDown(document.getElementById(id)!))

const clickOption = async (value: string) =>
  then(() =>
    fireEvent.click(document.querySelector(`li[data-value="${value}"]`)!)
  )

const options = () =>
  Array.from(document.querySelectorAll('li[role="option"]')).map((li) =>
    li.getAttribute('data-value')
  )

const choose = async (id: string, value: string) => {
  await openSelect(id)
  await clickOption(value)
}

const sentUpdate = () =>
  (mockUpdateGame.mock.calls as Array<[Record<string, unknown>]>)[0]![0]

const openVersions = async (props: RowsProps) => {
  await show(props)
  await press('Change version…')
}

beforeEach(() => {
  mockGetInstallInfo.mockImplementation(() => Promise.resolve(details()))
  mockUpdateGame.mockImplementation(() => Promise.resolve({ status: 'done' }))
  mockPin.mockImplementation(() => undefined)
  jest.spyOn(console, 'error').mockImplementation(() => undefined)
})
afterEach(() => {
  cleanup()
  jest.restoreAllMocks()
})

describe('where the version choice is', () => {
  it.each(['windows', 'osx'] as const)(
    'is on the Version row of a GOG game installed as a %s build',
    async (platform) => {
      await show({ gameInfo: installed({ platform }) })

      expect(changeButton()).toBeTruthy()
    }
  )

  it.each([
    ['a GOG Linux build', installed({ platform: 'linux' })],
    ['Epic', installed({}, 'legendary')],
    ['Amazon', installed({}, 'nile')],
    ['Steam', installed({}, 'steam')]
  ])('is not offered for %s', async (_name, gameInfo) => {
    await show({ gameInfo })

    expect(screen.getByText('Version')).toBeTruthy()
    expect(changeButton()).toBeNull()
  })

  it('greys the button while the game is being moved', async () => {
    await show({
      gameInfo: installed(),
      is: { ...IDLE, moving: true }
    })
    const button = screen.getByText('Change version…')

    expect(button.getAttribute('aria-disabled')).toBe('true')
    expect(button.getAttribute('title')).toBe('Wait for the move to finish')
    await press('Change version…')
    expect(screen.queryByText('Game Version')).toBeNull()
    expect(mockGetInstallInfo).not.toHaveBeenCalled()
  })

  it('is no longer in Modify…, which keeps the language', async () => {
    await show({ gameInfo: installed({ pinnedVersion: true }) })
    await press('Modify…')

    expect(screen.getByText('Apply')).toBeTruthy()
    expect(screen.getByRole('tab', { name: 'Language' })).toBeTruthy()
    expect(document.getElementById('languagePick')).toBeTruthy()
    expect(keepSwitch()).toBeNull()
    expect(document.getElementById('modify-branches')).toBeNull()
  })
})

describe('the version dialog', () => {
  it('queues the chosen older build, pins the game and closes', async () => {
    const gameInfo = installed()
    await openVersions({ gameInfo })
    expect(screen.getByText('Game Version')).toBeTruthy()

    await flipKeep()
    await choose('buildsSelectorField', 'b-old')
    await press('Apply')

    expect(mockUpdateGame).toHaveBeenCalledTimes(1)
    expect(sentUpdate()).toMatchObject({
      appName: APP,
      runner: 'gog',
      build: 'b-old'
    })
    expect(sentUpdate().branch).toBeUndefined()
    expect(sentUpdate()).not.toHaveProperty('installLanguage')
    expect(sentUpdate()).not.toHaveProperty('installDlcs')
    expect(mockPin).toHaveBeenCalledWith(APP, 'gog', true)
    expect(screen.queryByText('Game Version')).toBeNull()
  })

  it('updates to the newest build and unpins when the choice is turned off', async () => {
    await openVersions({ gameInfo: onOld({ pinnedVersion: true }) })
    expect(keepSwitch()!.checked).toBe(true)

    await flipKeep()
    await press('Apply')

    expect(mockUpdateGame).toHaveBeenCalledTimes(1)
    expect(sentUpdate().build).toBeUndefined()
    expect(mockPin).toHaveBeenCalledWith(APP, 'gog', false)
  })

  it('keeps the installed version when the switch is turned on', async () => {
    await openVersions({ gameInfo: onOld() })

    await flipKeep()
    await press('Apply')

    expect(mockPin).toHaveBeenCalledWith(APP, 'gog', true)
    expect(mockUpdateGame).not.toHaveBeenCalled()
  })

  it('leaves an unpinned game unpinned when nothing is changed', async () => {
    await openVersions({ gameInfo: onOld() })
    expect(keepSwitch()!.checked).toBe(false)

    await press('Apply')

    expect(mockPin).toHaveBeenCalledWith(APP, 'gog', false)
  })

  it('offers only the versions of the chosen channel, newest first', async () => {
    await openVersions({ gameInfo: installed() })
    await flipKeep()

    await openSelect('buildsSelectorField')
    expect(options()).toEqual(['b-new', 'b-old'])
    await clickOption('b-new')

    await choose('modify-branches', 'beta')
    await press('Apply')

    expect(sentUpdate()).toMatchObject({ branch: 'beta', build: 'b-beta' })
  })

  it.each([
    ['no versions or channels load', details([], [])],
    ['the channel has no builds', details([BETA])]
  ])('can unpin a pinned game when %s', async (_name, info) => {
    mockGetInstallInfo.mockImplementation(() => Promise.resolve(info))
    await openVersions({ gameInfo: onOld({ pinnedVersion: true }) })

    await flipKeep()
    await press('Apply')

    expect(mockPin).toHaveBeenCalledWith(APP, 'gog', false)
    expect(mockUpdateGame).not.toHaveBeenCalled()
  })

  it('says so when GOG lists neither channels nor versions', async () => {
    mockGetInstallInfo.mockImplementation(() =>
      Promise.resolve(details([], []))
    )
    await openVersions({ gameInfo: installed() })

    expect(
      screen.getByText('GOG lists no other version of this game.')
    ).toBeTruthy()
    expect(keepSwitch()).toBeNull()
  })

  it.each([
    ['answers nothing', () => Promise.resolve(null)],
    ['rejects', () => Promise.reject(new Error('gogdl'))]
  ])(
    'says its first read failed when it %s, and Retry reads again',
    async (_name, answer) => {
      mockGetInstallInfo.mockImplementation(answer)
      await openVersions({ gameInfo: installed() })

      expect(screen.getByRole('alert').textContent).toContain(FAILURE)

      mockGetInstallInfo.mockReset()
      mockGetInstallInfo.mockResolvedValue(details())
      await press('Retry')

      expect(mockGetInstallInfo).toHaveBeenCalledTimes(1)
      expect(screen.getByText('Apply')).toBeTruthy()
      expect(screen.queryByRole('alert')).toBeNull()
    }
  )

  it('keeps a loaded form when the read for another channel fails', async () => {
    await openVersions({ gameInfo: installed() })

    mockGetInstallInfo.mockImplementation(() => Promise.resolve(null))
    await choose('modify-branches', 'beta')

    expect(mockGetInstallInfo).toHaveBeenCalledTimes(2)
    expect(screen.getByText('Apply')).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
  })
})

describe('Modify… beside a version choice', () => {
  it('keeps a pinned game on its version when the language changes', async () => {
    await show({ gameInfo: onOld({ pinnedVersion: true }) })
    await press('Modify…')

    await choose('languagePick', 'de-DE')
    await press('Apply')

    expect(mockUpdateGame).toHaveBeenCalledTimes(1)
    expect(sentUpdate()).toMatchObject({
      build: 'b-old',
      installLanguage: 'de-DE'
    })
    expect(mockPin).not.toHaveBeenCalled()
  })

  it('queues nothing when nothing changed and a newer build exists', async () => {
    await show({ gameInfo: onOld(), hasUpdate: true })
    await press('Modify…')

    await press('Apply')

    expect(mockUpdateGame).not.toHaveBeenCalled()
  })
})
