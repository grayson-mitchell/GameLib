/**
 * @jest-environment jsdom
 */
/**
 * Humble answering the sign-in page with a refusal (quick 261229-c3e): the overlay says so in plain
 * words and offers Retry. The overlay, the login surface, the panel and the dialog are real.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores and i18n are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import HumbleLogin from '../index'
import { resetAllStores } from 'frontend/state/storeKit'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

const api = {
  storeNew: jest.fn(),
  storeGet: jest.fn(),
  storeSet: jest.fn(),
  logInfo: jest.fn(),
  logError: jest.fn(),
  humbleStartLogin: jest.fn(),
  humbleReconnect: jest.fn(),
  humbleStopLogin: jest.fn(),
  gamepadAction: jest.fn()
}

beforeEach(() => {
  api.storeGet.mockImplementation(
    (_name: string, _key: string, dflt?: unknown) => dflt
  )
  api.humbleStartLogin.mockResolvedValue({ status: 'refused' })
  api.humbleReconnect.mockResolvedValue({ status: 'refused' })
  Object.assign(window, { api })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

const settle = async () =>
  act(async () => new Promise((resolve) => setTimeout(resolve, 0)))

const buttonNamed = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (node) => node.textContent === label
  )

describe('HumbleLogin when Humble refuses the sign-in page', () => {
  it('shows the refused heading and text, a Retry button and no JSON', async () => {
    const dismiss = jest.fn()
    render(<HumbleLogin dismiss={dismiss} onRetry={jest.fn()} />)
    await settle()

    const text = document.body.textContent
    expect(text).toContain('Humble Bundle refused the sign-in page')
    expect(text).toContain(
      "Humble Bundle's website answered with an error (403) instead of its sign-in page. Wait a while, then try again. If your Humble account shows as expired, Logout on its tile also clears the saved web session."
    )
    expect(text).not.toMatch(/[{}]/)
    expect(buttonNamed('Retry')).toBeDefined()
    expect(dismiss).not.toHaveBeenCalled()
  })

  it('Retry calls onRetry once', async () => {
    const onRetry = jest.fn()
    render(<HumbleLogin dismiss={jest.fn()} onRetry={onRetry} />)
    await settle()

    fireEvent.click(buttonNamed('Retry')!)

    expect(onRetry).toHaveBeenCalledTimes(1)
  })
})
