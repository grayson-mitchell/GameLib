/**
 * Todo 2026-12-11-eos-panel-offers-update-right-after-a-fresh-install.
 *
 * Right after a fresh install the panel must compare the INSTALLED version with the latest one,
 * so `installEosOverlay()` has to re-read the status before it runs the update check. Without
 * that, the version stays at the not-installed '' and the panel offers Update.
 *
 * Harness copied from `removeEosOverlayConfirmation.test.tsx` (see its header): a slot/cursor
 * `useState`, no-op `useEffect`s, and a direct `EosOverlay()` call. Added here: `__resetCursor`,
 * which re-renders over the same slots so the post-install state can be read back as a tree.
 */
import 'frontend/testUtils/tauriWindow'
import type { ReactElement, ReactNode } from 'react'
import { at, defined } from '../../../../__tests__/fixtures/indexed'

interface CapturedDialogOptions {
  title: string
  message: string
  buttons: { text: string; onClick?: () => void | Promise<void> }[]
  type: string
}

interface OverlayStatus {
  isInstalled: boolean
  version?: string
}

const mockShowDialogModal = jest.fn<void, [unknown]>()
const mockInstallEosOverlay = jest.fn<Promise<string | null>, []>()
const mockGetEosOverlayStatus = jest.fn<Promise<OverlayStatus>, []>()
const mockUpdateEosOverlayInfo = jest.fn<Promise<void>, []>()
const mockGetLatestEosOverlayVersion = jest.fn<Promise<string>, []>()
const mockLogError = jest.fn()

jest.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (_key: string, defaultValue?: string): string => defaultValue ?? _key
  })
}))

jest.mock('react', () => {
  const actualReact = jest.requireActual<typeof import('react')>('react')
  const UNSET = Symbol('unset')
  let slots: unknown[] = []
  let cursor = 0

  function ensureLength(n: number) {
    while (slots.length <= n) slots.push(UNSET)
  }

  const { withStoreHooks } = jest.requireActual<
    typeof import('frontend/testUtils/storeHookReact')
  >('frontend/testUtils/storeHookReact')

  return withStoreHooks(actualReact, {
    useState: (initial: unknown) => {
      const idx = cursor++
      ensureLength(idx)
      if (slots[idx] === UNSET) {
        slots[idx] =
          typeof initial === 'function' ? (initial as () => unknown)() : initial
      }
      const setState = (updater: unknown) => {
        slots[idx] =
          typeof updater === 'function'
            ? (updater as (prev: unknown) => unknown)(slots[idx])
            : updater
      }
      return [slots[idx], setState]
    },
    useEffect: () => {},
    __resetMount: () => {
      slots = []
      cursor = 0
    },
    __resetCursor: () => {
      cursor = 0
    },
    __seedSlots: (overrides: Record<number, unknown>) => {
      for (const [key, value] of Object.entries(overrides)) {
        const idx = Number(key)
        ensureLength(idx)
        slots[idx] = value
      }
    },
    __getSlots: () => slots
  })
})

// Imported after the mocks above (textual order, not hoisting -- ts-jest does not hoist
// jest.mock).
import EosOverlay from '../EosOverlay'
import useLibraryState from 'frontend/state/libraryState'
import useUiState from 'frontend/state/uiState'
import { resetAllStores } from 'frontend/state/storeKit'

type HookHarness = {
  __resetMount: () => void
  __resetCursor: () => void
  __seedSlots: (overrides: Record<number, unknown>) => void
  __getSlots: () => unknown[]
}

function harness(): HookHarness {
  return jest.requireMock('react') as unknown as HookHarness
}

const INSTALLED_SLOT = 0
const VERSION_SLOT = 1
const LATEST_VERSION_SLOT = 2
const UNAVAILABLE_SLOT = 6

function mount(slotOverrides: Record<number, unknown>): ReactElement {
  const h = harness()
  h.__resetMount()
  h.__seedSlots(slotOverrides)
  return EosOverlay() as unknown as ReactElement
}

function rerender(): ReactElement {
  harness().__resetCursor()
  return EosOverlay() as unknown as ReactElement
}

function collectElements(
  node: ReactNode,
  out: ReactElement<Record<string, unknown>>[] = []
): ReactElement<Record<string, unknown>>[] {
  if (node === null || node === undefined || typeof node === 'boolean') {
    return out
  }
  if (Array.isArray(node)) {
    node.forEach((child) => collectElements(child as ReactNode, out))
    return out
  }
  if (typeof node === 'object' && 'type' in node) {
    const element = node as ReactElement<Record<string, unknown>>
    out.push(element)
    if (element.props?.children !== undefined) {
      collectElements(element.props.children as ReactNode, out)
    }
    return out
  }
  return out
}

