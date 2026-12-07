/**
 * Quick 261129-adq: the one PowerShell single-quoted literal builder.
 *
 * Windows PowerShell 5.1 ends a single-quoted string at U+2018, U+2019, U+201A and U+201B as
 * well as at U+0027 (measured 2026-11-29), so each of the five must be doubled. The real
 * powershell.exe round trips live in the GOG windowsElevation tests.
 */
import { toPowerShellLiteral } from '../powershellLiteral'

describe('261129-adq toPowerShellLiteral', () => {
  it.each([
    ['U+0027', "'"],
    ['U+2018', '\u2018'],
    ['U+2019', '\u2019'],
    ['U+201A', '\u201A'],
    ['U+201B', '\u201B']
  ])('doubles %s', (_name, quote) => {
    expect(toPowerShellLiteral(`a${quote}b`)).toBe(`'a${quote}${quote}b'`)
  })

  it('leaves U+201C, $ and backticks alone', () => {
    expect(toPowerShellLiteral('say \u201Chi\u201D $x `b $(calc)')).toBe(
      "'say \u201Chi\u201D $x `b $(calc)'"
    )
  })
})
