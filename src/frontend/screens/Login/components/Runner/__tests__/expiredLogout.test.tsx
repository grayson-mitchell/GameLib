/**
 * @jest-environment jsdom
 */
/**
 * Logout on an expired tile (quick 261229-c3e). An expired account reads as signed out, so without
 * this there is no control that clears its saved web session. The component is the real one.
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: the stores, i18n and routing are real.
import { use as registerI18nPlugin } from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import Runner from '../index'
import { resetAllStores } from 'frontend/state/storeKit'

void registerI18nPlugin(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

beforeEach(() => {
  Object.assign(window, {
    api: { storeNew: jest.fn(), storeGet: jest.fn(), logError: jest.fn() }
  })
})

afterEach(() => {
  cleanup()
  resetAllStores()
})

type Overrides = Partial<React.ComponentProps<typeof Runner>>

function renderTile(overrides: Overrides = {}) {
  const props = {
    class: 'humble',
    buttonText: 'Session expired — Reconnect',
    loginUrl: '/loginweb/humble',
    icon: () => null,
    isLoggedIn: false,
    logoutAction: jest.fn(),
    primaryLoginAction: jest.fn(),
    disabled: false,
    ...overrides
  }
  render(
    <MemoryRouter>
      <Runner {...props} />
    </MemoryRouter>
  )
  return props
}

const control = (label: string) =>
  [...document.querySelectorAll<HTMLElement>('[role="button"]')].find(
    (node) => node.textContent === label
  )

const settle = async () =>
  act(async () => new Promise((resolve) => setTimeout(resolve, 0)))

describe('Runner with an expired account to log out of', () => {
  it('signed out with expiredLogout: both the sign-in control and Logout are there', () => {
    renderTile({ expiredLogout: true })

    expect(control('Session expired — Reconnect')).toBeDefined()
    expect(control('Logout')).toBeDefined()
    expect(control('Logout')!.classList).toContain('logged')
  })

  it('Logout calls logoutAction once by click and does not sign in', async () => {
    const props = renderTile({ expiredLogout: true })

    fireEvent.click(control('Logout')!)
    await settle()

    expect(props.logoutAction).toHaveBeenCalledTimes(1)
    expect(props.primaryLoginAction).not.toHaveBeenCalled()
  })

  it('Logout calls logoutAction once by Enter', async () => {
    const props = renderTile({ expiredLogout: true })

    fireEvent.keyDown(control('Logout')!, { key: 'Enter' })
    await settle()

    expect(props.logoutAction).toHaveBeenCalledTimes(1)
    expect(props.primaryLoginAction).not.toHaveBeenCalled()
  })

  it('shows Logging out while the logout runs', async () => {
    let finish: () => void = () => undefined
    renderTile({
      expiredLogout: true,
      logoutAction: async () =>
        new Promise<void>((resolve) => (finish = resolve))
    })

    fireEvent.click(control('Logout')!)

    expect(document.body.textContent).toContain('Logging out...')
    expect(control('Logout')).toBeUndefined()
    await act(async () => finish())
    expect(control('Logout')).toBeDefined()
  })

  it('disabled: Logout is out of the tab order', () => {
    renderTile({ expiredLogout: true, disabled: true })

    expect(control('Logout')!.getAttribute('tabindex')).toBe('-1')
    expect(control('Logout')!.getAttribute('aria-disabled')).toBe('true')
  })

  it('without expiredLogout a signed-out tile has no Logout', () => {
    renderTile()

    expect(control('Session expired — Reconnect')).toBeDefined()
    expect(control('Logout')).toBeUndefined()
    expect(
      document.querySelector('.runnerButtons')!.getAttribute('class')
    ).toBe('runnerButtons')
  })

  it('signed in: one Logout, and no second row layout', () => {
    renderTile({ isLoggedIn: true, expiredLogout: true })

    expect(document.querySelectorAll('.logged')).toHaveLength(1)
    expect(
      document.querySelector('.runnerButtons')!.getAttribute('class')
    ).toBe('runnerButtons')
  })
})
