/**
 * Behavioural unit spec for `cardVisibility.ts` (quick task 260924-swb).
 *
 * This module is the fix for the one-shot `visible-cards` broadcast handshake
 * documented in
 * `.planning/todos/pending/2026-09-23-library-card-art-never-recovers-from-a-missed-visible-cards-event.md`:
 * a card that missed its one chance at the old broadcast was blank FOREVER.
 * `observeCardVisibility` instead lets each card observe its OWN node behind
 * one shared singleton `IntersectionObserver`, so a card that mounts late (or
 * remounts) still gets announced.
 *
 * What this file DOES prove: every behaviour of the pure `cardVisibility.ts`
 * module below, using a hand-rolled fake `IntersectionObserver` (there is no
 * jsdom in this project -- see `src/frontend/jest.config.js`'s header
 * comment -- so no REAL browser `IntersectionObserver` exists here either).
 *
 * What this file does NOT and CANNOT prove: that `GameCard` actually renders
 * its artwork on a real page. No component is mounted anywhere in this file --
 * `GameCard/index.tsx` imports `./index.css`, which has no jest transformer,
 * so it cannot even be `require()`d here. Task 2's wiring into `GameCard` and
 * `GamesList` is covered ONLY by comment-stripped source gates (the second
 * `describe` block below, appended by Task 2), which prove the wiring is
 * TEXTUALLY present -- not that it runs, not that art loads. That proof is
 * owed to a live run on the operator's machine, the same way the defect was
 * originally reproduced.
 *
 * Module-singleton isolation: `cardVisibility.ts` memoises its
 * `IntersectionObserver` in module scope by design (that singleton is one of
 * the behaviours under test). Each test therefore loads a FRESH copy of the
 * module via `jest.isolateModules`, so no test can see another test's
 * singleton -- state leaking between tests here would make the suite lie
 * about the very thing (`calls === 1`) it exists to prove.
 */

import { readFileSync } from 'fs'
import { join } from 'path'
import { at } from '../../../../__tests__/fixtures/indexed'
import {
  stripSourceComments,
  stripTrailingLineComment
} from 'common/testUtils/stripSourceComments'

type Entry = { target: Element; intersectionRatio: number }

class FakeIntersectionObserver {
  static calls = 0
  static instances: FakeIntersectionObserver[] = []

  callback: (entries: Entry[], observer: FakeIntersectionObserver) => void
  options: unknown
  observed: Element[] = []
  unobserved: Element[] = []
  disconnected = false

  constructor(
    callback: (entries: Entry[], observer: FakeIntersectionObserver) => void,
    options?: unknown
  ) {
    this.callback = callback
    this.options = options
    FakeIntersectionObserver.calls++
    FakeIntersectionObserver.instances.push(this)
  }

  observe(node: Element) {
    this.observed.push(node)
  }

  unobserve(node: Element) {
    this.unobserved.push(node)
  }

  disconnect() {
    this.disconnected = true
  }

  trigger(entries: Entry[]) {
    this.callback(entries, this)
  }
}

function loadModule(): typeof import('../cardVisibility') {
  let mod!: typeof import('../cardVisibility')
  jest.isolateModules(() => {
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    mod = require('../cardVisibility')
  })
  return mod
}

