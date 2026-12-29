/**
 * The status of a row of the Downloads list. A failure and a cancel are told
 * apart for every store (D-UAT-06 for Steam, quick 261229-c3k for the others).
 */
import {
  DMQueueElement,
  DMStatus,
  GameInfo,
  InstallParams,
  Runner
} from 'common/types'
import {
  classifyDMItemStatus,
  classifyWaitingRow,
  offersRetry
} from '../status'

describe('classifyDMItemStatus', () => {
  it.each<[DMStatus | undefined, boolean, string[]]>([
    ['done', false, ['finished']],
    ['error', false, ['failed']],
    ['error', true, ['failed']],
    ['abort', false, ['canceled']],
    ['abort', true, []],
    [undefined, false, []]
  ])('status %s, current %s', (status, current, expected) => {
    const info = classifyDMItemStatus(status, current)

    expect(info).toEqual({
      finished: expected.includes('finished'),
      failed: expected.includes('failed'),
      canceled: expected.includes('canceled')
    })
  })
})

describe('offersRetry', () => {
  type Type = DMQueueElement['type']

  const failed = (
    runner: Runner,
    type: Type,
    over: Partial<InstallParams> = {}
  ) =>
    ({
      type,
      status: 'error',
      params: {
        appName: 'g1',
        runner,
        path: '/games',
        platformToInstall: 'Windows',
        gameInfo: { runner } as GameInfo,
        ...over
      }
    }) as DMQueueElement

  /** What the library says of the game of a request that still applies. */
  const applies = (type: Type) => ({
    inQueue: false,
    installed: type === 'update',
    pinned: false
  })

  const STORES: Runner[] = ['gog', 'legendary', 'nile', 'steam']
  const TYPES: Type[] = ['install', 'update']
  const ALL = STORES.flatMap((runner) =>
    TYPES.map((type) => [runner, type] as const)
  )
  const NOT_STEAM = ALL.filter(([runner]) => runner !== 'steam')

  it.each(ALL)('offers a failed %s %s', (runner, type) => {
    expect(offersRetry(failed(runner, type), applies(type))).toBe(true)
  })

  it('offers a DLC installed by its own app name, as an install', () => {
    const dlc = failed('legendary', 'install', {
      appName: 'dlc1',
      gameInfo: {
        runner: 'legendary',
        install: { is_dlc: true }
      } as GameInfo
    })

    expect(offersRetry(dlc, applies('install'))).toBe(true)
  })

  it('offers the GOG redistributables, as an update', () => {
    const redist = failed('gog', 'update', {
      appName: 'gog-redist',
      dependencies: ['MSVC2019']
    })

    expect(offersRetry(redist, applies('update'))).toBe(true)
  })

  it.each(ALL)(
    'does not offer a %s %s while the game is in the queue',
    (runner, type) => {
      const facts = { ...applies(type), inQueue: true }

      expect(offersRetry(failed(runner, type), facts)).toBe(false)
    }
  )

  it.each(ALL)(
    'does not offer a %s %s whose game info names no store',
    (runner, type) => {
      const empty = failed(runner, type, { gameInfo: {} as GameInfo })

      expect(offersRetry(empty, applies(type))).toBe(false)
    }
  )

  it.each(ALL)(
    'does not offer a %s %s whose game info names another store',
    (runner, type) => {
      const other: Runner = runner === 'gog' ? 'nile' : 'gog'
      const wrong = failed(runner, type, {
        gameInfo: { runner: other } as GameInfo
      })

      expect(offersRetry(wrong, applies(type))).toBe(false)
    }
  )

  it.each(TYPES)('does not offer a sideloaded %s', (type) => {
    expect(offersRetry(failed('sideload', type), applies(type))).toBe(false)
  })

  it.each(NOT_STEAM)(
    'does not offer a %s %s that the library shows no longer applies',
    (runner, type) => {
      const facts = { ...applies(type), installed: type === 'install' }

      expect(offersRetry(failed(runner, type), facts)).toBe(false)
    }
  )

  it.each(TYPES)(
    'offers a Steam %s whatever the library says about installed',
    (type) => {
      for (const installed of [true, false]) {
        const facts = { ...applies(type), installed }

        expect(offersRetry(failed('steam', type), facts)).toBe(true)
      }
    }
  )

  it('does not offer an update to the newest version of a pinned game', () => {
    const facts = { ...applies('update'), pinned: true }

    expect(offersRetry(failed('gog', 'update'), facts)).toBe(false)
    // A change to a version the user chose names it.
    const named = failed('gog', 'update', { build: 'b-old' })
    expect(offersRetry(named, facts)).toBe(true)
  })

  it.each<DMStatus | undefined>(['done', 'abort', undefined])(
    'never offers a row with status %s',
    (status) => {
      for (const [runner, type] of ALL) {
        const row = { ...failed(runner, type), status }

        expect(offersRetry(row, applies(type))).toBe(false)
      }
    }
  )
})

describe('classifyWaitingRow', () => {
  const row = (startTime: number, userPaused?: boolean) =>
    ({ startTime, userPaused }) as DMQueueElement

  it('offers Resume and the paused label on a paused waiting row', () => {
    const info = classifyWaitingRow(row(0, true), false, false)

    expect(info.paused).toBe(true)
    expect(info.offersResume).toBe(true)
  })

  it('offers neither on a waiting row that is not paused', () => {
    const info = classifyWaitingRow(row(0), false, false)

    expect(info.paused).toBe(false)
    expect(info.offersResume).toBe(false)
  })

  it('asks before removing a waiting row that has started', () => {
    expect(
      classifyWaitingRow(row(1700, true), false, false).confirmRemove
    ).toBe(true)
    expect(classifyWaitingRow(row(1700), false, false).confirmRemove).toBe(true)
  })

  it('removes a waiting row that has not started directly', () => {
    expect(classifyWaitingRow(row(0, true), false, false).confirmRemove).toBe(
      false
    )
  })

  it.each([
    ['current', true, false],
    ['finished', false, true]
  ])('leaves a %s row unchanged', (_row, current, finishedRow) => {
    expect(classifyWaitingRow(row(1700, true), current, finishedRow)).toEqual({
      paused: false,
      offersResume: false,
      confirmRemove: false
    })
  })
})
