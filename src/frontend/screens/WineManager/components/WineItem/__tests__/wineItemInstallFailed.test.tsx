/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'

import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { ReactNode } from 'react'
import { useActionOutcomeNotice } from 'frontend/state/ActionOutcomeNotice'
import type { WineInstallResult, WineVersionInfo } from 'common/types'

jest.mock('frontend/helpers', () => ({
  size: (bytes: number) => `${bytes} B`
}))

jest.mock('frontend/components/UI', () => ({
  SvgButton: (props: {
    title: string
    onClick: () => void
    children: ReactNode
  }) => (
    <button title={props.title} onClick={props.onClick}>
      {props.children}
    </button>
  )
}))

const mockApi = {
  installWineVersion: jest.fn(),
  removeWineVersion: jest.fn(),
  handleProgressOfWineManager: jest.fn(),
  logError: jest.fn(),
  abort: jest.fn(),
  showItemInFolder: jest.fn(),
  openWebviewPage: jest.fn()
}

// The Wine Manager's store subscribes to the backend when it is imported.
Object.assign(window, { api: mockApi })
const WineItem =
  jest.requireActual<typeof import('../index')>('../index').default

// Real i18next with no catalogs: t() returns the default text, so the copy is the shipped English.
void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false,
  interpolation: { escapeValue: false }
})

const VERSION = 'Proton-CachyOS-latest'

function show(extra: Partial<WineVersionInfo> = {}) {
  const release = {
    version: VERSION,
    type: 'GE-Proton',
    date: '2026-12-01',
    download: 'https://downloads.invalid/x.tar.xz',
    downsize: 100,
    disksize: 300,
    checksum: '',
    release_notes_link: '',
    isInstalled: false,
    hasUpdate: false,
    installDir: '',
    ...extra
  } as WineVersionInfo
  return render(<WineItem {...release} />)
}

const press = async (title: string) =>
  act(async () => {
    fireEvent.click(screen.getByTitle(title))
  })

const answers = (result: WineInstallResult) =>
  mockApi.installWineVersion.mockResolvedValue(result)

const notices = () => useActionOutcomeNotice.getState().notices

const sizeText = () => document.querySelector('.sizeValue')?.textContent

beforeEach(() => {
  mockApi.installWineVersion.mockReset()
  mockApi.logError.mockReset()
  useActionOutcomeNotice.setState({ notices: [], nextId: 1 })
})
afterEach(cleanup)

describe('WineItem: a failed install is announced', () => {
  it('pushes one notice with the version and step, and the row reads not installed', async () => {
    answers({ outcome: 'error', step: 'unpack' })
    show()
    await press('Install')

    expect(notices()).toEqual([
      { id: 1, kind: 'wineInstall', version: VERSION, step: 'unpack' }
    ])
    expect(sizeText()).toBe('Installation Failed')
    expect(screen.getByTitle('Install')).toBeTruthy()
  })

  it.each<WineInstallResult['outcome']>(['success', 'abort'])(
    'says nothing for an install that ended as %s',
    async (outcome) => {
      answers({ outcome })
      show()
      await press('Install')

      expect(notices()).toEqual([])
      expect(sizeText()).toBe('100 B')
    }
  )

  it('pushes a notice without a step and logs when the invoke rejects', async () => {
    mockApi.installWineVersion.mockRejectedValue(
      'installWineVersion: not ready'
    )
    show()
    await press('Install')

    expect(notices()).toEqual([
      { id: 1, kind: 'wineInstall', version: VERSION }
    ])
    expect(mockApi.logError).toHaveBeenCalledTimes(1)
    expect(sizeText()).toBe('Installation Failed')
  })

  it('clears the row text when Install is pressed again', async () => {
    answers({ outcome: 'error', step: 'download' })
    show()
    await press('Install')
    expect(sizeText()).toBe('Installation Failed')

    mockApi.installWineVersion.mockReturnValue(new Promise(() => undefined))
    await press('Install')
    expect(sizeText()).toBe('100 B')
  })

  it('keeps the size of an installed version whose update failed, and still says so', async () => {
    answers({ outcome: 'error', step: 'checksum' })
    const view = show({ isInstalled: true, hasUpdate: true })
    await press('Update')

    expect(notices()).toHaveLength(1)
    expect(sizeText()).toBe('300 B')

    // Uninstalling it afterwards is not a failed install.
    await press('Uninstall')
    view.rerender(
      <WineItem
        {...({
          version: VERSION,
          downsize: 100,
          disksize: 300,
          isInstalled: false
        } as WineVersionInfo)}
      />
    )
    expect(sizeText()).toBe('100 B')
  })
})
