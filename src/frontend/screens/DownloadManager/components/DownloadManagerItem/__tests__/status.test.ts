/**
 * The status of a row of the Downloads list. A failure and a cancel are told
 * apart for every store (D-UAT-06 for Steam, quick 261229-c3k for the others).
 */
import { DMQueueElement, DMStatus } from 'common/types'
import { classifyDMItemStatus, classifyWaitingRow } from '../status'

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