function flattenText(node: ReactNode): string {
  if (node === null || node === undefined || typeof node === 'boolean') {
    return ''
  }
  if (typeof node === 'string' || typeof node === 'number') {
    return String(node)
  }
  if (Array.isArray(node)) {
    return node.map((child) => flattenText(child as ReactNode)).join('')
  }
  if (typeof node === 'object' && 'props' in node) {
    const element = node as ReactElement<{ children?: ReactNode }>
    return flattenText(element.props?.children)
  }
  return ''
}

// Exact match: 'Check for updates' and 'Updating...' must never satisfy a lookup for Update.
function findButton(
  tree: ReactNode,
  text: string
): ReactElement<Record<string, unknown>> | undefined {
  return collectElements(tree).find(
    (el) =>
      el.type === 'button' &&
      flattenText(el.props.children as ReactNode).trim() === text
  )
}

/** Clicks a button that raises a confirmation, then answers Yes and waits for the flow. */
async function clickAndConfirm(tree: ReactNode, text: string): Promise<void> {
  const button = defined(findButton(tree, text), `${text} button`)
  ;(button.props as unknown as { onClick: () => void }).onClick()

  const [captured] = defined(
    mockShowDialogModal.mock.calls[0],
    'confirmation dialog'
  )
  const options = captured as CapturedDialogOptions
  await defined(at(options.buttons, 0).onClick, 'affirmative onClick')()
}

async function freshInstall(): Promise<ReactElement> {
  await clickAndConfirm(mount({ [INSTALLED_SLOT]: false }), 'Install')
  return rerender()
}

describe('StoreSettings/EosOverlay: buttons after a fresh install', () => {
  afterEach(() => resetAllStores())

  beforeEach(() => {
    jest.resetAllMocks()
    ;(globalThis as unknown as { window: Record<string, unknown> }).window.api =
      {
        installEosOverlay: mockInstallEosOverlay,
        getEosOverlayStatus: mockGetEosOverlayStatus,
        updateEosOverlayInfo: mockUpdateEosOverlayInfo,
        getLatestEosOverlayVersion: mockGetLatestEosOverlayVersion,
        logError: mockLogError
      }
    useLibraryState.setState({ libraryStatus: [] })
    useUiState.setState({
      platform: 'linux',
      showDialogModal: mockShowDialogModal
    })
    mockInstallEosOverlay.mockResolvedValue(null)
    mockGetEosOverlayStatus.mockResolvedValue({
      isInstalled: true,
      version: '1.0.0'
    })
    mockUpdateEosOverlayInfo.mockResolvedValue(undefined)
    mockGetLatestEosOverlayVersion.mockResolvedValue('1.0.0')
  })

  it('(a) shows Check for updates, not Update, when the installed version is the latest', async () => {
    const tree = await freshInstall()

    expect(findButton(tree, 'Check for updates')).toBeDefined()
    expect(findButton(tree, 'Update')).toBeUndefined()
    expect(harness().__getSlots()[VERSION_SLOT]).toBe('1.0.0')
  })

  it('(b) re-reads the status after the install run and before the update check', async () => {
    await freshInstall()

    const [install] = mockInstallEosOverlay.mock.invocationCallOrder
    const [status] = mockGetEosOverlayStatus.mock.invocationCallOrder
    const [check] = mockUpdateEosOverlayInfo.mock.invocationCallOrder
    expect(status).toBeGreaterThan(defined(install, 'install call'))
    expect(status).toBeLessThan(defined(check, 'update check call'))
  })

  it('(c) still shows Update when the latest version really is newer', async () => {
    mockGetLatestEosOverlayVersion.mockResolvedValue('2.0.0')

    const tree = await freshInstall()

    expect(findButton(tree, 'Update')).toBeDefined()
    expect(findButton(tree, 'Check for updates')).toBeUndefined()
  })

  it('(d) a declined status re-read marks the panel unavailable and runs no update check', async () => {
    mockGetEosOverlayStatus.mockRejectedValue(
      new Error('sidecar channel declined')
    )

    await freshInstall()

    expect(harness().__getSlots()[UNAVAILABLE_SLOT]).toBe(true)
    expect(mockUpdateEosOverlayInfo).not.toHaveBeenCalled()
  })

  it('(e) the Update flow re-reads the version once, as before', async () => {
    mockGetEosOverlayStatus.mockResolvedValue({
      isInstalled: true,
      version: '2.0.0'
    })
    const tree = mount({
      [INSTALLED_SLOT]: true,
      [VERSION_SLOT]: '1.0.0',
      [LATEST_VERSION_SLOT]: '2.0.0'
    })

    await clickAndConfirm(tree, 'Update')

    expect(mockInstallEosOverlay).toHaveBeenCalledTimes(1)
    expect(mockGetEosOverlayStatus).toHaveBeenCalledTimes(1)
    expect(harness().__getSlots()[VERSION_SLOT]).toBe('2.0.0')
  })
})
