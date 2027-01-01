/**
 * @jest-environment jsdom
 */
import 'frontend/testUtils/jsdomNoticeEnv'
import { act, cleanup, render } from '@testing-library/react'

import NoticeStack from '../index'
import { defined } from '../../../__tests__/fixtures/indexed'

// jsdom has no layout and no ResizeObserver: both are stubbed by hand, and the
// observer callback is driven from here.
class StubResizeObserver {
  static instances: StubResizeObserver[] = []
  observed: Element[] = []
  disconnected = false

  constructor(readonly callback: () => void) {
    StubResizeObserver.instances.push(this)
  }

  observe(element: Element) {
    this.observed.push(element)
  }

  unobserve() {}

  disconnect() {
    this.disconnected = true
  }
}

const globalScope = globalThis as { ResizeObserver?: unknown }
const realResizeObserver = globalScope.ResizeObserver
const rootStyle = document.documentElement.style
const strip = () => rootStyle.getPropertyValue('--notice-strip-height')

function stubHeight(element: Element, height: () => number) {
  element.getBoundingClientRect = () => ({ height: height() }) as DOMRect
}

function mount() {
  const heights = { stack: 0, items: 0 }
  const view = render(
    <NoticeStack>
      <span className="probe" />
    </NoticeStack>
  )
  const stack = defined(
    view.container.querySelector<HTMLElement>('.noticeStack') ?? undefined
  )
  const items = defined(
    stack.querySelector<HTMLElement>(':scope > .noticeStackItems') ?? undefined
  )
  stubHeight(stack, () => heights.stack)
  stubHeight(items, () => heights.items)
  const observer = defined(StubResizeObserver.instances.at(-1))
  const resize = (stackHeight: number, itemsHeight = stackHeight) => {
    heights.stack = stackHeight
    heights.items = itemsHeight
    act(() => observer.callback())
  }
  return { view, stack, items, observer, resize }
}

describe('NoticeStack strip', () => {
  beforeEach(() => {
    StubResizeObserver.instances = []
    globalScope.ResizeObserver = StubResizeObserver
  })

  afterEach(() => {
    cleanup()
    globalScope.ResizeObserver = realResizeObserver
    rootStyle.removeProperty('--notice-strip-height')
  })

  it('observes the region and the inner element that holds the children', () => {
    const { stack, items, observer } = mount()
    expect(items.querySelector(':scope > .probe')).not.toBeNull()
    expect(observer.observed).toEqual([stack, items])
  })

  it('publishes nothing while the stack is empty', () => {
    const { resize } = mount()
    resize(0)
    expect(strip()).toBe('')
  })

  it('publishes the height plus the gap below and above, rounded up', () => {
    const { resize } = mount()
    resize(80)
    expect(strip()).toBe('calc(80px + 2 * var(--space-lg))')
    resize(0)
    resize(79.2)
    expect(strip()).toBe('calc(80px + 2 * var(--space-lg))')
  })

  it('follows the stack as it grows, and is removed when the last notice leaves', () => {
    const { resize } = mount()
    resize(80)
    resize(160)
    expect(strip()).toBe('calc(160px + 2 * var(--space-lg))')
    resize(0)
    expect(strip()).toBe('')
  })

  it('removes the property and disconnects when unmounted while up', () => {
    const { resize, view, observer } = mount()
    resize(80)
    view.unmount()
    expect(strip()).toBe('')
    expect(observer.disconnected).toBe(true)
  })

  it('marks the stack as capped only while the content is taller than it', () => {
    const { resize, stack } = mount()
    resize(300, 520)
    expect(stack.classList.contains('noticeStack--capped')).toBe(true)
    resize(300, 300)
    expect(stack.classList.contains('noticeStack--capped')).toBe(false)
  })

  it('without ResizeObserver it renders its children and publishes nothing', () => {
    delete globalScope.ResizeObserver
    const view = render(
      <NoticeStack>
        <span className="probe" />
      </NoticeStack>
    )
    expect(view.container.querySelector('.noticeStack .probe')).not.toBeNull()
    expect(strip()).toBe('')
    view.unmount()
    expect(strip()).toBe('')
  })
})