describe('observeCardVisibility', () => {
  beforeEach(() => {
    FakeIntersectionObserver.calls = 0
    FakeIntersectionObserver.instances = []
    ;(
      globalThis as unknown as { IntersectionObserver: unknown }
    ).IntersectionObserver = FakeIntersectionObserver
  })

  it('creates the observer with EXACTLY rootMargin 1500px and threshold 0 -- the values current preload behaviour is tuned to', () => {
    const { observeCardVisibility } = loadModule()
    observeCardVisibility({} as Element, () => {})

    expect(FakeIntersectionObserver.calls).toBe(1)
    expect(at(FakeIntersectionObserver.instances, 0).options).toEqual({
      rootMargin: '1500px',
      threshold: 0
    })
  })

  it('observing two different nodes creates only ONE IntersectionObserver -- the singleton property', () => {
    const { observeCardVisibility } = loadModule()
    observeCardVisibility({} as Element, () => {})
    observeCardVisibility({} as Element, () => {})

    expect(FakeIntersectionObserver.calls).toBe(1)
  })

  it('calls observe with the node passed in', () => {
    const { observeCardVisibility } = loadModule()
    const node = {} as Element
    observeCardVisibility(node, () => {})

    expect(at(FakeIntersectionObserver.instances, 0).observed).toContain(node)
  })

  it('an entry with intersectionRatio > 0 fires that node onVisible exactly once AND unobserves it', () => {
    const { observeCardVisibility } = loadModule()
    const node = {} as Element
    const onVisible = jest.fn()
    observeCardVisibility(node, onVisible)
    const instance = at(FakeIntersectionObserver.instances, 0)

    instance.trigger([{ target: node, intersectionRatio: 1 }])

    expect(onVisible).toHaveBeenCalledTimes(1)
    expect(instance.unobserved).toContain(node)
  })

  it('an entry with intersectionRatio === 0 fires nothing and does not unobserve', () => {
    const { observeCardVisibility } = loadModule()
    const node = {} as Element
    const onVisible = jest.fn()
    observeCardVisibility(node, onVisible)
    const instance = at(FakeIntersectionObserver.instances, 0)

    instance.trigger([{ target: node, intersectionRatio: 0 }])

    expect(onVisible).not.toHaveBeenCalled()
    expect(instance.unobserved).not.toContain(node)
  })

  it('an intersecting entry for node A does NOT fire node B callback', () => {
    const { observeCardVisibility } = loadModule()
    const nodeA = {} as Element
    const nodeB = {} as Element
    const onVisibleA = jest.fn()
    const onVisibleB = jest.fn()
    observeCardVisibility(nodeA, onVisibleA)
    observeCardVisibility(nodeB, onVisibleB)
    const instance = at(FakeIntersectionObserver.instances, 0)

    instance.trigger([{ target: nodeA, intersectionRatio: 1 }])

    expect(onVisibleA).toHaveBeenCalledTimes(1)
    expect(onVisibleB).not.toHaveBeenCalled()
  })

  it('calling the returned unsubscribe BEFORE intersection calls unobserve, and a subsequent intersection fires nothing', () => {
    const { observeCardVisibility } = loadModule()
    const node = {} as Element
    const onVisible = jest.fn()
    const unsubscribe = observeCardVisibility(node, onVisible)
    const instance = at(FakeIntersectionObserver.instances, 0)

    unsubscribe()
    expect(instance.unobserved).toContain(node)

    instance.trigger([{ target: node, intersectionRatio: 1 }])
    expect(onVisible).not.toHaveBeenCalled()
  })

  it('after a node has been announced, driving the callback a second time for the same node does not fire again', () => {
    const { observeCardVisibility } = loadModule()
    const node = {} as Element
    const onVisible = jest.fn()
    observeCardVisibility(node, onVisible)
    const instance = at(FakeIntersectionObserver.instances, 0)

    instance.trigger([{ target: node, intersectionRatio: 1 }])
    instance.trigger([{ target: node, intersectionRatio: 1 }])

    expect(onVisible).toHaveBeenCalledTimes(1)
  })
})

describe('observeCardVisibility fallback -- no IntersectionObserver available', () => {
  it('fails OPEN: calls onVisible synchronously and returns a no-op unsubscribe, so a card that cannot be observed shows its art rather than staying blank forever', () => {
    delete (globalThis as unknown as { IntersectionObserver?: unknown })
      .IntersectionObserver

    const { observeCardVisibility } = loadModule()
    const onVisible = jest.fn()
    const unsubscribe = observeCardVisibility({} as Element, onVisible)

    expect(onVisible).toHaveBeenCalledTimes(1)
    expect(() => unsubscribe()).not.toThrow()
  })
})

/**
 * Source gates for the three files rewired by Task 2 to consume
 * `cardVisibility.ts` and delete the old `visible-cards` broadcast. None of
 * `GameCard/index.tsx`, `GamesList/index.tsx` can be `require()`d here --
 * both pull in colocated CSS and the full the app stores import graph, and
 * there is no jsdom in this project (see the file header above). These gates
 * prove the wiring is TEXTUALLY present and the broadcast machinery is
 * TEXTUALLY gone -- not that either runs. That proof is owed to a live run.
 *
 * Every assertion below runs against COMMENT-STRIPPED text. Per CLAUDE.md's
 * grep-gate hygiene rule, a gate that counts comment lines is
 * self-invalidating -- and this test file's OWN header comments mention
 * `visible-cards` by name (to document what was removed), so an unstripped
 * gate over this file's neighbours would risk false signal if any of them
 * ever quoted this file back.
 */
const GAME_CARD_PATH = join(__dirname, '..', 'index.tsx')
const GAMES_LIST_PATH = join(__dirname, '..', '..', 'GamesList', 'index.tsx')
const FRONTEND_TYPES_PATH = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  'types.ts'
)

function readGated(path: string): string {
  return stripSourceComments(readFileSync(path, 'utf8'))
    .split('\n')
    .map(stripTrailingLineComment)
    .join('\n')
}

describe('GameCard/index.tsx source gate -- self-observation, broadcast removed', () => {
  const source = readGated(GAME_CARD_PATH)

  it('observes its own node through observeCardVisibility, via a setNode ref', () => {
    expect(source).toContain('observeCardVisibility')
    expect(source).toContain('setNode')
    expect(source).toContain('ref={setNode}')
  })

  it('no longer references the visible-cards broadcast or a window listener', () => {
    expect(source).not.toContain('visible-cards')
    expect(source).not.toContain('addEventListener')
  })

  it('SANITY: both gates fire against the old mechanism they replaced', () => {
    const knownBad = gateSourceText(`
      useEffect(() => {
        const callback = (e: CustomEvent<{ appNames: string[] }>) => {
          if (e.detail.appNames.includes(gameInfoFromProps.app_name)) {
            setVisible(true)
          }
        }
        window.addEventListener('visible-cards', callback)
        return () => {
          window.removeEventListener('visible-cards', callback)
        }
      }, [])
    `)

    expect(knownBad).not.toContain('observeCardVisibility')
    expect(knownBad).toContain('visible-cards')
    expect(knownBad).toContain('addEventListener')
  })
})

