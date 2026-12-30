/**
 * quick 261230-l5r: `parseSteamInstalls` takes a `getSteamInstallCopies` reply
 * whole or not at all. The button, the confirmation and the sweep are built on
 * what it answers.
 */
import type { SteamInstallCopy } from 'common/types/steam'
import { parseSteamInstalls } from '../steamInstalls'

const native: SteamInstallCopy = {
  source: 'native',
  installPath: '/Users/u/Library/Application Support/Steam/steamapps/common/G',
  bottle: null,
  folderShared: false,
  steamAsks: true
}
const bottle: SteamInstallCopy = {
  source: 'bottle',
  installPath: '/Users/u/Bottles/GameLibSteam/steamapps/common/G',
  bottle: null,
  folderShared: true,
  steamAsks: false
}
const bridge: SteamInstallCopy = {
  source: 'bridge',
  installPath: '/Users/u/Bottles/GameLibSteamBridge-70/steamapps/common/G',
  bottle: 'GameLibSteamBridge-70',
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
    ['copies that are not an array', { 0: native }]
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
