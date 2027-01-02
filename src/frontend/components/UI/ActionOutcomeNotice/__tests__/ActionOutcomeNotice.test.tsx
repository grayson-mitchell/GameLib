/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import {
  pushVerifyOutcome,
  pushWineInstallFailure,
  useActionOutcomeNotice
} from 'frontend/state/ActionOutcomeNotice'
import type { VerifyResult, WineInstallResult } from 'common/types'
import ActionOutcomeNotice from '../index'

// Real i18next with no catalogs: t() returns the default text, so the copy is the shipped English.
void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

beforeEach(() => {
  useActionOutcomeNotice.setState({ notices: [], nextId: 1 })
})
afterEach(cleanup)

const GOBLIN = {
  appName: '1234',
  runner: 'gog',
  title: 'Trash Goblin'
} as const

const verify = (result: VerifyResult) =>
  act(() => pushVerifyOutcome(GOBLIN, result))

const body = () =>
  document.querySelector('.actionOutcomeNoticeBody')?.textContent

const toast = () => document.querySelector('.noticeStackToast')

describe('ActionOutcomeNotice', () => {
  it('renders nothing while nothing is queued', () => {
    const { container } = render(<ActionOutcomeNotice />)
    expect(container.firstChild).toBeNull()
  })

  it.each<[VerifyResult, string, string]>([
    [{ outcome: 'clean' }, 'All files verified', 'success'],
    [{ outcome: 'repaired' }, 'Repaired damaged files', 'success'],
    [{ outcome: 'repaired', files: 1 }, 'Repaired 1 damaged file', 'success'],
    [{ outcome: 'repaired', files: 3 }, 'Repaired 3 damaged files', 'success'],
    [{ outcome: 'finished' }, 'Finished Repairing', 'success'],
    [{ outcome: 'failed' }, 'Verify failed. Details are in the log.', 'failed'],
    [
      { outcome: 'notEnoughSpace', neededBytes: 3543348019 },
      "There isn't enough free disk space to verify this game. The store needs 3.3 GiB free, the size of the whole game.",
      'failed'
    ],
    [
      { outcome: 'notEnoughSpace' },
      "There isn't enough free disk space to verify this game. The store needs room for the whole game.",
      'failed'
    ],
    [
      { outcome: 'unconfirmed' },
      "The store's check ended without saying how it went. Verify again to be sure, or see the log.",
      'neutral'
    ],
    [
      { outcome: 'partlyChecked' },
      'Only part of this game could be checked. Everything that could be checked is fine now.',
      'neutral'
    ],
    [
      { outcome: 'busy' },
      'Another task for this game or store is still running. Try Verify again when it has finished.',
      'neutral'
    ],
    [
      { outcome: 'handedOffToSteam' },
      'Steam is checking the files. Its Downloads page shows the progress.',
      'neutral'
    ],
    [
      { outcome: 'needsSteamRestart' },
      "Steam hasn't picked up this game yet. Choose Restart Steam now on the game's page, then verify again.",
      'neutral'
    ],
    [
      { outcome: 'needsSteamSignIn' },
      'Steam is signed out. Sign in to Steam, then verify again.',
      'neutral'
    ],
    [
      { outcome: 'offline' },
      "You're offline. Verify needs an internet connection.",
      'neutral'
    ]
  ])('says how a Verify ended: %j', (result, text, tone) => {
    render(<ActionOutcomeNotice />)
    verify(result)
    expect(screen.getByText('Trash Goblin')).toBeTruthy()
    expect(body()).toBe(text)
    expect(screen.getByRole('alert')).toBeTruthy()
    expect(toast()?.className).toContain(`actionOutcomeNotice--${tone}`)
  })

  it('shows nothing for a Verify the user stopped', () => {
    const { container } = render(<ActionOutcomeNotice />)
    verify({ outcome: 'stopped' })
    expect(container.firstChild).toBeNull()
  })

  it.each<[WineInstallResult['step'], string]>([
    [
      'download',
      'The download failed. Try again, and check your internet connection if it keeps failing.'
    ],
    [
      'noLink',
      'This version has no usable download link. Refresh the list or choose another version.'
    ],
    ['checksum', 'The downloaded file is damaged. Try again.'],
    [
      'unpack',
      "The downloaded file couldn't be unpacked. It may be damaged, or the disk may be full."
    ],
    [
      'files',
      "GameLib couldn't read or write the files. Check the free disk space and the access to the install folder."
    ],
    ['other', 'Details are in the log.'],
    [undefined, 'Details are in the log.']
  ])('names the version and gives the reason of step %s', (step, text) => {
    render(<ActionOutcomeNotice />)
    act(() => pushWineInstallFailure('GE-Proton9-1', step))
    expect(screen.getByText("Couldn't install GE-Proton9-1")).toBeTruthy()
    expect(body()).toBe(text)
    expect(text.includes('internet connection')).toBe(step === 'download')
    expect(toast()?.className).toContain('actionOutcomeNotice--failed')
  })

  it('dismiss removes that notice only, once its exit has run', () => {
    render(<ActionOutcomeNotice />)
    verify({ outcome: 'clean' })
    act(() => pushWineInstallFailure('GE-Proton9-1', 'unpack'))

    fireEvent.click(screen.getAllByLabelText('Dismiss')[0] as Element)
    const leaving = toast() as Element
    expect(leaving.className).toContain('noticeStackToast--leaving')
    fireEvent.animationEnd(leaving, { animationName: 'noticeStackToastOut' })
    fireEvent.animationEnd(
      document.querySelector('.noticeStackSlot--collapsing') as Element,
      { animationName: 'noticeStackSlotClose' }
    )

    expect(useActionOutcomeNotice.getState().notices).toEqual([
      expect.objectContaining({ kind: 'wineInstall' })
    ])
    expect(screen.queryByText('Trash Goblin')).toBeNull()
    expect(screen.getByText("Couldn't install GE-Proton9-1")).toBeTruthy()
  })
})
