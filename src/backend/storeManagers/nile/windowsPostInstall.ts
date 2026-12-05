/**
 * The powershell.exe argv that starts one Amazon post-install program on Windows (quick 261203-a4o).
 *
 * `Command` and `Args` come from the publisher's fuel.json, so every value goes through a
 * single-quoted literal and none of them can run as PowerShell. Measured on 2026-12-03 with
 * Windows PowerShell 5.1, real programs, no elevation:
 *  - powershell.exe rebuilds its script text from argv WITHOUT quotes, so a bare value is read as
 *    PowerShell: a space splits, and `;`, `$` and a backtick are syntax. An Arg of
 *    `; New-Item ...; #` wrote its file;
 *  - `-ArgumentList` followed by two or more bare words fails with "A positional parameter cannot
 *    be found", so before this builder an action with two or more Args never started at all;
 *  - Start-Process resolves the program and its working directory as wildcard paths, so a game
 *    folder holding `[x]` made every program fail to start unless `-WorkingDirectory` carries the
 *    folder as a path literal (backtick-escaped brackets);
 *  - a relative Command is looked up on PATH BEFORE the game folder, so a bare `where.exe` that is
 *    also in the game folder started System32's. Start-Process does find `redist\tool.exe`,
 *    `redist/tool.exe`, `.\tool.exe` and an extension-less `redist\tool` relative to the working
 *    directory;
 *  - a path literal (backtick-escaped brackets) is right for an ABSOLUTE -FilePath only: a relative
 *    `redist`[x`]\tool.exe` is NOT found, while the plain `redist[x]\tool.exe` starts. So a Command
 *    that is a file in the game folder is handed over as that file's absolute path in a path
 *    literal, and any other Command is handed over as fuel.json wrote it.
 *
 * The statement has no `-Verb RunAs` on purpose: Windows asks for elevation when the program's own
 * manifest does.
 *
 * Waiting and results (quick 261203-nwx, 2026-12-03):
 *  - the statement waits for the PROGRAM, not for what it leaves behind: `-PassThru` and the
 *    returned process's `WaitForExit()`, never Start-Process's own `-Wait`. Measured on this host
 *    with Windows PowerShell 5.1.26100 and a program that leaves a detached child sleeping 20 s and
 *    exits at once: `-Wait` returned after 21559 ms and 21524 ms (the child had finished), while
 *    `-PassThru` with `WaitForExit()` returned after 692 ms and 715 ms (the child still running).
 *    The actions run one after another;
 *  - `$p.Handle` is read before the wait, because Windows PowerShell 5.1 can report an empty
 *    ExitCode for a process whose handle was not held before it ended;
 *  - one of three outcomes is reported: the program's exit code (a marker line on stdout); no
 *    process to wait for (Start-Process returned nothing, because the shell handed the file to a
 *    running program), which is logged and not counted; or a failure (Start-Process or the wait
 *    threw: a missing program, a declined permission prompt), written to stderr with exit 1. A
 *    failure has no exit code, so it fails whatever ValidReturns says;
 *  - an exit code is judged against the action's own ValidReturns when it lists at least one
 *    integer, and otherwise against 0, 1638, 1641 and 3010 (Windows Installer: success, another
 *    version already installed, success with a restart started, success with a restart required);
 *  - `HideWindow: true` (the boolean only) adds `-WindowStyle Hidden`; powershell.exe itself is
 *    spawned with `windowsHide`, as it now lives for as long as the program runs.
 * Only this module's own fixed text sits outside a literal: no fuel.json value is interpolated
 * anywhere but inside the literals above.
 */
import { statSync } from 'graceful-fs'
import { win32 } from 'path'
import { LogPrefix, logInfo, logWarning } from 'backend/logger'
import type { SpawnAsync } from 'backend/spawnAsync'
import type { FuelSchema } from 'common/types/nile'
import {
  powershellCommandArgs,
  toPowerShellLiteral,
  toPowerShellPathLiteral,
  toStartProcessArgumentList
} from 'backend/utils/powershellLiteral'

/** One fuel.json PostInstall entry. */
export type FuelPostInstallAction = FuelSchema['PostInstall'][number]

/** The stdout line that carries the program's exit code, followed by the code. */
export const POST_INSTALL_EXIT_MARKER = 'GAMELIB-POSTINSTALL-EXIT:'
/** The stdout line written when Start-Process returned no process to wait for. */
export const POST_INSTALL_NONE_MARKER = 'GAMELIB-POSTINSTALL-NONE'

