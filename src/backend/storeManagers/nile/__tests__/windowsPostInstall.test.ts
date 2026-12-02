/**
 * Quick 261203-a4o: the powershell.exe argv for one nile post-install action.
 *
 * Pure: it spawns nothing and runs on every OS (ubuntu CI included). The real-PowerShell round trips
 * are in setupPostInstall.win32.test.ts.
 */
import { postInstallPowerShellArgs } from '../windowsPostInstall'

const FOLDER = 'C:\\Games\\Some Game'

function statementOf(argv: string[]): string {
  return argv[3] as string
}

describe('261203-a4o postInstallPowerShellArgs', () => {
  it('builds the four argv elements and one Start-Process statement', () => {
    expect(
      postInstallPowerShellArgs(
        'redist\\tool.exe',
        ['/q', '/norestart'],
        FOLDER
      )
    ).toEqual([
      '-NoProfile',
      '-NonInteractive',
      '-Command',
      "Start-Process -FilePath 'redist\\tool.exe' -ArgumentList '/q','/norestart' -WorkingDirectory 'C:\\Games\\Some Game'"
    ])
  })

  it('leaves out -ArgumentList when there are no arguments', () => {
    const statement = statementOf(
      postInstallPowerShellArgs('tool.exe', [], FOLDER)
    )
    expect(statement).not.toContain('-ArgumentList')
    expect(statement).toBe(
      "Start-Process -FilePath 'tool.exe' -WorkingDirectory 'C:\\Games\\Some Game'"
    )
  })

  it('writes one empty-string argument as a quoted empty argument', () => {
    expect(
      statementOf(postInstallPowerShellArgs('tool.exe', [''], FOLDER))
    ).toContain(` -ArgumentList '""' `)
  })

  it.each(['U+0027', 'U+2018', 'U+2019', 'U+201A', 'U+201B'])(
    'doubles the single-quote character %s in the command, an argument and the folder',
    (name) => {
      const quote = String.fromCodePoint(Number.parseInt(name.slice(2), 16))
      const statement = statementOf(
        postInstallPowerShellArgs(
          `a${quote}b.exe`,
          [`c${quote}d`],
          `C:\\e${quote}f`
        )
      )
      expect(statement).toContain(`-FilePath 'a${quote}${quote}b.exe'`)
      expect(statement).toContain(`-ArgumentList 'c${quote}${quote}d'`)
      expect(statement).toContain(`-WorkingDirectory 'C:\\e${quote}${quote}f'`)
    }
  )

  it('leaves the other typographic quote and hostile punctuation inside the literals', () => {
    const statement = statementOf(
      postInstallPowerShellArgs(
        'a\u201Cb.exe',
        ['; New-Item x; #', '$(calc)', 'back`tick', 'two\nlines'],
        FOLDER
      )
    )
    expect(statement).toContain("-FilePath 'a\u201Cb.exe'")
    for (const arg of ['; New-Item x; #', '$(calc)', 'back`tick']) {
      expect(statement).toContain(`'${arg.includes(' ') ? `"${arg}"` : arg}'`)
    }
    // One argument per literal: no statement separator sits outside a literal.
    expect(statement.replaceAll(/'[^']*'/g, '').includes(';')).toBe(false)
  })

  it('Windows-quotes an argument with a space or a double quote inside its literal', () => {
    const statement = statementOf(
      postInstallPowerShellArgs(
        'tool.exe',
        ['C:\\a b\\', 'say "hi"', 'plain'],
        FOLDER
      )
    )
    expect(statement).toContain(
      `-ArgumentList '"C:\\a b\\\\"','"say \\"hi\\""','plain'`
    )
  })

  it('backtick-escapes brackets and backticks in the working directory only', () => {
    const statement = statementOf(
      postInstallPowerShellArgs(
        'redist[y]\\tool.exe',
        ['[z]'],
        'C:\\Games\\G [x]`'
      )
    )
    expect(statement).toContain("-WorkingDirectory 'C:\\Games\\G `[x`]``'")
    expect(statement).toContain("-FilePath 'redist[y]\\tool.exe'")
    expect(statement).toContain("-ArgumentList '[z]'")
  })

  it('adds neither an elevation verb nor a wait', () => {
    const statement = statementOf(
      postInstallPowerShellArgs('tool.exe', ['/q'], FOLDER)
    )
    expect(statement).not.toContain('-Verb')
    expect(statement).not.toContain('RunAs')
    expect(statement).not.toContain('-Wait')
  })

  describe('the -FilePath value', () => {
    const G = 'C:\\Games\\G [x]'
    const filesIn =
      (...files: string[]) =>
      (path: string) =>
        files.includes(path)

    it('uses the absolute path, bracket-escaped, when the command is a file in the game folder', () => {
      for (const command of ['redist[y]\\tool.exe', 'redist[y]/tool.exe']) {
        const statement = statementOf(
          postInstallPowerShellArgs(
            command,
            [],
            G,
            filesIn('C:\\Games\\G [x]\\redist[y]\\tool.exe')
          )
        )
        expect(statement).toContain(
          "-FilePath 'C:\\Games\\G `[x`]\\redist`[y`]\\tool.exe'"
        )
      }
    })

    it('uses an absolute command that is a file as it is, escaped, and does not join it to the folder', () => {
      const statement = statementOf(
        postInstallPowerShellArgs(
          'D:\\Other [z]\\tool.exe',
          [],
          G,
          filesIn('D:\\Other [z]\\tool.exe')
        )
      )
      expect(statement).toContain("-FilePath 'D:\\Other `[z`]\\tool.exe'")
    })

    it.each(['msiexec.exe', 'redist\\tool', 'redist[y]\\tool'])(
      'hands %s to Start-Process as written when it is no file in the game folder',
      (command) => {
        const statement = statementOf(
          postInstallPowerShellArgs(command, [], G, () => false)
        )
        expect(statement).toContain(`-FilePath '${command}'`)
      }
    )

    it('keeps an empty command an empty literal, even when the folder itself passes for a file', () => {
      const statement = statementOf(
        postInstallPowerShellArgs('', [], G, () => true)
      )
      expect(statement).toContain("-FilePath ''")
    })
  })
})
