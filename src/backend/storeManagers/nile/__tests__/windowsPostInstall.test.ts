/**
 * Quick 261203-a4o: the powershell.exe argv for one nile post-install action. Quick 261203-nwx: the
 * statement waits for the program and reports its exit code, the result parser, the ValidReturns
 * judge and the in-order runner.
 *
 * Pure: it spawns nothing and runs on every OS (ubuntu CI included). The real-PowerShell round trips
 * are in setupPostInstall.win32.test.ts.
 */
import { initHeadless } from 'backend/logger'
import type { SpawnAsync } from 'backend/spawnAsync'
import {
  DEFAULT_VALID_RETURNS,
  POST_INSTALL_EXIT_MARKER,
  POST_INSTALL_NONE_MARKER,
  parsePostInstallResult,
  postInstallActionWorked,
  postInstallPowerShellArgs,
  runPostInstallActions,
  type PostInstallResult
} from '../windowsPostInstall'

const FOLDER = 'C:\\Games\\Some Game'

function statementOf(argv: string[]): string {
  return argv[3] as string
}

/** The statement with every single-quoted literal taken out: only this module's own text is left. */
function outsideLiterals(statement: string): string {
  return statement.replaceAll(/'[^']*'/g, '')
}

beforeAll(() => initHeadless())

