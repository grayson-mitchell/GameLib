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
const useLibraryState = jest.requireActual<
  typeof import('frontend/state/libraryState')
>('frontend/state/libraryState').default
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
const CERTIFICATE_FAILURE =
  "Couldn't load the install details: the store's security certificate was rejected. Check that this computer's date and time are right."
const refused = () => Promise.resolve({ failure: 'certificate' })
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

/** GOG records no build id for a Linux build. */
const pinnedLinux = () =>
  installed({ platform: 'linux', buildId: '', pinnedVersion: true })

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
  installInfoFailed?: boolean
  installInfoFailureCause?: 'certificate'
}

function Rows({
  gameInfo,
  is = IDLE,
  hasUpdate = false,
  handleUpdate = () => undefined,
  installInfo = details(),
  installInfoFailed,
  installInfoFailureCause
}: RowsProps) {
  const gates = installActionGates({
    is,
    runner: gameInfo.runner,
    isInstalled: true,
    isThirdPartyManaged: false,
    hasWinePrefix: false,
    hasChangelog: false,
    cloudSavesAvailable: false,
    steamInstallCount: 0
  })
  const context = {
    appName: gameInfo.app_name,
    runner: gameInfo.runner,
    gameInfo,
    gameInstallInfo: installInfo,
    installInfoFailed,
    installInfoFailureCause,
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

  it('lets a pinned Linux build be unpinned, and offers it no version', async () => {
    await openVersions({
      gameInfo: pinnedLinux()
    })

    expect(document.getElementById('buildsSelectorField')).toBeNull()
    expect(keepSwitch()!.checked).toBe(true)
    await flipKeep()
    await press('Apply')

    expect(mockPin).toHaveBeenCalledWith(APP, 'gog', false)
    expect(mockUpdateGame).not.toHaveBeenCalled()
  })

  it('keeps the pin of a Linux build when nothing, or on and off, is pressed', async () => {
    await openVersions({ gameInfo: pinnedLinux() })
    await press('Apply')
    expect(mockPin).toHaveBeenLastCalledWith(APP, 'gog', true)

    await press('Change version…')
    await flipKeep()
    expect(keepSwitch()!.checked).toBe(false)
    await flipKeep()
    expect(keepSwitch()!.checked).toBe(true)
    await press('Apply')

    expect(mockPin).toHaveBeenLastCalledWith(APP, 'gog', true)
    expect(mockUpdateGame).not.toHaveBeenCalled()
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
    ['leaves the beta channel', 'null', { branch: '', build: undefined }],
    ['stays on the beta channel', 'beta', { branch: 'beta', build: undefined }]
  ])('%s when %s is chosen', async (_name, channel, expected) => {
    await openVersions({
      gameInfo: installed({ branch: 'beta', buildId: 'b-beta-old' })
    })

    await choose('modify-branches', channel)
    await press('Apply')

    expect(mockUpdateGame).toHaveBeenCalledTimes(1)
    expect(sentUpdate()).toMatchObject(expected)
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

  it.each([
    ['an unpinned game', false],
    ['a pinned game', true]
  ])(
    'does not pin %s to a channel whose versions are not listed',
    async (_name, pinnedVersion) => {
      mockGetInstallInfo.mockImplementation(() =>
        Promise.resolve(details([OLD, NEW]))
      )
      await openVersions({ gameInfo: installed({ pinnedVersion }) })
      if (!pinnedVersion) await flipKeep()
      expect(keepSwitch()!.checked).toBe(true)

      await choose('modify-branches', 'beta')
      // What Apply will do is what the switch shows.
      expect(keepSwitch()?.checked ?? false).toBe(false)
      await press('Apply')

      expect(sentUpdate().branch).toBe('beta')
      expect(sentUpdate().build).toBeUndefined()
      expect(mockPin).toHaveBeenCalledWith(APP, 'gog', false)
    }
  )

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

  it('names a refused certificate for its first read, and drops the cause on the next failure', async () => {
    mockGetInstallInfo.mockImplementation(refused)
    await openVersions({ gameInfo: installed() })

    expect(screen.getByRole('alert').textContent).toContain(CERTIFICATE_FAILURE)

    mockGetInstallInfo.mockImplementation(() => Promise.resolve(null))
    await press('Retry')

    expect(screen.getByRole('alert').textContent).toContain(FAILURE)
    expect(screen.getByRole('alert').textContent).not.toContain('certificate')

    mockGetInstallInfo.mockImplementation(refused)
    await press('Retry')
    mockGetInstallInfo.mockResolvedValue(details())
    await press('Retry')

    expect(screen.getByText('Apply')).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('keeps a loaded form when the read for another channel is refused for a certificate', async () => {
    await openVersions({ gameInfo: installed() })

    mockGetInstallInfo.mockImplementation(refused)
    await choose('modify-branches', 'beta')

    expect(mockGetInstallInfo).toHaveBeenCalledTimes(2)
    expect(screen.getByText('Apply')).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
  })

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
  it("is told the cause of the page's failed read", async () => {
    await show({
      gameInfo: installed(),
      installInfo: null,
      installInfoFailed: true,
      installInfoFailureCause: 'certificate'
    })
    await press('Modify…')

    expect(screen.getByRole('alert').textContent).toContain(CERTIFICATE_FAILURE)
  })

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

describe('the pin on the Version row', () => {
  const PINNED_REASON = 'This game is pinned. Use Change version… to update it'
  const value = () => document.querySelector('.fact__value')!
  const update = () => screen.getByText('Update')

  it('says the pinned version is older than the newest one', async () => {
    await show({ gameInfo: onOld({ pinnedVersion: true }) })

    expect(value().textContent).toBe('1.0 · pinned to an older version')
  })

  it.each([
    ['the newest version is installed', installed, details()],
    ['the details are not read', onOld, null],
    ['GOG lists no versions', onOld, details([], [])]
  ])('says only that it is pinned when %s', async (_name, game, info) => {
    await show({
      gameInfo: game({ pinnedVersion: true }),
      installInfo: info
    })

    expect(value().textContent).toMatch(/^1\.[01] · pinned to this version$/)
  })

  it('says pinned, not available, while an update is listed', async () => {
    await show({
      gameInfo: onOld({ pinnedVersion: true }),
      hasUpdate: true
    })

    expect(value().textContent).toBe('1.0 · pinned to an older version')
  })

  it('does not call a beta version older than a default channel one', async () => {
    const beta = build('b-beta-1', '0.9', '2026-03-01T00:00:00Z', 'beta')
    await show({
      gameInfo: installed({
        version: '0.9',
        buildId: 'b-beta-1',
        branch: 'beta',
        pinnedVersion: true
      }),
      installInfo: details([NEW, beta])
    })

    expect(value().textContent).toBe('0.9 · pinned to this version')
  })

  it('says pinned with an unknown version too', async () => {
    await show({
      gameInfo: installed({ version: '', pinnedVersion: true }),
      hasUpdate: true
    })

    expect(value().textContent).toBe('Unknown · pinned to this version')
    expect(value().getAttribute('title')).toBe(
      "Unknown: GameLib doesn't update this game while it is pinned"
    )
  })

  it('says in the tooltip that GameLib leaves the game alone', async () => {
    await show({ gameInfo: onOld({ pinnedVersion: true }) })

    expect(value().getAttribute('title')).toBe(
      "1.0: GameLib doesn't update this game while it is pinned"
    )
  })

  it('greys Update and points to Change version…', async () => {
    const handleUpdate = jest.fn()
    await show({ gameInfo: onOld({ pinnedVersion: true }), handleUpdate })

    expect(update().getAttribute('aria-disabled')).toBe('true')
    expect(update().getAttribute('title')).toBe(PINNED_REASON)
    await press('Update')
    expect(handleUpdate).not.toHaveBeenCalled()
  })

  it('gives the move as the reason while the game is being moved', async () => {
    await show({
      gameInfo: onOld({ pinnedVersion: true }),
      is: { ...IDLE, moving: true }
    })

    expect(update().getAttribute('title')).toBe('Wait for the move to finish')
  })

  it('leaves a game that is not pinned as it was', async () => {
    const handleUpdate = jest.fn()
    await show({ gameInfo: onOld(), handleUpdate })

    expect(value().textContent).toBe('1.0 · up to date')
    expect(value().getAttribute('title')).toBe('1.0')
    expect(update().getAttribute('aria-disabled')).toBeNull()
    await press('Update')
    expect(handleUpdate).toHaveBeenCalledTimes(1)
  })

  it('takes a game that gets pinned off the update list', async () => {
    useLibraryState.setState({ gameUpdates: [APP, 'other'] })
    await openVersions({ gameInfo: onOld(), hasUpdate: true })

    await flipKeep()
    await press('Apply')

    expect(useLibraryState.getState().gameUpdates).toEqual(['other'])
  })

  it('leaves the update list alone when nothing is pinned', async () => {
    useLibraryState.setState({ gameUpdates: [APP] })
    await openVersions({ gameInfo: installed() })

    await press('Apply')

    expect(useLibraryState.getState().gameUpdates).toEqual([APP])
  })
})
