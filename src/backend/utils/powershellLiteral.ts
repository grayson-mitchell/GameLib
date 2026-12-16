/**
 * The PowerShell single-quoted literal (quick 261129-adq). It was the shared quoting module for GOG, Steam and nile (grown in quick
 * 261203-a4o with a path literal, the argv quoting, the -ArgumentList value and the powershell.exe argv); 92.3-20 deleted
 * `toPowerShellPathLiteral`, `toStartProcessArgumentList` and `powershellCommandArgs`, which no caller was left for.
 *
 * Windows PowerShell 5.1 ends a single-quoted string at U+2018, U+2019, U+201A and U+201B as
 * well as at U+0027 (measured 2026-11-29: a literal holding U+2019 fails with "The string is
 * missing the terminator"). U+201C is not special inside a single-quoted string. So every one of
 * the five is doubled, and a value can neither close the literal early nor run as PowerShell code.
 *
 * `POWERSHELL_SINGLE_QUOTES` in src-tauri/crates/gamelib-launch/src/runner/call_runner.rs is the
 * Rust twin: keep the two character sets equal.
 *
 * It lives here, in a neutral module that imports nothing, because the store-manager boundary
 * (`no-cross-store-manager` in .dependency-cruiser.cjs) forbids one store importing another.
 */

/** A single-quoted PowerShell literal: nothing inside is expanded, every single-quote character is doubled. */
export function toPowerShellLiteral(value: string): string {
  return `'${value.replaceAll(/['\u2018-\u201B]/g, '$&$&')}'`
}
