/**
 * quick/261207-h4c: the game page shows whole-number percent and MB/MiB
 * amounts for a running download. Producers keep their decimals; only the
 * render side rounds (floor, so nothing reads further along than it is).
 */
import {
  formatProgressBytes,
  formatProgressPercent
} from '../downloadProgressDisplay'

describe('formatProgressPercent', () => {
  it('floors to a whole number', () => {
    expect(formatProgressPercent(42.57)).toBe('42')
    expect(formatProgressPercent(42)).toBe('42')
    expect(formatProgressPercent(99.99)).toBe('99')
    expect(formatProgressPercent(0.4)).toBe('0')
    expect(formatProgressPercent(100)).toBe('100')
  })

  it('treats undefined, NaN and negatives as zero', () => {
    expect(formatProgressPercent(undefined)).toBe('0')
    expect(formatProgressPercent(NaN)).toBe('0')
    expect(formatProgressPercent(-3)).toBe('0')
  })
})

describe('formatProgressBytes', () => {
  it('drops decimals from the no-space MB shape (legendary/gog/nile)', () => {
    expect(formatProgressBytes('123.45MB')).toBe('123MB')
    expect(formatProgressBytes('0.00MB')).toBe('0MB')
    expect(formatProgressBytes('12345.67MB')).toBe('12345MB')
  })

  it('drops decimals from the spaced IEC shape up to MiB (steam, rsync)', () => {
    expect(formatProgressBytes('123.45 MiB')).toBe('123 MiB')
    expect(formatProgressBytes('300 MiB')).toBe('300 MiB')
    expect(formatProgressBytes('1.5 KiB')).toBe('1 KiB')
    expect(formatProgressBytes('512 B')).toBe('512 B')
    expect(formatProgressBytes('12.3 MiB')).toBe('12 MiB')
  })

  it('leaves GB-and-up amounts with their decimals', () => {
    expect(formatProgressBytes('1.97 GiB')).toBe('1.97 GiB')
    expect(formatProgressBytes('2.5 GB')).toBe('2.5 GB')
    expect(formatProgressBytes('1.2 TiB')).toBe('1.2 TiB')
  })

  it('returns anything that is not number+unit unchanged', () => {
    expect(formatProgressBytes('')).toBe('')
    expect(formatProgressBytes('0')).toBe('0')
    expect(formatProgressBytes('garbage')).toBe('garbage')
    expect(formatProgressBytes('12abc')).toBe('12abc')
  })
})
