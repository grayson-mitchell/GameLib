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
 * The statement has no `-Verb RunAs` and no `-Wait` on purpose. Windows asks for elevation when the
 * program's own manifest does, and the behaviour of waiting for the programs and of reporting a
 * failed start is unchanged here: the open todo
 * 2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start owns it.
 */
import { statSync } from 'graceful-fs'
import { win32 } from 'path'
import {
  powershellCommandArgs,
  toPowerShellLiteral,
  toPowerShellPathLiteral,
  toStartProcessArgumentList
} from 'backend/utils/powershellLiteral'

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

/** The powershell.exe argv that starts one post-install action, from the game folder. */
export function postInstallPowerShellArgs(
  command: string,
  args: readonly string[],
  gameFolder: string,
  isFile: (path: string) => boolean = isFileOnDisk
): string[] {
  let statement = `Start-Process -FilePath ${filePathLiteral(command, gameFolder, isFile)}`
  if (args.length > 0) {
    statement += ` -ArgumentList ${toStartProcessArgumentList(args)}`
  }
  statement += ` -WorkingDirectory ${toPowerShellPathLiteral(gameFolder)}`
  return powershellCommandArgs(statement)
}
