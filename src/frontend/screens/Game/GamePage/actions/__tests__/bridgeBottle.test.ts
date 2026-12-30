/**
 * quick 261231-cdj: the renderer's reading of a bridge bottle report. All or nothing: anything it cannot
 * read whole is no report, and the caller then says that the bottle was not checked.
 */
import { parseBottleContents } from '../bridgeBottle'

describe('parseBottleContents', () => {
  it.each([
    { found: [], complete: true },
    { found: ['drive_c/Games/Foo'], complete: false },
    { found: Array<string>(50).fill('x'.repeat(1024)), complete: true }
  ])('reads a report within the bounds', (report) => {
    expect(parseBottleContents(report)).toEqual(report)
  })

  it.each([
    undefined,
    null,
    'found',
    [],
    {},
    { found: [] },
    { complete: true },
    { found: 'drive_c', complete: true },
    { found: [7], complete: true },
    { found: [null], complete: true },
    { found: [], complete: 'true' },
    { found: [], complete: true, path: '/x' },
    { found: Array<string>(51).fill('x'), complete: true },
    { found: ['x'.repeat(1025)], complete: true }
  ])('reads %j as no report', (value) => {
    expect(parseBottleContents(value)).toBeNull()
  })
})
