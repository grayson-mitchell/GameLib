/**
 * The stripper-integrity gate over the Rust shell's source (WR-08), shared by the source gates that
 * strip `//` comments before matching.
 *
 * This file pinned `main.rs`'s `LONG_RUNNING_CHANNELS` exemption list and its 60s `INVOKE_TIMEOUT`
 * (Phase 34.2, D-10). Phase 98.5 deleted both with the sidecar invoke path, and with them the list
 * pins, the `timeout_for` test-module pins and the deadline-implies-membership guard. The quote
 * balance checks below read the shell as it is, so they stay.
 */
import { readTauriShellProductionSource } from '../testUtils/tauriShellSource'
import { stripTrailingLineComment } from '../../src/common/testUtils/stripSourceComments'
import {
  findUnbalancedQuoteLines,
  joinContinuedLogicalLines,
  stripRustCharLiterals,
  stripRustEscapes,
  stripRustRawStrings
} from '../testUtils/rustQuoteBalance'
import { defined } from './helpers/defined'

/** The shell source (or `source`, for the synthetic self-tests) with comments stripped. */
function loadMainRsCode(source?: string): string {
  const raw = source ?? readTauriShellProductionSource()
  return stripRustLineComments(raw)
}

/**
 * Drops every line whose trimmed form starts with `//` (covers `//`, `///`, `//!`) and a trailing
 * `// ...` fragment from any mixed code and comment line.
 */
