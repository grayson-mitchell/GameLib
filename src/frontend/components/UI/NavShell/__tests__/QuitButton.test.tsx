/**
 * Structural tests for `QuitButton`, the relocated Quit action (34.10-05
 * Task 2). No test file for this component existed before 34.12-03.
 *
 * No jsdom / react-test-renderer is installed in this project (see
 * `src/frontend/jest.config.js` docstring) -- `QuitButton` uses `useContext`
 * and `useTranslation` but no `useState`/`useEffect`, so it needs no hooks
 * harness; it is invoked directly, exactly the way `NavItem.test.tsx`
 * invokes `NavItem`.
 */
import type { ReactElement, ReactNode } from 'react'

type MockContextValue = {
  showDialogModal: jest.Mock
}

function makeContextValue(
  overrides: Partial<MockContextValue> = {}
): MockContextValue {
  return {
    showDialogModal: jest.fn(),
    ...overrides
  }
}

let contextValue: MockContextValue = makeContextValue()

jest.mock('react', () => {
  const { withStoreHooks } = jest.requireActual<
    typeof import('frontend/testUtils/storeHookReact')
  >('frontend/testUtils/storeHookReact')
  return withStoreHooks(jest.requireActual<typeof import('react')>('react'), {
    useContext: () => contextValue
  } as unknown as Partial<typeof import('react')>)
})

jest.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (_key: string, defaultValue: string): string => defaultValue
  })
}))

jest.mock('@fortawesome/react-fontawesome', () => ({
  FontAwesomeIcon: (props: Record<string, unknown>) => ({
    type: 'mock-fontawesome-icon',
    props
  })
}))

jest.mock('frontend/helpers', () => ({
  handleQuit: jest.fn()
}))

// Imported after the mocks above (textual order -- this project's ts-jest
// setup does not hoist jest.mock like babel-jest).
import 'frontend/testUtils/tauriWindow'
import useUiState from 'frontend/state/uiState'
import { resetAllStores } from 'frontend/state/storeKit'
import { handleQuit } from 'frontend/helpers'
import QuitButton from '../components/QuitButton'

afterEach(() => resetAllStores())

function setContext(value: MockContextValue): void {
  contextValue = value
  useUiState.setState({
    showDialogModal: value.showDialogModal
  } as unknown as Partial<ReturnType<typeof useUiState.getState>>)
}

type AnyProps = Record<string, unknown> & { children?: ReactNode }
type AnyElement = ReactElement<AnyProps> & { props: AnyProps }

beforeEach(() => {
  setContext(makeContextValue())
})

describe('QuitButton', () => {
  it('returns a <button> element', () => {
    const element = QuitButton() as AnyElement
    expect(element.type).toBe('button')
  })

  it('carries data-tour="nav-quit"', () => {
    const element = QuitButton() as AnyElement
    expect(element.props['data-tour']).toBe('nav-quit')
  })

  it('carries className "NavItem" -- the anchor lands on the row element, not an inner wrapper', () => {
    const element = QuitButton() as AnyElement
    expect(element.props.className).toBe('NavItem')
  })

  it('invoking onClick calls handleQuit once and opens no modal', () => {
    const showDialogModal = jest.fn()
    setContext(makeContextValue({ showDialogModal }))

    const element = QuitButton() as AnyElement
    ;(element.props.onClick as () => void)()

    expect(handleQuit).toHaveBeenCalledTimes(1)
    expect(showDialogModal).not.toHaveBeenCalled()
  })

  it('still renders the icon and the Quit label', () => {
    const element = QuitButton() as AnyElement
    const [iconWrapper, label] = element.props.children as [
      AnyElement,
      AnyElement
    ]
    expect(iconWrapper.props.className).toBe('NavItem__icon')
    expect(label.type).toBe('span')
    expect(label.props.children).toBe('Quit')
  })
})
