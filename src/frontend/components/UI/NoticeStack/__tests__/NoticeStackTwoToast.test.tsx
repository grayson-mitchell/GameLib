/**
 * @jest-environment jsdom
 */
/**
 * jsdom integration half of the live gate on todo
 * 2026-11-05-humble-expiry-toast-overlaps-steam-notice-stack.
 * Quick 261212-9us removed the Humble toast, so the pair is now the Steam
 * notice plus the read-only stores notice.
 *
 * jsdom has no layout engine and runs no CSS animations, so this cannot prove
 * visual non-overlap, the glide of the survivor, or fade-only under Reduce
 * Motion. Those stay the human live check (`__gamelibNotices.both()` in
 * `pnpm tauri:dev`).
 *
 * The src/frontend/jest.config.js claim that jsdom is not installed is stale
 * (jest-environment-jsdom@29.7.0 since 9d827905b).
 */
import 'frontend/testUtils/jsdomNoticeEnv'

// No module is mocked: styles resolve through the jest css mapper, and i18n
// and routing are real.
import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { MemoryRouter } from 'react-router-dom'
import { act, cleanup, fireEvent, render } from '@testing-library/react'
import { AppNoticeStack } from '../index'
import {
  StoreEmbedSuppressionProvider,
  useStoreEmbedSuppressed
} from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import { resetAllStores } from 'frontend/state/storeKit'
import {
  handleSteamRequestNoticeSignal,
  useSteamRequestNotice
} from 'frontend/state/SteamRequestNotice'
import {
  handleReadOnlyStoresNoticeSignal,
  useReadOnlyStoresNotice
} from 'frontend/state/ReadOnlyStoresNotice'
import { PHASE_FALLBACK_MS } from '../noticeSlot'
import type { IpcRendererEvent } from 'common/types/hostTypes'

void i18next.use(initReactI18next).init({
  lng: 'en',
  resources: {},
  initImmediate: false
})

beforeEach(() => {
  jest.useFakeTimers()
})

afterEach(() => {
  cleanup()
  resetAllStores()
  useSteamRequestNotice.setState({ latest: null })
  // resetAllStores does not reach the read-only store.
  useReadOnlyStoresNotice.setState({
    entries: [],
    visible: false,
    dismissed: false
  })
  jest.useRealTimers()
})

const pushSteam = (seq: number): void => {
  act(() => {
    handleSteamRequestNoticeSignal({} as IpcRendererEvent, {
      appId: '220',
      title: 'Half-Life 2',
      kind: 'install-not-started',
      seq
    })
  })
}

const pushReadOnly = (): void => {
  act(() => {
    handleReadOnlyStoresNoticeSignal({} as IpcRendererEvent, {
      entries: [{ area: 'settings', reason: 'newer' }]
    })
  })
}

const slots = (container: HTMLElement): HTMLElement[] =>
  Array.from(
    container.querySelectorAll(
      '.noticeStack > .noticeStackItems > .noticeStackSlot'
    )
  )

// What the store page's host reads, under the same provider as the notices.
function SuppressedProbe() {
  return <output>{String(useStoreEmbedSuppressed())}</output>
}

const mountBoth = () => {
  const { container } = render(
    <MemoryRouter>
      <StoreEmbedSuppressionProvider>
        <AppNoticeStack />
        <SuppressedProbe />
      </StoreEmbedSuppressionProvider>
    </MemoryRouter>
  )
  pushSteam(1)
  pushReadOnly()
  const [steamSlot, readOnlySlot] = slots(container) as [
    HTMLElement,
    HTMLElement
  ]
  const steamToast = steamSlot.querySelector('.steamEngineLaunchNotice')
  const readOnlyToast = readOnlySlot.querySelector('.readOnlyStoresNotice')
  return {
    container,
    steamSlot,
    readOnlySlot,
    steamToast: steamToast as HTMLElement,
    readOnlyToast: readOnlyToast as HTMLElement
  }
}

describe('AppNoticeStack with the Steam notice and the read-only stores notice together', () => {
  it('does not hide the store page while both are up', () => {
    const { container } = mountBoth()
    expect(container.querySelector('output')?.textContent).toBe('false')
  })

  it('renders one region with Steam before read-only stores, both in phase in', () => {
    const { container, steamSlot, readOnlySlot, steamToast, readOnlyToast } =
      mountBoth()
    expect(container.querySelectorAll('.noticeStack')).toHaveLength(1)
    expect(slots(container)).toHaveLength(2)
    expect(steamToast).not.toBeNull()
    expect(readOnlyToast).not.toBeNull()
    expect(steamSlot.contains(steamToast)).toBe(true)
    expect(readOnlySlot.contains(readOnlyToast)).toBe(true)
    expect(steamToast.classList.contains('noticeStackToast--leaving')).toBe(
      false
    )
    expect(readOnlyToast.classList.contains('noticeStackToast--leaving')).toBe(
      false
    )
  })

  it('Steam dismissed first via real animationend events leaves the read-only notice untouched', () => {
    const { container, steamSlot, readOnlySlot, steamToast, readOnlyToast } =
      mountBoth()
    const dismiss = container.querySelector(
      '.steamEngineLaunchNoticeDismiss'
    ) as HTMLElement
    fireEvent.click(dismiss)
    expect(steamToast.classList.contains('noticeStackToast--leaving')).toBe(
      true
    )
    fireEvent.animationEnd(steamToast, { animationName: 'noticeStackToastOut' })
    expect(steamSlot.classList.contains('noticeStackSlot--collapsing')).toBe(
      true
    )
    expect(slots(container)[1]).toBe(readOnlySlot)
    fireEvent.animationEnd(steamSlot, { animationName: 'noticeStackSlotClose' })
    const remaining = slots(container)
    expect(remaining).toHaveLength(1)
    expect(remaining[0]).toBe(readOnlySlot)
    expect(readOnlyToast.classList.contains('noticeStackToast--leaving')).toBe(
      false
    )
  })

  it('Read-only dismissed first via the fallback timers leaves Steam untouched', () => {
    const { container, steamSlot, readOnlySlot, steamToast, readOnlyToast } =
      mountBoth()
    fireEvent.click(
      container.querySelector('.readOnlyStoresNoticeDismiss') as HTMLElement
    )
    expect(readOnlyToast.classList.contains('noticeStackToast--leaving')).toBe(
      true
    )
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS)
    })
    expect(readOnlySlot.classList.contains('noticeStackSlot--collapsing')).toBe(
      true
    )
    expect(slots(container)[0]).toBe(steamSlot)
    act(() => {
      jest.advanceTimersByTime(PHASE_FALLBACK_MS)
    })
    const remaining = slots(container)
    expect(remaining).toHaveLength(1)
    expect(remaining[0]).toBe(steamSlot)
    expect(steamToast.classList.contains('noticeStackToast--leaving')).toBe(
      false
    )
  })
})