function stripRustLineComments(source: string): string {
  return source
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

describe('loadMainRsCode comment-stripping helper (self-test)', () => {
  // A phrase that exists ONLY inside a `///` doc comment in main.rs, never in code.
  const COMMENT_ONLY_PHRASE =
    "Keeps an exit drain's `Registrant` held until the process ends"

  test('a comment-only phrase from a main.rs doc comment is NOT present in the stripped output', () => {
    // WR-09: pin the presence in RAW source first, or a reworded comment makes the absence vacuous.
    expect(readTauriShellProductionSource()).toContain(COMMENT_ONLY_PHRASE)
    expect(loadMainRsCode()).not.toContain(COMMENT_ONLY_PHRASE)
  })
})

/**
 * WR-08: the naive `.replace(/\/\/.*$/, '')` has no string-literal awareness, so a code line holding
 * a `"steam://..."` literal would be cut in half and a later match would read a truncated body.
 * These checks fail on that, and are carried here rather than attempting a Rust lexer in a gate.
 */
describe('stripper integrity (WR-08)', () => {
  test('the real file: stripping does not cut a string literal in half (quote count stays EVEN)', () => {
    const stripped = stripRustCharLiterals(
      stripRustEscapes(stripRustRawStrings(loadMainRsCode()))
    )
    const quoteCount = (stripped.match(/"/g) ?? []).length
    // Plain `toBe(0)` would only report "Expected: 0, Received: 1" on failure — the raw count
    // itself (needed to locate which literal got cut) would be lost. Assert via a labeled
    // boolean instead so a failure names the count directly.
    const isEven = quoteCount % 2 === 0
    expect({ isEven, quoteCount }).toEqual({ isEven: true, quoteCount })
  })

  test('the real file: every LOGICAL line of the stripped output has a balanced (even) "-count', () => {
    // `findUnbalancedQuoteLines` now OWNS the ordering this test used to spell out inline: raw
    // strings are stripped from the FULL source BEFORE any `.split('\n')` (a per-line pass cannot
    // see a multi-line construct like `r#"..."#`), and escapes are stripped before the physical
    // lines are folded into LOGICAL ones. Reordering any of those steps silently reverts a fix;
    // each is pinned by its own discriminator in the battery below.
    //
    // It returns the full list of offending entries rather than a boolean so a future failure is
    // diagnosable at a glance rather than requiring a re-run with extra logging.
    expect(findUnbalancedQuoteLines(loadMainRsCode())).toEqual([])
  })

  // Discriminator battery for `testUtils/rustQuoteBalance`'s logical-line joiner (quick task
  // 260816-a5o). The guard above used to count `"` per PHYSICAL line, so `main.rs`'s
  // `\`-continued `app_hide` no-op message (3381-3383) reported its opening AND closing lines as
  // unbalanced — a false positive on legitimate Rust, and the SECOND one the per-line premise
  // produced (`29e12621f` was the first). These six pin that removing the premise did not also
  // remove the guard's ability to find a REAL truncation.
  test('joiner: the real file is clean AND still contains the `\\`-continued literal the joiner exists for (a vacuous pass would mean the fixture-of-record vanished)', () => {
    const continuedPhysicalLines = loadMainRsCode()
      .split('\n')
      .filter((line) => line.endsWith('\\')).length
    expect({
      unbalanced: findUnbalancedQuoteLines(loadMainRsCode()),
      hasContinuation: continuedPhysicalLines > 0
    }).toEqual({ unbalanced: [], hasContinuation: true })
  })

  test('joiner: a plain unterminated literal is STILL reported', () => {
    expect(
      findUnbalancedQuoteLines('const BROKEN: &str = "unterminated;')
    ).toEqual([
      {
        index: 0,
        line: 'const BROKEN: &str = "unterminated;',
        quoteCount: 1
      }
    ])
  })

  test('joiner: a `\\`-continued literal that IS properly closed reads as balanced (this is the app_hide shape)', () => {
    const source = ['let s = "a \\', '   b";'].join('\n')
    expect(findUnbalancedQuoteLines(source)).toEqual([])
  })

  test('joiner: a `\\`-continued literal that NEVER closes is STILL reported — the fix must not degenerate into "stop checking"', () => {
    // The trailing backslash on the FINAL physical line must terminate the walk rather than read
    // past the end, leaving the joined logical line odd.
    const source = ['let s = "a \\', '   b;'].join('\n')
    expect(
      findUnbalancedQuoteLines(source).map(({ index, quoteCount }) => ({
        index,
        quoteCount
      }))
    ).toEqual([{ index: 0, quoteCount: 1 }])
  })

  test('joiner: ORDERING PROOF — stripRustEscapes must run BEFORE the join, so an escaped `\\\\` at end-of-line is NOT read as a continuation', () => {
    // Direct analogue of the `\\.`-vs-`\\"` ordering proof above, same class of reason. `\\\\` is an
    // ESCAPED BACKSLASH, not a line continuation: `stripRustEscapes` consumes it as a pair and
    // leaves no trailing backslash, whereas a genuine continuation backslash is followed by a
    // newline that `.` does not match and therefore survives. Join first and the two unrelated
    // lines below would be spliced together, their two odd counts would cancel to an even one,
    // and the truncated literal on line 0 would be laundered into "balanced".
    const source = ['let s = "a\\\\', 'let t = "b";'].join('\n')
    expect(
      findUnbalancedQuoteLines(source).map(({ index, quoteCount }) => ({
        index,
        quoteCount
      }))
    ).toEqual([{ index: 0, quoteCount: 1 }])
    // The mechanism, asserted directly: post-escape-strip there is no trailing backslash left for
    // the joiner to act on, so both physical lines survive as separate logical lines.
    expect(
      joinContinuedLogicalLines(stripRustEscapes(source).split('\n'))
    ).toHaveLength(2)
  })

  test('joiner: an ordinary balanced line is not reported', () => {
    expect(findUnbalancedQuoteLines('let s = "ok";')).toEqual([])
  })

  test("stripRustCharLiterals removes '\"' and '\\'' without touching real string literals", () => {
    // Pins the normalizer itself: a `'"'` char literal must vanish (it is not an unbalanced
    // string), while a genuinely truncated `"steam://` literal must still read as odd.
    expect(stripRustCharLiterals(`assert!(!v.ends_with('"'));`)).not.toContain(
      '"'
    )
    expect(
      stripRustCharLiterals(`assert!(!v.ends_with('\\''));`)
    ).not.toContain("'")
    const truncated = stripRustCharLiterals('let s = "steam://')
    expect((truncated.match(/"/g) ?? []).length % 2).toBe(1)
  })

  test('stripRustEscapes neutralises escaped quotes without laundering real findings', () => {
    // The case that made this normalizer necessary: main.rs's F-34.4.2-12 pin. Balanced Rust that
    // a bare `"`-count calls unbalanced (3) until the `\"` escape is removed.
    const pinLine = 'if trimmed.ends_with("\\" => {") {'
    expect((pinLine.match(/"/g) ?? []).length % 2).toBe(1)
    expect((stripRustEscapes(pinLine).match(/"/g) ?? []).length % 2).toBe(0)

    // Ordering proof, and the reason the pass eats `\\.` rather than `\"`. In `"\\"` the escaped
    // BACKSLASH must be consumed first; a `\"`-only pass would eat the closing delimiter instead
    // and manufacture an imbalance. Left-to-right `\\.` gets this right.
    expect((stripRustEscapes('let s = "\\\\";').match(/"/g) ?? []).length).toBe(
      2
    )

    // MUST still fail loudly. A genuinely truncated literal has no escape to remove, so it stays
    // odd — the normalizer narrows false positives, it does not blunt the guard.
    expect(
      (stripRustEscapes('let s = "steam://').match(/"/g) ?? []).length % 2
    ).toBe(1)

    // The trailing backslash of a `\`-continued literal SURVIVES escape-stripping, because `.`
    // does not match a newline — and `joinContinuedLogicalLines` consumes that surviving
    // backslash as its continuation signal. The assertion is unchanged; its REASON is not.
    //
    // This comment used to say the opening line staying odd was itself the point, on the grounds
    // that a continued literal is "indistinguishable from a stripper-truncated literal and is a
    // real finding to report". That premise was false — a continuation IS distinguishable from a
    // truncation, by exactly the backslash asserted here — and it was the written form of the bug
    // that made main.rs's app_hide message report as unbalanced. The fact held; the rationale
    // rotted. Odd-on-the-opening-PHYSICAL-line is now an intermediate state, not the verdict.
    const continued = 'let s = "first half \\\n             second half";'
    const openingLine = defined(
      stripRustEscapes(continued).split('\n')[0],
      'opening line'
    )
    expect((openingLine.match(/"/g) ?? []).length % 2).toBe(1)
    expect(openingLine.endsWith('\\')).toBe(true)
  })

  // WR-08 is now RESOLVED rather than merely predicted (34.4.1 Plan 01 post-merge gate).
  //
  // History: this self-test previously asserted the OPPOSITE — that the naive
  // `line.replace(/\/\/.*$/, '')` pass truncates a quoted `//`-bearing literal, producing an ODD
  // "-count, i.e. that guards (a)/(b) above would reject such a line. That was an honest
  // description of a real defect, deliberately pinned so the defect could not be forgotten.
  //
  // The predicted regression then arrived: Phase 34.4.1's login-window arms gave main.rs's
  // `#[cfg(test)]` fixtures six real `"https://..."` / `"http://..."` / `"file:///..."` literals
  // on CODE lines, and the naive pass cut all six in half — tripping guard (b). Per the guard's
  // own instruction ("this local pass must be reconsidered, not the assertion weakened"), the
  // stripper became string-literal-aware (`stripTrailingLineComment`), so the two tests below
  // replace the old truncation assertion:
  //   1. the literal now SURVIVES intact while its trailing comment is still dropped — the exact
  //      behaviour guards (a)/(b) need in order to be sound;
  //   2. guard (b) can still FAIL, proven with a genuinely unbalanced line. This is the
  //      falsifiability lever that the old test provided via truncation; without it, fixing the
  //      stripper would have silently converted guard (b) into an unfalsifiable no-op.
  test('self-test: a quoted steam:// literal SURVIVES stripping (EVEN "-count) while its trailing comment is still dropped', () => {
    const syntheticSource = [
      'const INVOKE_TIMEOUT: Duration = Duration::from_secs(60);',
      'const RUNGAME_PREFIX: &str = "steam://rungameid/"; // trailing note'
    ].join('\n')
    const strippedLine = defined(
      loadMainRsCode(syntheticSource).split('\n')[1],
      'stripped line'
    )
    const quoteCount = (strippedLine.match(/"/g) ?? []).length
    expect({
      quoteCount,
      literalIntact: strippedLine.includes('"steam://rungameid/"'),
      commentDropped: !strippedLine.includes('trailing note')
    }).toEqual({ quoteCount: 2, literalIntact: true, commentDropped: true })
  })

  test('self-test: a genuinely unbalanced code line still produces an ODD "-count (proves guard (b) can fail)', () => {
    const syntheticSource = [
      'const INVOKE_TIMEOUT: Duration = Duration::from_secs(60);',
      'const BROKEN: &str = "unterminated literal;'
    ].join('\n')
    const strippedLine = defined(
      loadMainRsCode(syntheticSource).split('\n')[1],
      'stripped line'
    )
    const quoteCount = (strippedLine.match(/"/g) ?? []).length
    expect(quoteCount % 2).toBe(1)
  })

  test('self-test: a synthetic multi-line r#"..."# literal is normalized away (its delimiter lines become balanced) and the line count is preserved', () => {
    const syntheticSource = [
      'const INVOKE_TIMEOUT: Duration = Duration::from_secs(60);',
      'const SCRIPT: &str = r#"',
      'console.log("a bare quote on this body line");',
      'const note = 1; // a // sequence NOT at line-start, still inside the raw string body',
      'const x = 1;',
      '"#;',
      'const AFTER: &str = "sentinel";'
    ].join('\n')
    expect(findUnbalancedQuoteLines(loadMainRsCode(syntheticSource))).toEqual(
      []
    )
    // Pins Task 1 rule 4 (newline-preserving replacement) — without it every reported `index`
    // in the real guard would shift once the literal collapsed, destroying diagnosability.
    // Deliberately NOT re-expressed through `findUnbalancedQuoteLines`: this asserts the
    // raw-string pass preserves PHYSICAL newlines, which is a different property from quote
    // balance, and logical-line count is not physical-line count once a continuation exists.
    expect(
      stripRustRawStrings(loadMainRsCode(syntheticSource)).split('\n')
    ).toHaveLength(syntheticSource.split('\n').length)
  })

  // THIS IS THE MOST IMPORTANT TEST IN THE TASK. The WR-08 block's own history comment (above)
  // warns that fixing the stripper without this lever "would have silently converted guard (b)
  // into an unfalsifiable no-op". A fix that makes the guard unfalsifiable is a FAILED fix even
  // if the suite goes green. This is NOT a duplicate of the existing "genuinely unbalanced code
  // line" self-test above — that test predates `stripRustRawStrings` entirely; this one proves
  // the NEW normalizer specifically does not neutralize the guard's ability to fail.
  test('self-test: a genuinely truncated "steam:// literal STILL produces an ODD "-count after raw-string normalization (proves guard (b) remains falsifiable)', () => {
    const syntheticSource = [
      'const INVOKE_TIMEOUT: Duration = Duration::from_secs(60);',
      'const BROKEN: &str = "steam://unterminated;'
    ].join('\n')
    const strippedLine = defined(
      stripRustRawStrings(loadMainRsCode(syntheticSource)).split('\n')[1],
      'stripped line'
    )
    const quoteCount = (stripRustCharLiterals(strippedLine).match(/"/g) ?? [])
      .length
    expect(quoteCount % 2).toBe(1)
  })

  test('self-test: an r##"..."## literal whose body contains a "# sequence is not terminated early, and following code survives', () => {
    const syntheticSource = [
      'const INVOKE_TIMEOUT: Duration = Duration::from_secs(60);',
      'const SCRIPT: &str = r##"',
      'this body line contains a "# sequence that must NOT close the literal early',
      '"##;',
      'const AFTER: &str = "sentinel";'
    ].join('\n')
    expect(findUnbalancedQuoteLines(loadMainRsCode(syntheticSource))).toEqual(
      []
    )
    // Proves the closer matched `"##`, not the body's `"#` — a premature match would have eaten
    // this trailing line along with the body. Needs the stripped TEXT, not the unbalanced list.
    expect(stripRustRawStrings(loadMainRsCode(syntheticSource))).toContain(
      'const AFTER: &str = "sentinel";'
    )
  })

  test('self-test: the zero-hash r"..." form is removed', () => {
    const syntheticSource = 'const X: &str = r"plain";'
    const stripped = stripRustRawStrings(syntheticSource)
    const quoteCount = (stripRustCharLiterals(stripped).match(/"/g) ?? [])
      .length
    expect(quoteCount % 2).toBe(0)
  })

  test('self-test: stripRustRawStrings leaves an ordinary string literal ending in r untouched ("repair", "com.gamelib.launcher")', () => {
    // Measured fact (planner finding F2): main.rs has 14 lines where an ORDINARY string literal
    // happens to end in the letter `r`, and zero real boundary-preceded `r"` raw-string openers.
    // Without the non-identifier boundary guard in Task 1, this pass would match the `r"` inside
    // `"repair"` and delete everything up to the next quote — real source between them.
    const syntheticSource = [
      '    "repair",',
      '    const KEYRING_SERVICE: &str = "com.gamelib.launcher";',
      '    const AFTER: &str = "sentinel";'
    ].join('\n')
    expect(stripRustRawStrings(syntheticSource)).toBe(syntheticSource)
  })
})