describe('261203-a4o postInstallPowerShellArgs', () => {
  it('builds the four argv elements and one statement that waits for the program and reports its exit code', () => {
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
      "$ErrorActionPreference = 'Stop'; try { $p = Start-Process -FilePath 'redist\\tool.exe' -ArgumentList '/q','/norestart' -WorkingDirectory 'C:\\Games\\Some Game' -PassThru; if ($null -eq $p) { Write-Output 'GAMELIB-POSTINSTALL-NONE' } else { $null = $p.Handle; $p.WaitForExit(); Write-Output ('GAMELIB-POSTINSTALL-EXIT:' + $p.ExitCode) } } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }"
    ])
  })

  it('leaves out -ArgumentList when there are no arguments', () => {
    const statement = statementOf(
      postInstallPowerShellArgs('tool.exe', [], FOLDER)
    )
    expect(statement).not.toContain('-ArgumentList')
    expect(statement).toContain(
      "$p = Start-Process -FilePath 'tool.exe' -WorkingDirectory 'C:\\Games\\Some Game' -PassThru;"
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
    // One argument per literal: the hostile Args add nothing outside a literal. The statement's
    // own separators are fixed text, so it is compared with the one built from plain Args.
    const plain = statementOf(
      postInstallPowerShellArgs('a\u201Cb.exe', ['a', 'b', 'c', 'd'], FOLDER)
    )
    expect(outsideLiterals(statement)).toBe(outsideLiterals(plain))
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

  it('adds no elevation verb, and waits on the program only, not on its whole process tree', () => {
    const statement = statementOf(
      postInstallPowerShellArgs('tool.exe', ['/q'], FOLDER)
    )
    expect(statement).not.toContain('-Verb')
    expect(statement).not.toContain('RunAs')
    // Start-Process's own wait switch would also wait for what the program leaves behind.
    expect(statement).not.toMatch(/-Wait\b/)
    expect(statement).toContain(' -PassThru')
    expect(statement).toContain('$p.WaitForExit()')
    expect(statement).toContain('$null = $p.Handle')
  })

  it('stops on the first error inside a try, and reports the error on stderr with exit 1', () => {
    const statement = statementOf(
      postInstallPowerShellArgs('tool.exe', ['/q'], FOLDER)
    )
    expect(statement.startsWith("$ErrorActionPreference = 'Stop'; try {")).toBe(
      true
    )
    expect(statement).toContain(
      'catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }'
    )
  })

  it('adds -WindowStyle Hidden only when asked to hide the window', () => {
    const hidden = statementOf(
      postInstallPowerShellArgs('tool.exe', ['/q'], FOLDER, () => false, {
        hidden: true
      })
    )
    expect(hidden).toContain(' -PassThru -WindowStyle Hidden;')
    for (const statement of [
      statementOf(postInstallPowerShellArgs('tool.exe', ['/q'], FOLDER)),
      statementOf(
        postInstallPowerShellArgs('tool.exe', ['/q'], FOLDER, () => false, {
          hidden: false
        })
      )
    ]) {
      expect(statement).not.toContain('-WindowStyle')
    }
  })

  it('adds no separator outside a literal for hostile arguments, a hostile command or a hostile folder', () => {
    const hostile = [
      '; New-Item x; #',
      "'; calc; '",
      '\u2019; calc; \u2019',
      '$(calc)',
      '`; calc',
      '} catch { calc } try {'
    ]
    const statement = statementOf(
      postInstallPowerShellArgs(
        "x'; calc; '.exe",
        hostile,
        "C:\\G'; calc; '",
        () => false,
        { hidden: true }
      )
    )
    const plain = statementOf(
      postInstallPowerShellArgs(
        'x.exe',
        hostile.map((_, i) => `a${i}`),
        'C:\\G',
        () => false,
        { hidden: true }
      )
    )
    expect(outsideLiterals(statement)).toBe(outsideLiterals(plain))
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

describe('261203-nwx parsePostInstallResult', () => {
  const EXIT = POST_INSTALL_EXIT_MARKER
  const NONE = POST_INSTALL_NONE_MARKER

  it('uses the marker text the statement writes', () => {
    expect(EXIT).toBe('GAMELIB-POSTINSTALL-EXIT:')
    expect(NONE).toBe('GAMELIB-POSTINSTALL-NONE')
  })

  it('reads the exit code from the marker line', () => {
    expect(
      parsePostInstallResult({ code: 0, stdout: `${EXIT}7`, stderr: '' })
    ).toEqual({ kind: 'exited', exitCode: 7 })
  })

  it('tolerates CRLF and a trailing newline, and takes the last marker line', () => {
    expect(
      parsePostInstallResult({
        code: 0,
        stdout: `noise\r\n${EXIT}1\r\n${EXIT}3010\r\n`,
        stderr: ''
      })
    ).toEqual({ kind: 'exited', exitCode: 3010 })
  })

  it('reads a negative exit code (an NTSTATUS crash code)', () => {
    expect(
      parsePostInstallResult({
        code: 0,
        stdout: `${EXIT}-1073741819\n`,
        stderr: ''
      })
    ).toEqual({ kind: 'exited', exitCode: -1073741819 })
  })

  it('reports no process to wait for on the none marker', () => {
    expect(
      parsePostInstallResult({ code: 0, stdout: `${NONE}\r\n`, stderr: '' })
    ).toEqual({ kind: 'not-waited' })
  })

  it('reports a failure with the first stderr line when powershell.exe exits non-zero', () => {
    expect(
      parsePostInstallResult({
        code: 1,
        stdout: '',
        stderr:
          '\r\nThis command cannot be run due to the error: The system cannot find the file specified.\r\nsecond line\r\n'
      })
    ).toEqual({
      kind: 'failed',
      reason:
        'This command cannot be run due to the error: The system cannot find the file specified.'
    })
  })

  it('reports a failure even when a non-zero exit carries an exit marker', () => {
    expect(
      parsePostInstallResult({ code: 1, stdout: `${EXIT}0`, stderr: '' }).kind
    ).toBe('failed')
  })

  it('reports a failure when powershell.exe exits 0 without a marker', () => {
    expect(
      parsePostInstallResult({ code: 0, stdout: 'hello\n', stderr: '' })
    ).toEqual({ kind: 'failed', reason: 'no result reported' })
  })

  it('reports a failure when the marker holds no integer', () => {
    for (const stdout of [`${EXIT}`, `${EXIT}abc`, `${EXIT}1.5`]) {
      expect(parsePostInstallResult({ code: 0, stdout, stderr: '' }).kind).toBe(
        'failed'
      )
    }
  })

  it('reports a failure when powershell.exe was killed or timed out (no exit code)', () => {
    expect(
      parsePostInstallResult({ code: null, stdout: `${EXIT}0`, stderr: '' })
        .kind
    ).toBe('failed')
  })
})

describe('261203-nwx postInstallActionWorked', () => {
  const exited = (exitCode: number): PostInstallResult => ({
    kind: 'exited',
    exitCode
  })

  it('uses 0, 1638, 1641 and 3010 when the action lists no ValidReturns', () => {
    expect([...DEFAULT_VALID_RETURNS]).toEqual([0, 1638, 1641, 3010])
    expect(postInstallActionWorked(exited(3010), undefined)).toBe(true)
    expect(postInstallActionWorked(exited(0), undefined)).toBe(true)
    expect(postInstallActionWorked(exited(5), undefined)).toBe(false)
  })

  it("honours the action's own list as written, never merged with the defaults", () => {
    expect(postInstallActionWorked(exited(7), [0, 7])).toBe(true)
    expect(postInstallActionWorked(exited(1638), [0])).toBe(false)
  })

  it('treats an empty list, a list with no integer and a non-array as absent', () => {
    expect(postInstallActionWorked(exited(1641), [])).toBe(true)
    expect(postInstallActionWorked(exited(1641), ['x', 1.5])).toBe(true)
    expect(postInstallActionWorked(exited(1641), 'x')).toBe(true)
    expect(postInstallActionWorked(exited(1641), { 0: 0 })).toBe(true)
    expect(postInstallActionWorked(exited(5), null)).toBe(false)
  })

  it('keeps only the integers of a mixed list', () => {
    expect(postInstallActionWorked(exited(0), ['x', 0])).toBe(true)
    expect(postInstallActionWorked(exited(3010), ['x', 0])).toBe(false)
  })

  it('fails a program that did not start, whatever the list says', () => {
    const failed: PostInstallResult = { kind: 'failed', reason: 'declined' }
    for (const list of [undefined, [], [0], [1], ['x']]) {
      expect(postInstallActionWorked(failed, list)).toBe(false)
    }
  })

  it('counts a start with no process to wait for as no failure', () => {
    expect(postInstallActionWorked({ kind: 'not-waited' }, [0])).toBe(true)
  })
})

describe('261203-nwx runPostInstallActions', () => {
  type Spawn = { command: string; args: string[]; options: unknown }

  function exitOf(code: number) {
    return {
      code: 0,
      stdout: `GAMELIB-POSTINSTALL-EXIT:${code}\r\n`,
      stderr: ''
    }
  }

  it('runs the actions one after another: the second starts only once the first has finished', async () => {
    const spawns: Spawn[] = []
    const pending: (() => void)[] = []
    const spawnAsync = ((command: string, args: string[], options: unknown) => {
      spawns.push({ command, args, options })
      return new Promise((resolve) => {
        pending.push(() => resolve(exitOf(0)))
      })
    }) as unknown as SpawnAsync

    const run = runPostInstallActions(
      { spawnAsync },
      [
        { Command: 'a.exe', Args: [] },
        { Command: 'b.exe', Args: [] }
      ],
      FOLDER
    )
    await new Promise((resolve) => setImmediate(resolve))
    expect(spawns).toHaveLength(1)
    pending[0]?.()
    await new Promise((resolve) => setImmediate(resolve))
    expect(spawns).toHaveLength(2)
    pending[1]?.()
    await expect(run).resolves.toEqual({ failed: [] })
  })

  it('spawns powershell from the game folder with its own window hidden', async () => {
    const spawns: Spawn[] = []
    const spawnAsync = ((command: string, args: string[], options: unknown) => {
      spawns.push({ command, args, options })
      return Promise.resolve(exitOf(0))
    }) as unknown as SpawnAsync

    await runPostInstallActions(
      { spawnAsync },
      [{ Command: 'a.exe', Args: ['/q'] }, { Command: 'b.exe' } as never],
      FOLDER
    )

    expect(spawns.map((s) => s.command)).toEqual(['powershell', 'powershell'])
    for (const spawn of spawns) {
      expect(spawn.options).toEqual({ cwd: FOLDER, windowsHide: true })
    }
    expect(spawns[0]?.args).toEqual(
      postInstallPowerShellArgs('a.exe', ['/q'], FOLDER)
    )
    expect(spawns[1]?.args).toEqual(
      postInstallPowerShellArgs('b.exe', [], FOLDER)
    )
  })

  it('lists exactly the failed actions, in order, and runs every action whatever failed before it', async () => {
    const actions = [
      { Command: 'ok.exe', Args: [] },
      { Command: 'seven.exe', Args: [], ValidReturns: [0] },
      { Command: 'missing.exe', Args: [] },
      { Command: 'seven-ok.exe', Args: [], ValidReturns: [0, 7] },
      { Command: 'reboot.exe', Args: [] },
      { Command: 'five.exe', Args: [] },
      { Command: 'none.exe', Args: [] }
    ]
    const results: Record<
      string,
      { code: number; stdout: string; stderr: string }
    > = {
      'ok.exe': exitOf(0),
      'seven.exe': exitOf(7),
      'missing.exe': { code: 1, stdout: '', stderr: 'not found\r\n' },
      'seven-ok.exe': exitOf(7),
      'reboot.exe': exitOf(3010),
      'five.exe': exitOf(5),
      'none.exe': {
        code: 0,
        stdout: 'GAMELIB-POSTINSTALL-NONE\r\n',
        stderr: ''
      }
    }
    let spawned = 0
    const spawnAsync = ((_command: string, args: string[]) => {
      spawned++
      const statement = args[3] as string
      const name = /-FilePath '([^']*)'/.exec(statement)?.[1] as string
      return Promise.resolve(results[name])
    }) as unknown as SpawnAsync

    const { failed } = await runPostInstallActions(
      { spawnAsync },
      actions,
      FOLDER
    )

    expect(spawned).toBe(actions.length)
    expect(failed.map((a) => a.Command)).toEqual([
      'seven.exe',
      'missing.exe',
      'five.exe'
    ])
    expect(failed[0]).toBe(actions[1])
  })

  it('hides the program window only for HideWindow: true', async () => {
    const statements: string[] = []
    const spawnAsync = ((_command: string, args: string[]) => {
      statements.push(args[3] as string)
      return Promise.resolve(exitOf(0))
    }) as unknown as SpawnAsync

    await runPostInstallActions(
      { spawnAsync },
      [
        { Command: 'a.exe', Args: [], HideWindow: true },
        { Command: 'b.exe', Args: [], HideWindow: false },
        { Command: 'c.exe', Args: [], HideWindow: 'true' as never },
        { Command: 'd.exe', Args: [] }
      ],
      FOLDER
    )

    expect(statements.map((s) => s.includes('-WindowStyle Hidden'))).toEqual([
      true,
      false,
      false,
      false
    ])
  })

  it('lets a rejected spawn propagate', async () => {
    const spawnAsync = (() =>
      Promise.reject(new Error('spawn powershell ENOENT'))) as SpawnAsync

    await expect(
      runPostInstallActions(
        { spawnAsync },
        [{ Command: 'a.exe', Args: [] }],
        FOLDER
      )
    ).rejects.toThrow('ENOENT')
  })
})
