import { mkdtempSync, rmSync, writeFileSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'

const mockDir = mkdtempSync(join(tmpdir(), 'gamelib-overlay-cfg-'))
const deps = { paths: { gamesConfigPath: mockDir } }

import {
  parseOverlayOverride,
  readStoredOverlayOverride
} from '../bottleGameSettings'

afterAll(() => rmSync(mockDir, { recursive: true, force: true }))

describe('parseOverlayOverride', () => {
  test.each([
    ['on', 'on'],
    ['off', 'off'],
    ['automatic', 'automatic'],
    [undefined, 'automatic'],
    ['junk', 'automatic']
  ])('%p -> %p', (i, o) => expect(parseOverlayOverride(i)).toBe(o))
})

describe('readStoredOverlayOverride', () => {
  test.each(['../1', '', '12a'])('bad appId %p is undefined', (id) => {
    expect(readStoredOverlayOverride(id, deps)).toBeUndefined()
  })
  test('missing file is undefined', () => {
    expect(readStoredOverlayOverride('111', deps)).toBeUndefined()
  })
  test('invalid JSON is undefined', () => {
    writeFileSync(join(mockDir, '222.json'), '{nope')
    expect(readStoredOverlayOverride('222', deps)).toBeUndefined()
  })
  test('returns the stored value', () => {
    writeFileSync(
      join(mockDir, '620.json'),
      JSON.stringify({ '620': { steamOverlayOverride: 'off' } })
    )
    expect(readStoredOverlayOverride('620', deps)).toBe('off')
  })
})
