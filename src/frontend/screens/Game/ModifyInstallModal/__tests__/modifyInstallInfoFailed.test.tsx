/**
 * @jest-environment jsdom
 */
/**
 * quick 261227-hqh: a failed read of the install details is said in the Modify
 * dialog, with Retry, instead of a spinner that never ends.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { ReactNode } from 'react'
import type { GameInfo } from 'common/types'
import type { GogInstallInfo } from 'common/types/gog'
import ModifyInstallModal from '../index'

const mockGetInstallInfo = jest.fn()

jest.mock('frontend/helpers', () => ({
  getInstallInfo: (...args: unknown[]) =>
    mockGetInstallInfo(...args) as unknown,
  getPreferredInstallLanguage: () => undefined
}))

jest.mock('frontend/components/UI', () => ({
  InfoBox: () => null,
  ToggleSwitch: () => null,
  UpdateComponent: () => <div data-testid="spinner" />,
  TabPanel: ({ children }: { children: ReactNode }) => <div>{children}</div>
}))

jest.mock('frontend/components/UI/Dialog', () => ({
  Dialog: ({ children }: { children: ReactNode }) => <div>{children}</div>,
  DialogContent: ({ children }: { children: ReactNode }) => (
    <div>{children}</div>
  ),
  DialogHeader: ({ children }: { children: ReactNode }) => <div>{children}</div>
}))

// Stands in for the branch list: pressing it picks another branch.
jest.mock(
  'frontend/screens/Library/components/InstallModal/DownloadDialog/BranchSelector',
  () => ({
    __esModule: true,
    default: ({ setBranch }: { setBranch: (branch: string) => void }) => (
      <button onClick={() => setBranch('beta')}>other branch</button>
    )
  })
)
jest.mock(
  'frontend/screens/Library/components/InstallModal/DownloadDialog/BuildSelector',
  () => ({ __esModule: true, default: () => null })
)
jest.mock(
  'frontend/screens/Library/components/InstallModal/DownloadDialog/GameLanguageSelector',
  () => ({ __esModule: true, default: () => null })
)
jest.mock(
  'frontend/screens/Library/components/InstallModal/DownloadDialog/DLCDownloadListing',
  () => ({ __esModule: true, default: () => null })
)
jest.mock('../Legendary', () => ({ __esModule: true, default: () => null }))

void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const FAILURE = "Couldn't load the install details. Details are in the log."

const game = {
  app_name: '1207658930',
  runner: 'gog',
  title: 'Balrum',
  is_installed: true,
  install: { platform: 'windows', installedDLCs: [] }
} as unknown as GameInfo

const info = {
  game: { branches: [null, 'beta'], owned_dlc: [] },
  manifest: { languages: ['en-US'], builds: [] }
} as unknown as GogInstallInfo

const onRetry = jest.fn()

function show(
  gameInstallInfo: GogInstallInfo | null,
  installInfoFailed = false
) {
  return render(
    <ModifyInstallModal
      gameInfo={game}
      gameInstallInfo={gameInstallInfo}
      installInfoFailed={installInfoFailed}
      onRetryInstallInfo={onRetry}
      onClose={() => undefined}
    />
  )
}

const settle = async () => act(async () => {})

const press = async (name: string) =>
  act(async () => {
    fireEvent.click(screen.getByText(name))
  })

beforeEach(() => {
  mockGetInstallInfo.mockReset()
  onRetry.mockReset()
  Object.assign(window, {
    api: {
      getPrivateBranchPassword: () => Promise.resolve(''),
      logError: () => undefined
    }
  })
  jest.spyOn(console, 'error').mockImplementation(() => undefined)
})
afterEach(() => {
  cleanup()
  jest.restoreAllMocks()
})

describe('Modify dialog with the install details unread', () => {
  it("says the page's read failed, with Retry, instead of spinning", async () => {
    show(null, true)

    expect(screen.getByRole('alert').textContent).toContain(FAILURE)
    expect(screen.queryByTestId('spinner')).toBeNull()
    await press('Retry')
    expect(onRetry).toHaveBeenCalledTimes(1)
  })

  it('spins while the read is still running', () => {
    show(null)

    expect(screen.getByTestId('spinner')).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it.each([
    ['answers nothing', () => Promise.resolve(null)],
    ['rejects', () => Promise.reject(new Error('gogdl'))]
  ])(
    "says the GOG form's own read failed when it %s, and Retry asks again",
    async (_name, answer) => {
      mockGetInstallInfo.mockImplementation(answer)
      show(info)
      await settle()

      expect(screen.getByRole('alert').textContent).toContain(FAILURE)
      expect(screen.queryByTestId('spinner')).toBeNull()

      mockGetInstallInfo.mockReset()
      mockGetInstallInfo.mockResolvedValue(info)
      await press('Retry')
      await settle()

      expect(mockGetInstallInfo).toHaveBeenCalledTimes(1)
      expect(screen.getByText('Apply')).toBeTruthy()
      expect(screen.queryByRole('alert')).toBeNull()
    }
  )

  it('keeps a loaded form when the read for another branch fails', async () => {
    mockGetInstallInfo.mockResolvedValue(info)
    show(info)
    await settle()

    mockGetInstallInfo.mockResolvedValue(null)
    await press('other branch')
    await settle()

    expect(mockGetInstallInfo).toHaveBeenCalledTimes(2)
    expect(screen.getByText('Apply')).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
  })
})
