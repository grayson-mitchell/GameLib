/**
 * Unit tests for CachedImage's ordered fallback chain (quick task 260710-mkw).
 *
 * No jsdom / react-test-renderer / DOM environment is installed in this jest
 * project (see src/frontend/jest.config.js — testEnvironment is 'node'). So we
 * cannot mount into a real DOM or fire native `error` events on an <img>.
 * Instead we follow the established project pattern (HumbleKeysWaiting /
 * HumbleOriginInfo): mock 'react' at the module level with a slot-based
 * useState and a dependency-aware useEffect, invoke the function component
 * directly, and inspect the returned React-element object graph. Errors are
 * simulated by invoking the returned <img> element's own `onError` handler and
 * re-rendering — exactly the state transition a real load failure triggers.
 */
import type { ReactElement } from 'react'
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

// Dependency-aware useEffect is required here: CachedImage's src-keyed effect
// resets the fallback chain, so a naive "run every render" effect mock would
// wipe the chain progression we are trying to assert. This mock only re-runs an
// effect when its dependency array changes (Object.is per element), matching
// React's real dependency semantics closely enough for these transitions.
jest.mock('react', () => {
  const actualReact = jest.requireActual<typeof import('react')>('react')
  let stateSlots: unknown[] = []
  let stateCursor = 0
  let effectDeps: (unknown[] | undefined)[] = []
  let effectCursor = 0

  return {
    ...actualReact,
    useState: (initial: unknown) => {
      const idx = stateCursor++
      if (idx >= stateSlots.length) {
        stateSlots[idx] =
          typeof initial === 'function' ? (initial as () => unknown)() : initial
      }
      const setState = (updater: unknown) => {
        stateSlots[idx] =
          typeof updater === 'function'
            ? (updater as (prev: unknown) => unknown)(stateSlots[idx])
            : updater
      }
      return [stateSlots[idx], setState]
    },
    useEffect: (effect: () => void | (() => void), deps?: unknown[]) => {
      const idx = effectCursor++
      const prev = effectDeps[idx]
      const changed =
        prev === undefined ||
        deps === undefined ||
        deps.length !== prev.length ||
        deps.some((d, i) => !Object.is(d, prev[i]))
      if (changed) {
        effectDeps[idx] = deps
        effect()
      }
    },
    __begin: () => {
      stateCursor = 0
      effectCursor = 0
    },
    __reset: () => {
      stateSlots = []
      stateCursor = 0
      effectDeps = []
      effectCursor = 0
    }
  }
})

// Imported after the mock above (this project's ts-jest setup does not hoist
// jest.mock like babel-jest — textual order matters).
import CachedImage from '../index'

type Harness = { __begin: () => void; __reset: () => void }
function harness(): Harness {
  return jest.requireMock('react') as unknown as Harness
}

type ImgElement = ReactElement<{
  src?: string
  className?: string
  onError: (e: unknown) => void
  onLoad: (e: unknown) => void
}>

type RenderProps = {
  src: string
  fallback?: string | string[]
  alt?: string
  offlineCache?: boolean
}

function mount(props: RenderProps): ImgElement {
  harness().__reset()
  harness().__begin()
  return CachedImage(props as never) as unknown as ImgElement
}

function rerender(props: RenderProps): ImgElement {
  harness().__begin()
  return CachedImage(props as never) as unknown as ImgElement
}

function fireError(el: ImgElement): void {
  el.props.onError({})
}

describe('CachedImage fallback chain', () => {
  it('renders the primary src and never touches fallbacks when it loads', () => {
    const el = mount({
      src: 'primary.jpg',
      fallback: ['header.jpg', 'missing.svg']
    })
    expect(el.props.src).toBe('primary.jpg')
  })

  it('single-string fallback: primary -> fallback then stops (backward compatible)', () => {
    const props: RenderProps = { src: 'primary.jpg', fallback: 'fallback.svg' }
    const first = mount(props)
    expect(first.props.src).toBe('primary.jpg')

    fireError(first)
    const second = rerender(props)
    expect(second.props.src).toBe('fallback.svg')

    // Bounded: another error cannot advance past the last (only) fallback.
    fireError(second)
    expect(rerender(props).props.src).toBe('fallback.svg')
  })

  it('advances src -> fallback[0] -> fallback[1] in order for a string[] fallback', () => {
    const props: RenderProps = {
      src: 'portrait.jpg',
      fallback: ['header.jpg', 'missing.svg']
    }
    const first = mount(props)
    expect(first.props.src).toBe('portrait.jpg')

    fireError(first)
    const second = rerender(props)
    expect(second.props.src).toBe('header.jpg')

    fireError(second)
    const third = rerender(props)
    expect(third.props.src).toBe('missing.svg')

    // Bounded chain: cannot loop or advance past the last entry (T-quick-02).
    fireError(third)
    expect(rerender(props).props.src).toBe('missing.svg')
  })

  it('resets the chain back to the primary src when props.src changes', () => {
    const propsA: RenderProps = { src: 'a.jpg', fallback: ['b.svg'] }
    const first = mount(propsA)
    fireError(first)
    expect(rerender(propsA).props.src).toBe('b.svg')

    // props.src changes -> the src-keyed effect resets the index to primary.
    const propsC: RenderProps = { src: 'c.jpg', fallback: ['b.svg'] }
    rerender(propsC) // effect fires this render (resets slot for the next read)
    expect(rerender(propsC).props.src).toBe('c.jpg')
  })

  it('marks the img with usingFallback only while a fallback source is shown', () => {
    const props: RenderProps = { src: 'a.jpg', fallback: ['missing.svg'] }
    const first = mount(props)
    expect(first.props.className).not.toContain('usingFallback')

    fireError(first)
    expect(rerender(props).props.className).toContain('usingFallback')

    // A new primary src resets the chain, so the marker must clear too.
    const propsC: RenderProps = { src: 'c.jpg', fallback: ['missing.svg'] }
    rerender(propsC) // effect fires this render (resets slot for the next read)
    expect(rerender(propsC).props.className).not.toContain('usingFallback')
  })
})

