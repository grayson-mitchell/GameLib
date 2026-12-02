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
 *    folder as a path literal (backtick-escaped brackets).
 *
 * The statement has no `-Verb RunAs` and no `-Wait` on purpose. Windows asks for elevation when the
 * program's own manifest does, and the behaviour of waiting for the programs and of reporting a
 * failed start is unchanged here: the open todo
 * 2026-12-03-nile-setup-does-not-wait-for-its-post-install-programs-and-ignores-a-failed-start owns it.
 */
import {
  powershellCommandArgs,
  toPowerShellLiteral,
  toPowerShellPathLiteral,
  toStartProcessArgumentList
} from 'backend/utils/powershellLiteral'

/** The powershell.exe argv that starts one post-install action, from the game folder. */
export function postInstallPowerShellArgs(
  command: string,
  args: readonly string[],
  gameFolder: string
): string[] {
  let statement = `Start-Process -FilePath ${toPowerShellLiteral(command)}`
  if (args.length > 0) {
    statement += ` -ArgumentList ${toStartProcessArgumentList(args)}`
  }
  statement += ` -WorkingDirectory ${toPowerShellPathLiteral(gameFolder)}`
  return powershellCommandArgs(statement)
}
