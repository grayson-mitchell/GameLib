export type LaunchOptionsQuotingProblem = 'unterminatedQuote' | 'loneBackslash'

/**
 * The two ways Play refuses a game's launch arguments, found while they are typed.
 *
 * The source of truth is Rust `split` in `src-tauri/crates/gamelib-launch/src/builders/wrappers.rs`,
 * which every launch path uses. This ports only its error rules: no words are built.
 * `src/common/__fixtures__/launchOptionsQuotingCases.json` is read by both test suites and pins the
 * two together, so a change to `split`'s error rules must change this file too.
 */
export function launchOptionsQuotingProblem(
  text: string
): LaunchOptionsQuotingProblem | null {
  let inQuote: string | null = null
  let dollarQuote = false
  let escaped = false
  let lastDollar = -2

  // Code points, to index the text the way Rust `chars()` does.
  for (const [pos, c] of Array.from(text).entries()) {
    if (escaped) {
      escaped = false
    } else if (
      c === '\\' &&
      (inQuote === null || dollarQuote || inQuote === '"')
    ) {
      escaped = true
    } else if (inQuote !== null) {
      if (c === inQuote) {
        inQuote = null
        dollarQuote = false
      }
    } else if (c === "'" || c === '"') {
      inQuote = c
      dollarQuote = lastDollar === pos - 1
    } else if (c === '$') {
      lastDollar = pos
    }
  }

  // An open quote wins over a pending escape, as in Rust.
  if (inQuote !== null) {
    return 'unterminatedQuote'
  }
  return escaped ? 'loneBackslash' : null
}
