/**
 * The shared PowerShell quoting module for GOG, Steam and nile (quick 261129-adq, grown in quick
 * 261203-a4o): the single-quoted literal, the path literal, the argv quoting, the -ArgumentList
 * value and the powershell.exe argv.
 *
 * Windows PowerShell 5.1 ends a single-quoted string at U+2018, U+2019, U+201A and U+201B as
 * well as at U+0027 (measured 2026-11-29: a literal holding U+2019 fails with "The string is
 * missing the terminator"). U+201C is not special inside a single-quoted string. So every one of
 * the five is doubled, and a value can neither close the literal early nor run as PowerShell code.
 *
 * A path literal (toPowerShellPathLiteral) is right for -WorkingDirectory and for an ABSOLUTE
 * -FilePath only: Start-Process resolves both as wildcard paths, so `[`, `]` and the backtick are
 * backtick-escaped. A RELATIVE -FilePath with backtick-escaped brackets is NOT found (measured
 * 2026-12-03: the literal 'redist`[x`]\tool.exe' is not found, where 'redist[x]\tool.exe'
 * starts), so a relative path takes the plain literal.
 *
 * `POWERSHELL_SINGLE_QUOTES` in src-tauri/crates/gamelib-launch/src/runner/call_runner.rs is the
 * Rust twin: keep the two character sets equal.
 *
 * It lives here, in a neutral module that imports nothing, because the store-manager boundary
 * (`no-cross-store-manager` in .dependency-cruiser.cjs) forbids one store importing another, and
 * the GOG elevation builders, the Steam installer launch and nile's post-install all need it.
 */

/** A single-quoted PowerShell literal: nothing inside is expanded, every single-quote character is doubled. */
export function toPowerShellLiteral(value: string): string {
  return `'${value.replaceAll(/['\u2018-\u201B]/g, '$&$&')}'`
}

/**
 * A single-quoted literal for a path handed to a wildcard-resolving parameter
 * (-FilePath, -WorkingDirectory): backtick, `[` and `]` are backtick-escaped first.
 */
export function toPowerShellPathLiteral(path: string): string {
  return toPowerShellLiteral(path.replaceAll(/[`[\]]/g, '`$&'))
}

/**
 * One argv element quoted by the MSVCRT / CommandLineToArgvW rules (libuv's quote_cmd_arg):
 * the text is wrapped in double quotes when it is empty or holds whitespace or a double quote,
 * each embedded quote is backslash-escaped, and the backslashes that precede a quote, or the
 * closing quote, are doubled.
 */
export function toWindowsArgument(arg: string): string {
  if (arg.length === 0) return '""'
  if (!/[\s"]/.test(arg)) return arg
  let result = '"'
  let backslashes = 0
  for (const char of arg) {
    if (char === '\\') {
      backslashes++
    } else if (char === '"') {
      result += `${'\\'.repeat(backslashes * 2 + 1)}"`
      backslashes = 0
    } else {
      result += `${'\\'.repeat(backslashes)}${char}`
      backslashes = 0
    }
  }
  return `${result}${'\\'.repeat(backslashes * 2)}"`
}

/** The -ArgumentList value: every argument Windows-quoted, then a PowerShell literal. */
export function toStartProcessArgumentList(args: readonly string[]): string {
  return args
    .map((arg) => toPowerShellLiteral(toWindowsArgument(arg)))
    .join(',')
}

/** The powershell.exe argv that runs one statement. */
export function powershellCommandArgs(statement: string): string[] {
  return ['-NoProfile', '-NonInteractive', '-Command', statement]
}