/**
 * The exit codes that count as success when an action lists no integer ValidReturns: Windows
 * Installer's success, already installed, restart started and restart required.
 */
export const DEFAULT_VALID_RETURNS: readonly number[] = Object.freeze([
  0, 1638, 1641, 3010
])

export type PostInstallResult =
  | { kind: 'exited'; exitCode: number }
  | { kind: 'not-waited' }
  | { kind: 'failed'; reason: string }

function isFileOnDisk(path: string): boolean {
  try {
    return statSync(path).isFile()
  } catch {
    return false
  }
}

/**
 * The -FilePath literal. A Command that is a file in the game folder is used by its absolute path,
 * as a path literal: PATH is searched before the game folder for a bare name, and a relative path
 * with backtick-escaped brackets is not found (both measured 2026-12-03). Any other Command goes
 * to Start-Process as written, so a program on PATH or an extension-less name still starts. It must
 * be a file, not a mere existing path: an empty Command resolves to the game folder itself, which
 * Start-Process would open in Explorer.
 */
function filePathLiteral(
  command: string,
  gameFolder: string,
  isFile: (path: string) => boolean
): string {
  if (command.length > 0) {
    const resolved = win32.resolve(gameFolder, command)
    if (isFile(resolved)) return toPowerShellPathLiteral(resolved)
  }
  return toPowerShellLiteral(command)
}

/**
 * The powershell.exe argv that starts one post-install action from the game folder, waits for the
 * program (not for what it leaves behind) and reports one outcome: see the header.
 */
export function postInstallPowerShellArgs(
  command: string,
  args: readonly string[],
  gameFolder: string,
  isFile: (path: string) => boolean = isFileOnDisk,
  opts: { hidden?: boolean } = {}
): string[] {
  let start = `Start-Process -FilePath ${filePathLiteral(command, gameFolder, isFile)}`
  if (args.length > 0) {
    start += ` -ArgumentList ${toStartProcessArgumentList(args)}`
  }
  start += ` -WorkingDirectory ${toPowerShellPathLiteral(gameFolder)} -PassThru`
  if (opts.hidden === true) start += ' -WindowStyle Hidden'
  const exitMarker = toPowerShellLiteral(POST_INSTALL_EXIT_MARKER)
  const noneMarker = toPowerShellLiteral(POST_INSTALL_NONE_MARKER)
  const statement =
    `$ErrorActionPreference = 'Stop'; try { $p = ${start}; ` +
    `if ($null -eq $p) { Write-Output ${noneMarker} } ` +
    `else { $null = $p.Handle; $p.WaitForExit(); Write-Output (${exitMarker} + $p.ExitCode) } } ` +
    'catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }'
  return powershellCommandArgs(statement)
}

function firstLine(text: string): string {
  return (
    text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .find((line) => line.length > 0) ?? ''
  )
}

/**
 * Reads the statement's outcome from powershell.exe's result. A marker counts only when
 * powershell.exe exited 0; a missing or malformed marker is a failure, never a success.
 */
export function parsePostInstallResult(result: {
  code: number | null
  stdout: string
  stderr: string
}): PostInstallResult {
  if (result.code === null) {
    return {
      kind: 'failed',
      reason: 'powershell.exe did not exit (killed or timed out)'
    }
  }
  if (result.code !== 0) {
    return {
      kind: 'failed',
      reason: firstLine(result.stderr) || `powershell.exe exited ${result.code}`
    }
  }
  const markers = result.stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(
      (line) =>
        line === POST_INSTALL_NONE_MARKER ||
        line.startsWith(POST_INSTALL_EXIT_MARKER)
    )
  const last = markers.at(-1)
  if (last === POST_INSTALL_NONE_MARKER) return { kind: 'not-waited' }
  if (last !== undefined) {
    const code = last.slice(POST_INSTALL_EXIT_MARKER.length)
    if (/^-?\d+$/.test(code)) {
      return { kind: 'exited', exitCode: Number.parseInt(code, 10) }
    }
  }
  return { kind: 'failed', reason: 'no result reported' }
}

/** The exit codes an action's ValidReturns allows: its integers, or the defaults when it has none. */
function validReturnsFor(validReturns: unknown): readonly number[] {
  const listed = Array.isArray(validReturns)
    ? validReturns.filter((value): value is number => Number.isInteger(value))
    : []
  return listed.length > 0 ? listed : DEFAULT_VALID_RETURNS
}

