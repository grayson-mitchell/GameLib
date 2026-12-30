/**
 * @jest-environment jsdom
 */
/**
 * quick 261227-hqh: a failed read of the install details is said in the Modify
 * dialog, with Retry, instead of a spinner that never ends.
 *
 * quick 261231-dm2: a read refused for the store's certificate says so.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { GameInfo } from 'common/types'
import type { GogInstallInfo } from 'common/types/gog'

const mockGetInstallInfo = jest.fn()

const ModifyInstallModal =
  jest.requireActual<typeof import('../index')>('../index').default
// Importing the helpers attaches the real API, so the fake goes in afterwards.
Object.assign(window, {
  api: {
    getInstallInfo: mockGetInstallInfo,
    gamepadAction: () => Promise.resolve(undefined),
    getPrivateBranchPassword: () => Promise.resolve(''),
    logError: () => undefined
  }
})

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

const CERTIFICATE_FAILURE =
  "Couldn't load the install details: the store's security certificate was rejected. Check that this computer's date and time are right."
const refused = () => Promise.resolve({ failure: 'certificate' })

const onRetry = jest.fn()

function show(
  gameInstallInfo: GogInstallInfo | null,
  installInfoFailed = false,
  installInfoFailureCause?: 'certificate'
) {
  return render(
    <ModifyInstallModal
      gameInfo={game}
      gameInstallInfo={gameInstallInfo}
      installInfoFailed={installInfoFailed}
      installInfoFailureCause={installInfoFailureCause}
      onRetryInstallInfo={onRetry}
      onClose={() => undefined}
    />
  )
}

const spinner = () => document.querySelector('.UpdateComponent')

const settle = async () => act(async () => {})

const press = async (name: string) =>
  act(async () => {
    fireEvent.click(screen.getByText(name))
  })

beforeEach(() => {
  mockGetInstallInfo.mockReset()
  onRetry.mockReset()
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
    expect(spinner()).toBeNull()
    await press('Retry')
    expect(onRetry).toHaveBeenCalledTimes(1)
  })

  it('spins while the read is still running', () => {
    show(null)

    expect(spinner()).toBeTruthy()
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
      expect(spinner()).toBeNull()

      mockGetInstallInfo.mockReset()
      mockGetInstallInfo.mockResolvedValue(info)
      await press('Retry')
      await settle()

      expect(mockGetInstallInfo).toHaveBeenCalledTimes(1)
      expect(screen.getByText('Apply')).toBeTruthy()
      expect(screen.queryByRole('alert')).toBeNull()
    }
  )
})

const alertText = () => screen.getByRole('alert').textContent

describe('Modify dialog with the store certificate refused', () => {
  it("names the certificate when the page's read did, with Retry", async () => {
    show(null, true, 'certificate')

    expect(alertText()).toContain(CERTIFICATE_FAILURE)
    expect(alertText()).not.toContain(FAILURE)
    await press('Retry')
    expect(onRetry).toHaveBeenCalledTimes(1)
  })

  it("names the certificate when the GOG form's own read does, and Retry reads again", async () => {
    mockGetInstallInfo.mockImplementation(refused)
    show(info)
    await settle()

    expect(alertText()).toContain(CERTIFICATE_FAILURE)
    expect(spinner()).toBeNull()

    mockGetInstallInfo.mockReset()
    mockGetInstallInfo.mockResolvedValue(info)
    await press('Retry')
    await settle()

    expect(mockGetInstallInfo).toHaveBeenCalledTimes(1)
    expect(screen.getByText('Apply')).toBeTruthy()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('does not keep the cause when the Retry fails for another reason', async () => {
    mockGetInstallInfo.mockImplementation(refused)
    show(info)
    await settle()

    mockGetInstallInfo.mockImplementation(() => Promise.resolve(null))
    await press('Retry')
    await settle()

    expect(alertText()).toContain(FAILURE)
    expect(alertText()).not.toContain('certificate')
  })
})
