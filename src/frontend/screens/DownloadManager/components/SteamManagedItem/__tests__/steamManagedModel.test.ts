import type { GameStatus } from 'common/types'
import { steamManagedPercent, steamManagedRows } from '../steamManagedModel'

const entry = (over: Partial<GameStatus>): GameStatus => ({
  appName: '552620',
  runner: 'steam',
  status: 'installing',
  managedBySteam: true,
  ...over
})

describe('steamManagedRows', () => {
  it('lists a steam install the Steam client is downloading', () => {
    const rows = steamManagedRows([entry({})])
    expect(rows.map((r) => r.appName)).toEqual(['552620'])
  })

  it('skips a GameLib-driven install (no managedBySteam flag): it has a queue row', () => {
    expect(steamManagedRows([entry({ managedBySteam: undefined })])).toEqual([])
  })

  it('lists an update handed to the Steam client', () => {
    const rows = steamManagedRows([entry({ status: 'updating' })])
    expect(rows.map((r) => r.appName)).toEqual(['552620'])
  })

  it('skips a GameLib-driven update (no managedBySteam flag): it has a queue row', () => {
    expect(
      steamManagedRows([
        entry({ status: 'updating', managedBySteam: undefined })
      ])
    ).toEqual([])
  })

  it('skips other runners and other statuses', () => {
    expect(
      steamManagedRows([
        entry({ runner: 'gog' }),
        entry({ runner: 'gog', status: 'updating' }),
        entry({ appName: '1', status: 'done' }),
        entry({ appName: '2', status: 'uninstalling' })
      ])
    ).toEqual([])
  })

  it('keeps library-status order across several rows', () => {
    const rows = steamManagedRows([
      entry({ appName: 'b' }),
      entry({ appName: 'a' })
    ])
    expect(rows.map((r) => r.appName)).toEqual(['b', 'a'])
  })
})

describe('steamManagedRows with the updates Steam runs by itself', () => {
  const update = { appName: '43160', percent: 40, bytes: '1 GiB' }

  it('lists a watched app after the status rows, with the figures of the snapshot', () => {
    expect(steamManagedRows([entry({})], [update])).toEqual([
      { appName: '552620', watched: false },
      { appName: '43160', watched: true, percent: 40, bytes: '1 GiB' }
    ])
  })

  it('lists an app with a status row once, as the status row', () => {
    expect(steamManagedRows([entry({ appName: '43160' })], [update])).toEqual([
      { appName: '43160', watched: false }
    ])
  })

  it("does not list an app of GameLib's queue as watched", () => {
    expect(steamManagedRows([], [update], ['43160'])).toEqual([])
  })

  it('never hides a status row behind the queue', () => {
    expect(steamManagedRows([entry({})], [], ['552620'])).toEqual([
      { appName: '552620', watched: false }
    ])
  })
})

describe('steamManagedPercent', () => {
  it.each([
    [undefined, 0],
    [Number.NaN, 0],
    [-5, 0],
    [39.4, 39],
    [120, 100]
  ])('%p -> %p', (input, expected) => {
    expect(steamManagedPercent(input)).toBe(expected)
  })
})