/**
 * Whether an action worked. A program that did not start fails whatever ValidReturns lists; one
 * with no process to wait for cannot be judged and is not counted as a failure.
 */
export function postInstallActionWorked(
  result: PostInstallResult,
  validReturns: unknown
): boolean {
  if (result.kind === 'failed') return false
  if (result.kind === 'not-waited') return true
  return validReturnsFor(validReturns).includes(result.exitCode)
}

/**
 * Runs the actions one after another from the game folder, waiting for each program, and returns
 * the ones that failed, in order. No failure skips a later action. A rejected spawn (powershell.exe
 * missing) is not caught.
 */
export async function runPostInstallActions(
  deps: { spawnAsync: SpawnAsync },
  actions: readonly FuelPostInstallAction[],
  gameFolder: string
): Promise<{ failed: FuelPostInstallAction[] }> {
  const failed: FuelPostInstallAction[] = []
  for (const action of actions) {
    const argv = postInstallPowerShellArgs(
      action.Command,
      action.Args ?? [],
      gameFolder,
      isFileOnDisk,
      { hidden: action.HideWindow === true }
    )
    logInfo(['Setup: Executing', argv.join(' ')], LogPrefix.Nile)
    const result = parsePostInstallResult(
      await deps.spawnAsync('powershell', argv, {
        cwd: gameFolder,
        windowsHide: true
      })
    )
    const worked = postInstallActionWorked(result, action.ValidReturns)
    if (result.kind === 'exited') {
      if (worked) {
        logInfo(
          ['Setup:', action.Command, `exited ${result.exitCode}`],
          LogPrefix.Nile
        )
      } else {
        logWarning(
          [
            'Setup:',
            action.Command,
            `exited ${result.exitCode}, which is not one of`,
            `[${validReturnsFor(action.ValidReturns).join(', ')}]`
          ],
          LogPrefix.Nile
        )
      }
    } else if (result.kind === 'failed') {
      logWarning(
        [
          'Setup:',
          action.Command,
          'did not run:',
          firstLine(result.reason).slice(0, 300)
        ],
        LogPrefix.Nile
      )
    } else {
      logWarning(
        [
          'Setup:',
          action.Command,
          'started no process to wait for, so its result is unknown'
        ],
        LogPrefix.Nile
      )
    }
    if (!worked) failed.push(action)
  }
  return { failed }
}

/**
 * Runs the actions, and while any failed asks Try again / Install anyway / Cancel (quick
 * 261203-nwx). Try again runs only the failed actions again, in their order: the same action
 * objects, so each argv is rebuilt from identical input and comes out byte-identical. Install
 * anyway keeps the game, with the failures left counted as accepted; Cancel reports them as
 * blocking. The loop is bounded only by the user's answers, as GOG's is. A rejected spawn
 * propagates and asks nothing. The question is injected, so this file holds no UI.
 */
export async function runPostInstallActionsWithRetry(
  deps: { spawnAsync: SpawnAsync },
  actions: readonly FuelPostInstallAction[],
  gameFolder: string,
  askRetry: () => Promise<'retry' | 'keep' | 'cancel'>
): Promise<{
  blockingFailures: number
  acceptedFailures: number
  attempts: number
}> {
  if (actions.length === 0) {
    return { blockingFailures: 0, acceptedFailures: 0, attempts: 0 }
  }
  let pending: readonly FuelPostInstallAction[] = actions
  let attempts = 0
  for (;;) {
    const { failed } = await runPostInstallActions(deps, pending, gameFolder)
    attempts++
    if (failed.length === 0) {
      return { blockingFailures: 0, acceptedFailures: 0, attempts }
    }
    logWarning(
      [
        'Setup:',
        failed.length,
        'post-install program(s) did not finish, asking whether to retry'
      ],
      LogPrefix.Nile
    )
    const answer = await askRetry()
    if (answer === 'retry') {
      pending = failed
      continue
    }
    if (answer === 'keep') {
      logWarning(
        [
          'Setup: the user chose to install anyway, accepting',
          failed.length,
          'failed post-install program(s)'
        ],
        LogPrefix.Nile
      )
      return { blockingFailures: 0, acceptedFailures: failed.length, attempts }
    }
    return { blockingFailures: failed.length, acceptedFailures: 0, attempts }
  }
}