describe('GamesList/index.tsx source gate -- sweep deleted, focus effect intact', () => {
  const source = readGated(GAMES_LIST_PATH)

  it('the IntersectionObserver sweep, broadcast, and data-invisible selector are all gone', () => {
    expect(source).not.toContain('IntersectionObserver')
    expect(source).not.toContain('visible-cards')
    expect(source).not.toContain('dispatchEvent')
    expect(source).not.toContain('data-invisible')
  })

  it('the UNRELATED activeController/scrollCardIntoView focus effect is untouched -- a negative-only gate would stay green even if this was deleted by mistake', () => {
    expect(source).toContain('scrollCardIntoView')
    expect(source).toContain('activeController')
  })

  it('SANITY: the negative gate fires against the old sweep it replaced', () => {
    const knownBad = gateSourceText(`
      useEffect(() => {
        const observer = new IntersectionObserver(callback, options)
        document.querySelectorAll('[data-invisible]').forEach((card) => {
          observer.observe(card)
        })
        window.dispatchEvent(new CustomEvent('visible-cards', { detail: {} }))
        return () => observer.disconnect()
      }, [library])
    `)

    expect(knownBad).toContain('IntersectionObserver')
    expect(knownBad).toContain('visible-cards')
    expect(knownBad).toContain('dispatchEvent')
    expect(knownBad).toContain('data-invisible')
  })
})

describe('frontend/types.ts source gate -- WindowEventMap entry removed', () => {
  const source = readGated(FRONTEND_TYPES_PATH)

  it('no longer declares the visible-cards CustomEvent', () => {
    expect(source).not.toContain('visible-cards')
  })

  it('the UNRELATED controller-changed entry survives -- proves the right line was removed, not the whole map', () => {
    expect(source).toContain('controller-changed')
  })

  it('SANITY: the negative gate fires against the declaration it replaced', () => {
    const knownBad = gateSourceText(
      "interface WindowEventMap {\n  'visible-cards': CustomEvent<{ appNames: string[] }>\n}"
    )

    expect(knownBad).toContain('visible-cards')
  })
})

// Phase 100 deleted the game page's ⋮ menu, and with it tileMenuParity.test.ts (the
// premise, ⋮ parity with this menu, is gone). The card's right-click menu is
// deliberately UNCHANGED by the phase (D-07), and Categories stays reachable from
// it (D-08), so its item set is pinned here on the card's own side.
describe('GameCard/index.tsx source gate -- right-click menu unchanged by Phase 100 (D-07, D-08)', () => {
  const EXPECTED_ITEM_COUNT = 18 // measured at f6dd52154

  function itemsSlice(source: string): string {
    const start = source.indexOf('const items: Item[] = [')
    const end = source.indexOf('const wrapperClasses', start)
    if (start === -1 || end === -1) {
      throw new Error('GameCard items array markers not found')
    }
    return source.slice(start, end)
  }

  const onclickCount = (slice: string): number =>
    (slice.match(/onclick:/g) ?? []).length

  const slice = itemsSlice(readGated(GAME_CARD_PATH))

  it(`the items array still holds exactly ${EXPECTED_ITEM_COUNT} entries`, () => {
    expect(onclickCount(slice)).toBe(EXPECTED_ITEM_COUNT)
  })

  it.each([
    [
      'Logs (opens the per-game settings on the Logs tab)',
      'openGameLogsModal(gameInfo)'
    ],
    [
      'Categories (D-08: the per-game Categories modal)',
      'openGameCategoriesModal(gameInfo)'
    ],
    ['Settings', 'openGameSettingsModal(gameInfo)'],
    ['Hide', 'hiddenGames.add(appName, title)'],
    ['Unhide', 'hiddenGames.remove(appName)'],
    ['Favourite', 'favouriteGames.add(appName, title)'],
    ['Unfavourite', 'favouriteGames.remove(appName)'],
    ['Edit', 'handleEdit'],
    ['Uninstall', 'setShowUninstallModal(true)'],
    ['Remove from recent', 'window.api.removeRecentGame(appName)']
  ])('keeps the %s item', (_label, needle) => {
    expect(slice).toContain(needle)
  })

  it('SANITY: the count check fails on a copy with one item removed', () => {
    const lines = slice.split('\n')
    const at1 = lines.findIndex((line) => line.includes('onclick:'))
    expect(at1).toBeGreaterThan(-1)
    const mutated = [...lines.slice(0, at1), ...lines.slice(at1 + 1)].join('\n')
    expect(onclickCount(mutated)).toBe(EXPECTED_ITEM_COUNT - 1)
    expect(onclickCount(mutated)).not.toBe(EXPECTED_ITEM_COUNT)
  })
})

function gateSourceText(source: string): string {
  return stripSourceComments(source)
    .split('\n')
    .map(stripTrailingLineComment)
    .join('\n')
}
