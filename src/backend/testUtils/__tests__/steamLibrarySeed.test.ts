import type { SteamGameInfo } from 'common/types/steam'
import { createSteamLibraryState } from '../../storeManagers/steam/state'
import {
  createTestSteamLibraryState,
  steamLibraryTestHandle
} from '../steamLibrarySeed'

const entry = (title: string): SteamGameInfo => ({ title }) as SteamGameInfo

describe('steamLibraryTestHandle', () => {
  it('makes a set visible through the state own library', () => {
    const state = createSteamLibraryState()
    const handle = steamLibraryTestHandle(state)
    const info = entry('Dota 2')
    handle.set('570', info)
    expect(state.library.get('570')).toBe(info)
    expect(handle.get('570')).toBe(info)
    expect(handle.has('570')).toBe(true)
    expect(handle.size).toBe(1)
  })

  it('delete removes one entry and reports whether it was present', () => {
    const state = createSteamLibraryState()
    const handle = steamLibraryTestHandle(state)
    handle.set('1', entry('One'))
    handle.set('2', entry('Two'))
    expect(handle.delete('1')).toBe(true)
    expect(handle.delete('1')).toBe(false)
    expect([...state.library.keys()]).toEqual(['2'])
  })

  it('clear empties the state library', () => {
    const state = createSteamLibraryState()
    const handle = steamLibraryTestHandle(state)
    handle.set('1', entry('One'))
    handle.clear()
    expect(state.library.size).toBe(0)
    expect(handle.size).toBe(0)
  })

  it('iterates in insertion order through every iteration member', () => {
    const state = createSteamLibraryState()
    const handle = steamLibraryTestHandle(state)
    handle.set('30', entry('C'))
    handle.set('10', entry('A'))
    handle.set('20', entry('B'))
    expect([...handle.keys()]).toEqual(['30', '10', '20'])
    expect([...handle.values()].map((v) => v.title)).toEqual(['C', 'A', 'B'])
    expect([...handle.entries()].map(([k]) => k)).toEqual(['30', '10', '20'])
    expect([...handle].map(([k]) => k)).toEqual(['30', '10', '20'])
    const seen: string[] = []
    handle.forEach((_value, key) => seen.push(key))
    expect(seen).toEqual(['30', '10', '20'])
  })

  it('reads what the state library holds even when it was written by a frame', () => {
    const state = createSteamLibraryState()
    const handle = steamLibraryTestHandle(state)
    // A frame from the owner (the test entry has no app_name, so the seed names its key).
    state.library.applyFrame(
      { rev: 1, full: false, upserts: [entry('Five')], removed: [] },
      () => '5'
    )
    expect(handle.get('5')?.title).toBe('Five')
  })

  it('two handles on two states never share entries', () => {
    const a = createSteamLibraryState()
    const b = createSteamLibraryState()
    steamLibraryTestHandle(a).set('1', entry('One'))
    expect(steamLibraryTestHandle(b).has('1')).toBe(false)
  })
})

describe('createTestSteamLibraryState', () => {
  it('returns an empty state when given no entries', () => {
    const state = createTestSteamLibraryState()
    expect(state.library.size).toBe(0)
    expect(state.pendingFetches.size).toBe(0)
  })

  it('returns a state holding the given entries in order', () => {
    const state = createTestSteamLibraryState([
      ['10', { title: 'Ten' }],
      ['20', { title: 'Twenty' }]
    ])
    expect([...state.library.keys()]).toEqual(['10', '20'])
    expect(state.library.get('20')?.title).toBe('Twenty')
  })

  it('keeps the limiter members of a real state', async () => {
    const state = createTestSteamLibraryState([['1', { title: 'One' }]])
    await expect(state.acquireMetadataSlot()).resolves.toBeUndefined()
    expect(() => state.releaseMetadataSlot()).not.toThrow()
  })
})
