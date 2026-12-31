/**
 * quick 261230-l5r: `parseSteamInstalls` takes a `getSteamInstallCopies` reply
 * whole or not at all. The button, the confirmation and the sweep are built on
 * what it answers.
 */
import type { SteamInstallCopy } from 'common/types/steam'
import { parseSteamInstalls, removeAllFailed } from '../steamInstalls'

const native: SteamInstallCopy = {
  source: 'native',
  installPath: '/Users/u/Library/Application Support/Steam/steamapps/common/G',
  bottle: null,
  bottleContents: null,
  folderShared: false,
  steamAsks: true
}
const bottle: SteamInstallCopy = {
  source: 'bottle',
  installPath: '/Users/u/Bottles/GameLibSteam/steamapps/common/G',
  bottle: null,
  bottleContents: null,
  folderShared: true,
  steamAsks: false
}
const bridge: SteamInstallCopy = {
  source: 'bridge',
  installPath: '/Users/u/Bottles/GameLibSteamBridge-70/steamapps/common/G',
  bottle: 'GameLibSteamBridge-70',
  bottleContents: { found: ['drive_c/Games'], complete: true },
  folderShared: false,
  steamAsks: false
}

describe('parseSteamInstalls', () => {
  it('passes a good reply', () => {
    expect(parseSteamInstalls({ copies: [native, bottle, bridge] })).toEqual([
      native,
      bottle,
      bridge
    ])
    expect(parseSteamInstalls({ copies: [] })).toEqual([])
  })

  it('keeps only the known members', () => {
    expect(
      parseSteamInstalls({ copies: [{ ...native, extra: 'no' }] })
    ).toStrictEqual([native])
  })

  it.each([
    ['source'],
    ['installPath'],
    ['bottle'],
    ['bottleContents'],
    ['folderShared'],
    ['steamAsks']
  ] as const)('answers nothing when %s is missing', (member) => {
    const broken: Record<string, unknown> = { ...bridge }
    delete broken[member]
    expect(parseSteamInstalls({ copies: [native, broken] })).toEqual([])
  })

  it.each([
    ['an unknown source', [native, { ...bridge, source: 'cloud' }]],
    ['an empty path', [native, { ...bridge, installPath: '' }]],
    ['an empty bottle name', [native, { ...bridge, bottle: '' }]],
    ['a flag that is not a boolean', [{ ...native, steamAsks: 'true' }]],
    ['a source twice', [native, native]],
    ['more than three entries', [native, bottle, bridge, native]],
    ['an entry that is not an object', [native, null]],
    ['copies that are not an array', { 0: native }],
    ['a bottle with no report', [native, { ...bridge, bottleContents: null }]],
    [
      'a report that cannot be read whole',
      [native, { ...bridge, bottleContents: { found: [7], complete: true } }]
    ],
    [
      'a report without a bottle',
      [{ ...native, bottleContents: { found: [], complete: true } }]
    ]
  ])('answers nothing for %s', (_name, copies) => {
    expect(parseSteamInstalls({ copies })).toEqual([])
  })

  it.each([[null], [undefined], ['copies'], [[native]], [{}]])(
    'answers nothing for the reply %p',
    (reply) => {
      expect(parseSteamInstalls(reply)).toEqual([])
    }
  )
})

describe('removeAllFailed', () => {
  const tally = { removed: 0, refused: 0 }

  it.each([['busy'], ['game running'], ['running check failed']])(
    'shows no failure line for %s, which a notice already said',
    (error) => {
      expect(removeAllFailed({ ...tally, error })).toBe(false)
    }
  )

  it.each([['sweep failed'], ['invalid appId'], ['a word nobody knows']])(
    'shows the failure line for %s',
    (error) => {
      expect(removeAllFailed({ ...tally, error })).toBe(true)
    }
  )

  // A bottle that stayed is said in a notice, and Retry cannot reach it.
  it('shows no failure line when a left bottle is the only thing refused', () => {
    const left = { removed: 1, refused: 1, bottleLeft: true as const }
    expect(removeAllFailed(left)).toBe(false)
    expect(removeAllFailed({ ...left, refused: 2 })).toBe(true)
    expect(removeAllFailed({ ...left, error: 'sweep failed' })).toBe(true)
  })

  it('fails when something listed is still there, and not for a clean answer', () => {
    expect(removeAllFailed({ removed: 1, refused: 1 })).toBe(true)
    expect(removeAllFailed({ removed: 2, refused: 0 })).toBe(false)
    const handed = { ...tally, removed: 1, handedToSteam: true }
    expect(removeAllFailed(handed)).toBe(false)
  })
})