describe('CachedImage http sources', () => {
  it('renders an http primary as given and advances straight to fallback[0] on the first error', () => {
    const props: RenderProps = {
      src: 'http://cdn/portrait.jpg',
      fallback: ['http://cdn/header.jpg', 'missing.svg']
    }
    const first = mount(props)
    expect(first.props.src).toBe('http://cdn/portrait.jpg')

    fireError(first)
    const fb0 = rerender(props)
    expect(fb0.props.src).toBe('http://cdn/header.jpg')
  })

  it('advances to fallback[1] and stays on the last entry under repeated errors', () => {
    const props: RenderProps = {
      src: 'http://cdn/portrait.jpg',
      fallback: ['http://cdn/header.jpg', 'missing.svg']
    }
    const first = mount(props)
    fireError(first)
    const fb0 = rerender(props)
    expect(fb0.props.src).toBe('http://cdn/header.jpg')

    fireError(fb0)
    const fb1 = rerender(props)
    expect(fb1.props.src).toBe('missing.svg')

    // Bounded: cannot advance past the last entry.
    fireError(fb1)
    expect(rerender(props).props.src).toBe('missing.svg')
  })

  it('renders a non-http source as written', () => {
    const el = mount({ src: 'bundled-asset.svg' })
    expect(el.props.src).toBe('bundled-asset.svg')
  })
})

describe('CachedImage offlineCache (quick 261204-pn0)', () => {
  // The real @tauri-apps/api/core convertFileSrc reads window.__TAURI_INTERNALS__.convertFileSrc,
  // so a stub there stands in for the Tauri shell with no jest.mock.
  type WindowHost = { window?: unknown }
  let calls: [string, string][] = []

  beforeEach(() => {
    calls = []
    ;(globalThis as WindowHost).window = {
      __TAURI_INTERNALS__: {
        convertFileSrc: (path: string, protocol: string) => {
          calls.push([path, protocol])
          return `converted:${protocol}:${path}`
        }
      }
    }
  })

  afterEach(() => {
    delete (globalThis as WindowHost).window
  })

  it('routes an https primary through the gamelib-art scheme', () => {
    const el = mount({
      src: 'https://cdn.example/a.jpg?h=400&w=300',
      offlineCache: true
    })
    expect(el.props.src).toBe(
      'converted:gamelib-art:https://cdn.example/a.jpg?h=400&w=300'
    )
    expect(calls).toEqual([
      ['https://cdn.example/a.jpg?h=400&w=300', 'gamelib-art']
    ])
  })

  it('routes an https fallback the same way and renders the bundled entry as given', () => {
    const props: RenderProps = {
      src: 'https://cdn.example/portrait.jpg',
      fallback: ['https://cdn.example/header.jpg', 'missing.svg'],
      offlineCache: true
    }
    const first = mount(props)
    fireError(first)
    const fb0 = rerender(props)
    expect(fb0.props.src).toBe(
      'converted:gamelib-art:https://cdn.example/header.jpg'
    )
    fireError(fb0)
    expect(rerender(props).props.src).toBe('missing.svg')
  })

  it('renders an https source as given without offlineCache', () => {
    const el = mount({ src: 'https://cdn.example/a.jpg' })
    expect(el.props.src).toBe('https://cdn.example/a.jpg')
    expect(calls).toEqual([])
  })

  it('renders an https source as given outside Tauri (no window)', () => {
    delete (globalThis as WindowHost).window
    const el = mount({ src: 'https://cdn.example/a.jpg', offlineCache: true })
    expect(el.props.src).toBe('https://cdn.example/a.jpg')
  })

  it('keeps offlineCache off the rendered <img>', () => {
    const el = mount({ src: 'https://cdn.example/a.jpg', offlineCache: true })
    expect('offlineCache' in el.props).toBe(false)
  })
})

describe('CachedImage source guard — no preload transport import', () => {
  it('imports nothing from the preload transport', () => {
    const rawSource = readFileSync(join(__dirname, '..', 'index.tsx'), 'utf-8')
    const stripped = stripSourceComments(rawSource)

    expect(stripped).not.toMatch(/tauriTransport/)
    // Positive control: an empty or mis-read source cannot pass the check above.
    expect(stripped).toMatch(/fallbackIndex/)
  })
})
