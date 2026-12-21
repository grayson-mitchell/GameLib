/**
 * Phase 34.2 Plan 06, Task 2 (D-10, REQ-34.2-12): pins `src-tauri/src/main.rs`'s
 * `LONG_RUNNING_CHANNELS` exemption list against silent drift in EITHER
 * direction, and pins `INVOKE_TIMEOUT` at 60s so the D-10 boundary is never
 * "solved" by raising the global bound instead of exempting a specific
 * channel.
 *
 * Extends the Wave-0 config-shape convention (`tauriConf.test.ts`,
 * `tauriShellSource.test.ts`) to this specific array. All assertions run
 * against a COMMENT-STRIPPED copy of the source — the doc comment above
 * `LONG_RUNNING_CHANNELS` necessarily NAMES every channel discussed here
 * (including `getCrossoverIndex`, a member until 98.1-10, and `getWikiGameInfo`),
 * so an unfiltered match could pass on prose alone even if the real array
 * never changed.
 *
 * `getWikiGameInfo`'s exclusion is backed by a recorded measurement, not a
 * guess (Part A of this task): three representative cold-cache calls
 * (Hades, Stardew Valley, Portal 2 — real network, 2026-07-25) completed in
 * 1190ms / 957ms / 702ms, comfortably under the 60s bound — see
 * `34.2-06-SUMMARY.md` for the full record. This test's own name states
 * that decision so the reason is legible at the failure site if a future
 * change silently adds it to the exemption list.
 */
import {
  listRustTestModuleBlocks,
  readTauriShellFile,
  readTauriShellProductionSource
} from 'backend/testUtils/tauriShellSource'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  stripSourceComments,
  stripTrailingLineComment
} from '../testUtils/stripSourceComments'
import {
  findUnbalancedQuoteLines,
  joinContinuedLogicalLines,
  stripRustCharLiterals,
  stripRustEscapes,
  stripRustRawStrings
} from '../testUtils/rustQuoteBalance'
import { defined } from './helpers/defined'

const EXPECTED_LONG_RUNNING_CHANNELS = [
  'install',
  'updateGame',
  // 98.2-11 (2026-12-19): `uninstall` left this list; it is a native invoke, with no sidecar bound.
  // 98.2-22 (2026-12-20): `checkGameUpdates` left this list; it is a native invoke, with no sidecar bound.
  // 98.2-16 (2026-12-20): `refreshLibrary` left this list; it is a native invoke, with no sidecar bound.
  // 98.1 (98.1-10): `getCrossoverIndex` left this list; the Rust native router answers it.
  // 98.3 (98.3-08): `repair` left this list; the Rust native router answers it.
  // 98.4-10 (2026-12-21): `oauthCaptureLogin` left this list (it had been added at Phase 34.5 gap cycle 3, F-34.5-G6-02, plan 34.5-23,
  // for its own 300_000ms deadline against the 60s INVOKE_TIMEOUT). It is a native `app-shell` invoke now (`oauth_native::capture`), so no
  // sidecar bound applies. 94-29: humbleStartLogin and humbleReconnect left this list the same way.
  // Phase 34.5 gap cycle 6 plan 44 listed `getInstallInfo` here (gogdl over the network, closing ledger row U-34.5-16); Phase 98 (98-11)
  // removed it: the Rust native router answers it, and a native invoke has no sidecar transport bound.
  // Phase 35 plan 07 listed `openDialog` here (an OS picker has no internal deadline); Phase 98 (98-06) removed it: the Rust native
  // router answers it, and a native invoke has no sidecar transport bound.
  // Todo `2026-10-05-long-running-wine-and-sync-channels-hit-the-60s-invoke-timeout`: each of
  // these awaits a child process or a network transfer with no wall-clock ceiling of its own --
  // a Wine installer run with `wait: true`, the winetricks GUI until the user closes it, a
  // multi-hundred-MB Wine/Proton download, a runtime download+extract, and a cloud-save sync.
  'runWineCommand',
  'callTool',
  'installWineVersion',
  'downloadRuntime',
  // 98.1 (98.1-11): `syncSaves` left this list; the Rust native router answers it.
  'syncGOGSaves'
  // 98.2 (98.2-06): `launch` left this list; the Rust native router answers it.
  // 98.2 (98.2-20): `moveInstall` left this list; the Rust native router answers it.
  // (`changeInstallPath` left at Phase 98 plan 98-12: it is a native `app-shell` invoke, so no sidecar bound applies to it.)
  // 98.3 (98.3-03): `steamRemoveAllCopies` left this list; the Rust native router answers it.
  // 98.2 (98.2-01): the Rust-to-sidecar manager-hook channel left this list; the launch funnel's hooks are all Rust.
]

/**
 * Reads main.rs (or `source` if provided — the WR-08 self-tests below drive this SAME code path
 * with synthetic input rather than reimplementing the stripping algorithm) and strips comments so
 * assertions run against code only (mirrors `tauriShellSource.test.ts`'s own `loadMainRsCode`
 * helper):
 *   - drops every line whose trimmed form starts with `//` (covers `//`, `///`, `//!`)
 *   - drops a trailing `// ...` fragment from any mixed code/comment line
 *
 * Consumers of this helper's soundness: `extractLongRunningChannels()` (parses
 * `LONG_RUNNING_CHANNELS`'s string literals from the output) and the `INVOKE_TIMEOUT` literal
 * assertion below. Other Wave-0 config gates (`tauriConf.test.ts`, `tauriShellSource.test.ts`)
 * copy this exact stripper pattern, so a defect found here is worth guarding against once, here.
 */
function loadMainRsCode(source?: string): string {
  const raw = source ?? readTauriShellProductionSource()
  return stripRustLineComments(raw)
}

/**
 * Extracts the `LONG_RUNNING_CHANNELS` array's string literals from the
 * comment-stripped source.
 */
function extractLongRunningChannels(): string[] {
  const code = loadMainRsCode()
  const match = code.match(
    /const LONG_RUNNING_CHANNELS[^=]*=\s*&\[([\s\S]*?)\];/
  )
  if (!match) {
    throw new Error('LONG_RUNNING_CHANNELS array not found in main.rs')
  }
  const body = defined(match[1], 'channel list')
  return Array.from(body.matchAll(/"([^"]+)"/g)).map((m) =>
    defined(m[1], 'channel name')
  )
}

describe('loadMainRsCode comment-stripping helper (self-test)', () => {
  // The fixture this self-test depends on: a phrase that exists ONLY inside a
  // `///` doc comment in main.rs, never in code.
  //
  // Re-anchored 2026-08-23. The previous fixture ('joins this list for the
  // same library-wide') was DELETED from main.rs by commit a6223baf1 — the
  // round-1 IN-03 doc-comment correction — and this self-test went on passing
  // for entirely the wrong reason, because a phrase that no longer exists is
  // trivially absent from the stripped output. Nothing went red. That is
  // precisely the rot WR-09 predicted, caught by the presence precondition
  // below on its first run.
  const COMMENT_ONLY_PHRASE =
    'Membership is not free and is not granted on reasoning'

  test('a comment-only phrase from the D-10 doc comment is NOT present in the stripped output', () => {
    // WR-09 (gap cycle 4, fixed 2026-08-23): this test asserted ONLY the
    // absence below. That passes for the right reason today -- and would go on
    // passing for entirely the wrong reason the moment someone reworded or
    // deleted the main.rs comment, because a phrase that no longer exists is
    // trivially absent from the stripped output. A self-test whose whole job
    // is to prove the stripper works must not become a no-op on an unrelated
    // prose edit. So: pin the precondition in RAW source first.
    //
    // `loadMainRsRaw` is declared below this block but is a hoisted function
    // declaration, so calling it here is fine -- no reordering needed.
    expect(readTauriShellProductionSource()).toContain(COMMENT_ONLY_PHRASE)

    // Without correct stripping this phrase (from the D-10 doc-comment addition
    // this plan makes) would leak through and make the "array does not name an
    // unexpected channel via prose alone" property untestable.
    expect(loadMainRsCode()).not.toContain(COMMENT_ONLY_PHRASE)
  })
})

/**
 * main.rs's OWN test module text (71-19, D-10 / WR-03): the whole `#[cfg(test)] mod` blocks of
 * main.rs only, so a `#[cfg(test)]` in another shell file cannot satisfy the region lookups.
 * D-10 raw: targets Rust test text (the behavioral `timeout_for` test module).
 * Reads RAW (no comment-stripping) — `#[cfg(test)]` is an attribute, not a comment,
 * and it sits directly adjacent to doc comments in main.rs's appended test module, so running
 * `loadMainRsCode()`'s stripper over it would be pointless at best and could interact with the
 * attribute-adjacent doc-comment lines at worst. This helper is scoped to this describe block
 * only — it does not replace `loadMainRsCode()` for the exemption-list assertions above.
 */
function loadMainRsRaw(): string {
  const lines = readTauriShellFile('main.rs').split('\n')
  return listRustTestModuleBlocks(lines.join('\n'))
    .map((b) => lines.slice(b.startLine, b.endLine + 1).join('\n'))
    .join('\n')
}

/**
 * Locates the `#[cfg(test)]` region in RAW source, returning `null` if the attribute is absent.
 * The attribute itself must be located in RAW text — `#[cfg(test)]` sits directly adjacent to doc
 * comments in main.rs's appended test module, so stripping before locating would be pointless at
 * best (see `loadMainRsRaw()`'s own comment above). Shared by `hasBehavioralRustTestModule` and
 * the individual test blocks below so neither reimplements the raw-region lookup.
 */
function locateCfgTestRegionRaw(source: string): string | null {
  const cfgTestIndex = source.indexOf('#[cfg(test)]')
  if (cfgTestIndex === -1) {
    return null
  }
  return source.slice(cfgTestIndex)
}

/**
 * Applies the same per-line comment-stripping algorithm `loadMainRsCode()` uses (drop lines whose
 * trimmed form starts with `//`; strip a trailing `//...` fragment from a mixed code/comment
 * line) to an arbitrary source string. Extracted so `loadMainRsCode()` and
 * `hasBehavioralRustTestModule`'s region-counting can share one implementation instead of two
 * copies drifting apart (WR-04).
 */
function stripRustLineComments(source: string): string {
  return source
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

/**
 * Returns the BODY of the first `for <ident> in LONG_RUNNING_CHANNELS { ... }` loop in `source`,
 * or `null` if there is no such loop. The body is delimited by brace matching from the `{` that
 * opens it to its matching `}`, so the result is genuinely the loop's interior and not "some text
 * that happens to follow the loop header".
 *
 * Why brace matching and not a regex (WR-08, gap cycle 4). The obvious regex —
 * `/for\s+\w+\s+in\s+LONG_RUNNING_CHANNELS\s*\{[\s\S]*?assert_eq!\(\s*timeout_for\(/`, which is
 * what the review itself prescribed — is holed: the lazy `[\s\S]*?` happily crosses the loop's
 * CLOSING brace, so it matches a module whose loop is empty and whose only `assert_eq!` sits in a
 * later, unrelated test function. That is the same "loop that proves nothing" shape WR-08 was
 * raised about, merely reordered, so applying the prescribed fix verbatim would have left the
 * finding open while looking closed. The reordered case is pinned by a self-test below.
 *
 * Known limitation, stated rather than papered over: this counts braces without a Rust lexer, so
 * an UNBALANCED brace inside a string literal or a char literal (`"{"`, `'}'`) would mis-delimit
 * the body. Balanced ones are fine and are the common case — the real module's loop body contains
 * the format string `"expected {channel} (a LONG_RUNNING_CHANNELS member) ..."`, which nets out
 * correctly and is pinned by its own self-test. A Rust lexer is not worth building for a text
 * tripwire; if an unbalanced literal ever appears here the gate fails loudly rather than passing
 * wrongly, because a truncated body will not contain the assertion.
 */
function extractLongRunningChannelsLoopBody(source: string): string | null {
  const header = /for\s+\w+\s+in\s+LONG_RUNNING_CHANNELS\s*\{/.exec(source)
  if (header === null) {
    return null
  }

  // Index of the character just past the opening brace the header matched.
  const bodyStart = header.index + header[0].length
  let depth = 1
  for (let i = bodyStart; i < source.length; i++) {
    if (source[i] === '{') {
      depth++
    } else if (source[i] === '}') {
      depth--
      if (depth === 0) {
        return source.slice(bodyStart, i)
      }
    }
  }

  // Unterminated loop body — malformed source. Treated as "no body", which fails the gate.
  return null
}

/**
 * True if `source` contains a `#[cfg(test)]` module that genuinely exercises `timeout_for` via a
 * real `assert_eq!` call (not merely the identifier appearing somewhere in the region) and
 * asserts against `timeout_for` INSIDE a loop over `LONG_RUNNING_CHANNELS` (rather than
 * hardcoding a second duplicate list, and rather than pairing an empty loop with an unrelated
 * assertion elsewhere in the module).
 *
 * Two-step reasoning (WR-04): the `#[cfg(test)]` region is LOCATED in raw source
 * (`locateCfgTestRegionRaw`, attribute-adjacent doc comments make stripping-before-locating
 * unsafe), then everything COUNTED inside that region is comment-stripped
 * (`stripRustLineComments`) before any assertion runs. Without the second step, a region
 * consisting only of `// timeout_for ... timeout_for ...` comment lines plus a zero-assertion
 * loop satisfies a raw-text count — exactly the WR-04 counter-example this file's self-test
 * carries verbatim from the code review.
 *
 * The third condition was REPLACED in gap cycle 4 (WR-08). It used to be a region-wide
 * `/for\s+\w+\s+in\s+LONG_RUNNING_CHANNELS/` test, ANDed with the other two but INDEPENDENT of
 * them: nothing required the assertion to be inside the loop, or to concern a
 * `LONG_RUNNING_CHANNELS` member at all, so a module pairing an empty iteration with an unrelated
 * `assert_eq!(timeout_for("getGameInfo"), ...)` satisfied all three. Three conditions that each
 * hold somewhere in a region do not compose into a statement about the region's structure. The
 * loop body is now extracted (`extractLongRunningChannelsLoopBody`) and the assertion required
 * inside it, and both rearrangement orders are pinned by self-tests.
 *
 * Shared by both the real-file assertions below and this block's own self-tests, so the
 * self-tests prove the SAME logic that gates the real file can fail.
 */
function hasBehavioralRustTestModule(source: string): boolean {
  const region = locateCfgTestRegionRaw(source)
  if (region === null) {
    return false
  }
  const strippedRegion = stripRustLineComments(region)
  // The `\s*` spans newlines (no `s` flag needed — `\s` already matches `\n`), which is required
  // because the real module's loop body uses the multi-line
  // `assert_eq!(\n    timeout_for(channel),\n    None,\n    ...\n);` form.
  const hasRealAssertion = /assert_eq!\(\s*timeout_for\(/.test(strippedRegion)
  const timeoutForRefs = strippedRegion.match(/timeout_for/g) ?? []
  const loopBody = extractLongRunningChannelsLoopBody(strippedRegion)
  const assertsInsideTheLoop =
    loopBody !== null && /assert_eq!\(\s*timeout_for\(/.test(loopBody)
  return hasRealAssertion && timeoutForRefs.length >= 2 && assertsInsideTheLoop
}

/**
 * Pins the existence of `src-tauri/src/main.rs`'s `#[cfg(test)]` behavioral test module (Phase
 * 34.2 gap cycle 3, plan 22) from the JS side. This project's CI runs no cargo step at all
 * (`.github/workflows/*.yml` contains neither `cargo test` nor `cargo check`), so without this
 * gate the Rust module could be deleted and NOTHING automated would notice — the same class of
 * silent-deletion risk WR-01 closed for the sidecar containment tripwires elsewhere in this gap
 * cycle. A human must still actually RUN the Rust tests: `cd src-tauri && cargo test`.
 */
describe('REQ-34.2-14 main.rs #[cfg(test)] behavioral test module is present (pinned from JS since CI runs no cargo step)', () => {
  test('main.rs contains a #[cfg(test)] attribute', () => {
    expect(locateCfgTestRegionRaw(loadMainRsRaw())).not.toBeNull()
  })

  test('the #[cfg(test)] region contains a real assert_eq! against timeout_for, not merely the identifier', () => {
    const region = locateCfgTestRegionRaw(loadMainRsRaw())
    expect(region).not.toBeNull()
    const strippedRegion = stripRustLineComments(region as string)
    expect(strippedRegion).toMatch(/assert_eq!\(\s*timeout_for\(/)
    const timeoutForRefs = strippedRegion.match(/timeout_for/g) ?? []
    expect(timeoutForRefs.length).toBeGreaterThanOrEqual(2)
  })

  test('the #[cfg(test)] region asserts against timeout_for INSIDE a loop over LONG_RUNNING_CHANNELS, not merely somewhere in the same module', () => {
    const region = locateCfgTestRegionRaw(loadMainRsRaw())
    expect(region).not.toBeNull()
    const strippedRegion = stripRustLineComments(region as string)

    // WR-08: this used to assert only that the loop header appeared somewhere in the region,
    // which says nothing about what the loop does. Extract the body and assert on its contents.
    const loopBody = extractLongRunningChannelsLoopBody(strippedRegion)
    expect(loopBody).not.toBeNull()
    expect(loopBody as string).toMatch(/assert_eq!\(\s*timeout_for\(/)
  })

  test('the full gate (all three conditions together) matches the real main.rs', () => {
    expect(hasBehavioralRustTestModule(loadMainRsRaw())).toBe(true)
  })

  // Self-test (mirrors gameDetailsImportGate.test.ts's own Gate-2 self-test convention): proves
  // this gate can actually FAIL, against a synthetic source lacking #[cfg(test)] entirely —
  // without this, the gate above is another assertion nobody has proven can fail, which is
  // precisely the WR-01 failure mode this gap cycle is closing elsewhere.
  test('self-test: a synthetic source lacking #[cfg(test)] does NOT match the gate', () => {
    const syntheticSource = [
      'fn timeout_for(channel: &str) -> Option<Duration> {',
      '    if LONG_RUNNING_CHANNELS.contains(&channel) { None } else { Some(INVOKE_TIMEOUT) }',
      '}',
      '// no test module below — timeout_for is mentioned above but never in a #[cfg(test)] region'
    ].join('\n')
    expect(hasBehavioralRustTestModule(syntheticSource)).toBe(false)
  })

  // Second self-test: a #[cfg(test)] module present but referencing timeout_for only once, and
  // never iterating LONG_RUNNING_CHANNELS, must also fail — proves the gate is not satisfied by
  // the attribute's mere presence.
  test('self-test: a #[cfg(test)] module that exists but does not exercise timeout_for or iterate LONG_RUNNING_CHANNELS does NOT match the gate', () => {
    const syntheticSource = [
      '#[cfg(test)]',
      'mod tests {',
      '    use super::*;',
      '    #[test]',
      '    fn placeholder() {',
      '        assert_eq!(timeout_for("install"), None);',
      '    }',
      '}'
    ].join('\n')
    expect(hasBehavioralRustTestModule(syntheticSource)).toBe(false)
  })

  // Third self-test (WR-04 counter-example, carried VERBATIM from
  // 34.2-REVIEW-GAP-CYCLE-3.md's WR-04 finding): a module consisting only of two COMMENT
  // mentions of `timeout_for` and a zero-assertion iteration loop satisfies the CURRENT
  // (unmodified) raw-count predicate, because comments inside the region are never stripped
  // before counting. This is the RED proof for this task: it MUST fail against today's
  // predicate, then pass once the predicate is corrected to require a real `assert_eq!`.
  test('self-test: WR-04 counter-example — comment-only timeout_for mentions plus a zero-assertion loop does NOT match the gate', () => {
    const vacuousModule = [
      '#[cfg(test)]',
      'mod tests {',
      '    // timeout_for ... timeout_for ...',
      '    #[test] fn noop() { for _c in LONG_RUNNING_CHANNELS {} }',
      '}'
    ].join('\n')
    expect(hasBehavioralRustTestModule(vacuousModule)).toBe(false)
  })

  // Fourth self-test (WR-08 counter-example, gap cycle 4). An assertion in one test function plus
  // an EMPTY loop in another satisfied all three of the old predicate's conditions, because none
  // of them related the assertion to the loop.
  //
  // NOT carried verbatim from 34.2-REVIEW-GAP-CYCLE-4.md, and the reason matters. The review's
  // literal example carries ONE `timeout_for` reference, so it fails the old predicate on the
  // `>= 2` count — not on the structural hole the finding is about. Pasting it in would have
  // produced a self-test that passes against the OLD predicate too: a "RED proof" proving
  // nothing, which is the same defect class as the finding it claims to close. A second
  // reference, which any real test module would have, exposes the actual hole. Measured: the old
  // predicate returns TRUE for this input.
  test('self-test: WR-08 counter-example — an assertion OUTSIDE the loop plus an empty loop does NOT match the gate', () => {
    const rearranged = [
      '#[cfg(test)]',
      'mod tests {',
      '    #[test] fn a() { assert_eq!(timeout_for("getGameInfo"), Some(INVOKE_TIMEOUT)); }',
      '    #[test] fn c() { assert_eq!(timeout_for("install"), None); }',
      '    #[test] fn b() { for _c in LONG_RUNNING_CHANNELS {} }',
      '}'
    ].join('\n')
    expect(hasBehavioralRustTestModule(rearranged)).toBe(false)
  })

  // Fifth self-test: the SAME counter-example with the loop moved FIRST. This is the case the
  // review's own prescribed regex
  // (`...LONG_RUNNING_CHANNELS\s*\{[\s\S]*?assert_eq!\(\s*timeout_for\(`) ACCEPTS — measured —
  // because the lazy quantifier walks straight past the loop's closing brace to the assertion in
  // a later function. Applying that regex verbatim would have closed WR-08 in appearance only, so
  // the ordering is pinned in both directions rather than in the one the review happened to
  // write. The old predicate returns TRUE for this input as well.
  test('self-test: WR-08 counter-example REVERSED — an empty loop FIRST and the unrelated assertions after does NOT match the gate either', () => {
    const rearrangedReversed = [
      '#[cfg(test)]',
      'mod tests {',
      '    #[test] fn b() { for _c in LONG_RUNNING_CHANNELS {} }',
      '    #[test] fn a() { assert_eq!(timeout_for("getGameInfo"), Some(INVOKE_TIMEOUT)); }',
      '    #[test] fn c() { assert_eq!(timeout_for("install"), None); }',
      '}'
    ].join('\n')
    expect(hasBehavioralRustTestModule(rearrangedReversed)).toBe(false)
  })

  // Sixth self-test, the POSITIVE control for the two above. Without it, a brace matcher that
  // returned `null` unconditionally would pass every negative case and look like a tightening.
  // The body here carries the same multi-line assert_eq! and the same BALANCED `{channel}`
  // format-string braces as the real module, which is the case the brace matcher must survive —
  // a naive matcher stopping at the first `}` would truncate the body before the assertion.
  test('self-test (positive control): a loop whose body DOES assert, with balanced format-string braces, matches the gate', () => {
    const genuine = [
      '#[cfg(test)]',
      'mod tests {',
      '    #[test]',
      '    fn every_member_is_exempt() {',
      '        for channel in LONG_RUNNING_CHANNELS {',
      '            assert_eq!(',
      '                timeout_for(channel),',
      '                None,',
      '                "expected {channel} (a LONG_RUNNING_CHANNELS member) to wait indefinitely"',
      '            );',
      '        }',
      '        // Mirrors the real module: a non-member assertion after the loop, which is also',
      '        // what supplies the SECOND `timeout_for` reference the count condition requires.',
      '        assert_eq!(timeout_for("getGameSettings"), Some(INVOKE_TIMEOUT));',
      '    }',
      '}'
    ].join('\n')
    expect(hasBehavioralRustTestModule(genuine)).toBe(true)

    // And the body really was delimited at the loop's own closing brace, not at the end of the
    // module: the enclosing `fn`'s closing brace must NOT be inside it.
    const body = extractLongRunningChannelsLoopBody(genuine) as string
    expect(body).toContain('assert_eq!')
    expect(body).toContain('{channel}')
    // A correctly delimited body is brace-BALANCED (here: the one pair from `{channel}`). A
    // matcher that stopped at the first `}` would leave an unmatched `{`; one that ran to the end
    // of the module would carry the enclosing fn's and mod's unmatched `}`s.
    expect(body.split('{').length - 1).toBe(body.split('}').length - 1)
  })
})

describe('REQ-34.2-12 main.rs LONG_RUNNING_CHANNELS exemption list (D-10)', () => {
  // 98.1 (98.1-11): `syncSaves` is a native channel now, so no sidecar transport bound applies to a sync.
  test('98.1-11 syncSaves is NOT a member — it is a native channel, not a sidecar invoke', () => {
    expect(extractLongRunningChannels()).not.toContain('syncSaves')
  })

  // 98.1 (98.1-10): `getCrossoverIndex`, added here by REQ-34.2-12 / D-10, is a native channel now; a native invoke
  // never reaches `timeout_for`, so the entry went with the TypeScript handler.
  test('98.1-10 getCrossoverIndex is NOT a member — it is a native channel, not a sidecar invoke', () => {
    expect(extractLongRunningChannels()).not.toContain('getCrossoverIndex')
  })

  // 98.2-11: five until `uninstall` went native. 98.2-16: four until `refreshLibrary` did. 98.2-22: three until
  // `checkGameUpdates` did.
  // The five that were present before gap cycle 1 added `repair` and `readConfig`.
  test('REQ-34.2-12 the two remaining members that predate the gap-cycle-1 additions survive', () => {
    const channels = extractLongRunningChannels()
    for (const member of ['install', 'updateGame']) {
      expect(channels).toContain(member)
    }
  })

  // REQ-34.2-12 added `repair` here (a real GOG/Epic repair routinely exceeds the 60s bound, CR-01). 98.3-08: it is native.
  test('98.3-08 repair is NOT a member — it is a native invoke, so no sidecar bound applies', () => {
    expect(extractLongRunningChannels()).not.toContain('repair')
  })

  test('98.2-20 moveInstall is NOT a member — it is a native invoke, so no sidecar bound applies', () => {
    expect(extractLongRunningChannels()).not.toContain('moveInstall')
  })

  test('Phase 98 (98-12) changeInstallPath is NOT a member — it is a native app-shell invoke, not a sidecar invoke', () => {
    expect(extractLongRunningChannels()).not.toContain('changeInstallPath')
  })

  test('98.3-03 steamRemoveAllCopies is NOT a member — it is a native invoke, so no sidecar bound applies', () => {
    expect(extractLongRunningChannels()).not.toContain('steamRemoveAllCopies')
  })

  // Phase 91.2 (91.2-06, gap 3): `readConfig` is a native `legendary` channel, so it no longer reaches the sidecar and has no
  // sidecar bound to be exempt from. Its refresh is bounded by the crate's idle bound (D-51) instead.
  test('91.2-06 readConfig is NOT a member — it is a native channel, not a sidecar invoke', () => {
    expect(extractLongRunningChannels()).not.toContain('readConfig')
  })

  test('REQ-34.2-12 the exemption list is EXACTLY the expected set (guards both silent widening and silent narrowing)', () => {
    const channels = extractLongRunningChannels()
    expect(new Set(channels)).toEqual(new Set(EXPECTED_LONG_RUNNING_CHANNELS))
    expect(channels).toHaveLength(EXPECTED_LONG_RUNNING_CHANNELS.length)
  })

  test('REQ-34.2-12 INVOKE_TIMEOUT is still Duration::from_secs(60) — the exemption is not achieved by raising the global bound', () => {
    expect(loadMainRsCode()).toContain(
      'const INVOKE_TIMEOUT: Duration = Duration::from_secs(60);'
    )
  })

  test('REQ-34.2-12 getWikiGameInfo is NOT exempted — the 2026-07-25 cold-cache measurement (1190ms/957ms/702ms) stayed comfortably under the 60s bound', () => {
    expect(extractLongRunningChannels()).not.toContain('getWikiGameInfo')
  })

  test('oauthCaptureLogin is NOT a member (98.4-10: it is a native invoke, with no sidecar bound); 94-29 removed the two native Humble login channels', () => {
    const channels = extractLongRunningChannels()
    expect(channels).not.toContain('oauthCaptureLogin')
    expect(channels.filter((c) => c.startsWith('humble'))).toEqual([])
    // Native: the contract lists it as a native invoke, so the relay never forwards it and the bound it escaped never applied.
    const manifest = JSON.parse(
      readFileSync(
        join(__dirname, '../../common/types/ipc/nativeChannels.json'),
        'utf-8'
      )
    ) as { channels: Record<string, { kind: string; slice: string }> }
    expect(manifest.channels['oauthCaptureLogin']).toEqual(
      expect.objectContaining({ kind: 'invoke', slice: 'app-shell' })
    )
  })

  test.each([
    'runWineCommand',
    'callTool',
    'installWineVersion',
    'downloadRuntime',
    'syncGOGSaves'
  ])(
    '2026-10-05 %s is a member -- it awaits a process or transfer with no ceiling of its own',
    (channel) => {
      expect(extractLongRunningChannels()).toContain(channel)
    }
  )

  test('2026-10-05 addToSteam is NOT exempted -- it is a wiki lookup plus a handful of small artwork downloads; a rejection is handled at the call site instead', () => {
    expect(extractLongRunningChannels()).not.toContain('addToSteam')
  })
})

/**
 * WR-08: `loadMainRsCode()`'s `.replace(/\/\/.*$/, '')` has no string-literal awareness. `main.rs`
 * is safe today only because every `steam://` / `https://` occurrence sits on a line that starts
 * with `//` and is dropped wholesale — the moment a code line gains a literal such as
 * `"steam://rungameid/"`, the stripper truncates it and `extractLongRunningChannels()` /
 * the `INVOKE_TIMEOUT` literal assertion above would fail or, worse, silently match a truncated
 * body. This helper is also the exact pattern other Wave-0 config gates
 * (`tauriConf.test.ts`, `tauriShellSource.test.ts`) copy, so the guard is worth carrying here
 * rather than attempting a correct Rust lexer in a config gate.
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

/**
 * Standing guard (Phase 34.5 gap cycle 3, plan 34.5-23, Task 3): closes the class of defect
 * F-34.5-G6-02 diagnosed, not just today's three named channels. The invariant this pins:
 * **a channel whose sidecar handler carries its own wall-clock deadline longer than
 * `INVOKE_TIMEOUT` must appear in `LONG_RUNNING_CHANNELS`.** Without this, a NINTH channel with
 * the same shape could be added tomorrow and the exact silent-drop defect this cycle just spent
 * two blocking live-gate failures diagnosing would recur unnoticed — three fully green suites
 * (3279, 3387, 3447 tests) already coexisted with every blocking defect this phase has found, so
 * "the suite is green" is deliberately never treated as proof on its own; this guard exists
 * specifically so IT can go red on the next occurrence.
 *
 * `DEADLINE_CONSTANT_TABLE` is a declared, explicit table (channel name -> the source file/
 * constant that bounds it) rather than a scan, per the plan's own scope. It held `oauthCaptureLogin` -> `DEFAULT_DEADLINE_MS`
 * (`oauthLoginCapture.ts`) until 98.4-10 made that channel native (its 300_000ms deadline is `gamelib_app::oauth_capture`'s, and a native
 * invoke has no relay bound), leaving the table EMPTY: no sidecar handler carries a deadline of its own. It named
 * `humbleStartLogin`/`humbleReconnect` -> `LOGIN_WATCH_TIMEOUT_MS` (`humble/user.ts`) too (34.5-22 Task 2's
 * recurrence count) until 94-29 made both native.
 */
const DEADLINE_CONSTANT_TABLE: Array<{
  channel: string
  sourcePath: string
  constantName: string
}> = [
  // 98.4-10: the `oauthCaptureLogin` row (-> `DEFAULT_DEADLINE_MS`, `oauthLoginCapture.ts`) is gone: the channel is native.
  // 94-29: the `humbleStartLogin` and `humbleReconnect` rows (-> `LOGIN_WATCH_TIMEOUT_MS`, `humble/user.ts`) are gone:
  // both are native invokes with no sidecar bound.
]

/**
 * Parses a `const NAME = EXPR` (or `export const NAME = EXPR`, optionally type-annotated)
 * numeric-millisecond constant out of already comment-stripped `source` text. Reuses this
 * suite's existing shared `stripSourceComments`/`stripTrailingLineComment` helpers (grep-gate
 * hygiene, per this task's own instruction) rather than a fresh copy — a bare `grep -c` against
 * an un-stripped file would let Task 1's justifying prose (which names every constant discussed
 * here) satisfy the parse on comment text alone.
 *
 * `EXPR` is restricted to digits, underscores (Rust/TS numeric separators, stripped before
 * evaluation), whitespace and `+ - * / ( )` before being evaluated — this is a narrow arithmetic
 * evaluator for trusted first-party source, not a general expression parser, and rejects
 * anything outside that character set rather than risk evaluating unexpected code.
 */
function parseMsConstantFromSource(
  source: string,
  constantName: string
): number {
  const stripped = stripSourceComments(source)
    .split('\n')
    .map(stripTrailingLineComment)
    .join('\n')
  const pattern = new RegExp(
    `const\\s+${constantName}(?:\\s*:\\s*\\w+)?\\s*=\\s*([^\\n;]+)`
  )
  const match = stripped.match(pattern)
  if (!match) {
    throw new Error(`${constantName} not found in the given source`)
  }
  const expr = defined(match[1], 'constant expression').trim().replace(/_/g, '')
  if (!/^[\d\s*+\-/().]+$/.test(expr)) {
    throw new Error(
      `${constantName}'s expression "${expr}" contains characters outside the allowed numeric-arithmetic set`
    )
  }
  // expr is validated above to be numeric arithmetic only; line 672's regex gate is what
  // makes it safe.
  // eslint-disable-next-line @typescript-eslint/no-implied-eval
  const value = Function(`"use strict"; return (${expr});`)() as unknown
  if (typeof value !== 'number' || Number.isNaN(value)) {
    throw new Error(
      `${constantName}'s expression "${expr}" did not evaluate to a number`
    )
  }
  return value
}

function parseMsConstantFromFile(
  sourcePath: string,
  constantName: string
): number {
  return parseMsConstantFromSource(
    readFileSync(sourcePath, 'utf-8'),
    constantName
  )
}

/** Parses `INVOKE_TIMEOUT`'s seconds literal from `main.rs` and returns it in milliseconds. */
function extractInvokeTimeoutMs(): number {
  const code = loadMainRsCode()
  const match = code.match(
    /const INVOKE_TIMEOUT: Duration = Duration::from_secs\((\d+)\)/
  )
  if (!match) {
    throw new Error('INVOKE_TIMEOUT literal not found in main.rs')
  }
  return Number(match[1]) * 1000
}

/**
 * The invariant itself, factored so both the real-file test and the self-tests below drive the
 * SAME logic (WR-04 pattern) rather than two copies drifting apart. Throws naming the first
 * offending channel; asserts nothing on its own (callers wrap in `expect(...).not.toThrow()` /
 * `.toThrow(...)`).
 */
function assertDeadlinesAreExempted(
  rows: Array<{ channel: string; deadlineMs: number }>,
  longRunningChannels: string[],
  invokeTimeoutMs: number
): void {
  for (const row of rows) {
    if (
      row.deadlineMs > invokeTimeoutMs &&
      !longRunningChannels.includes(row.channel)
    ) {
      throw new Error(
        `${row.channel}'s internal deadline (${row.deadlineMs}ms) exceeds INVOKE_TIMEOUT ` +
          `(${invokeTimeoutMs}ms) but is absent from LONG_RUNNING_CHANNELS`
      )
    }
  }
}

describe('F-34.5-G6-02 standing guard: a channel whose internal deadline exceeds INVOKE_TIMEOUT must be a LONG_RUNNING_CHANNELS member', () => {
  test('deadline longer than INVOKE_TIMEOUT implies membership of LONG_RUNNING_CHANNELS, for every row in DEADLINE_CONSTANT_TABLE', () => {
    const invokeTimeoutMs = extractInvokeTimeoutMs()
    const longRunningChannels = extractLongRunningChannels()
    const rows = DEADLINE_CONSTANT_TABLE.map((row) => ({
      channel: row.channel,
      deadlineMs: parseMsConstantFromFile(row.sourcePath, row.constantName)
    }))

    // 98.4-10: the table is empty (no sidecar handler carries a deadline), so there is nothing to bound; the self-tests below keep the
    // guard's own logic honest, and a row added later must still exceed the bound or this loop fails it.
    expect(DEADLINE_CONSTANT_TABLE).toEqual([])
    // Non-vacuous: every row's real deadline genuinely exceeds the bound (otherwise this test
    // would pass even if the throw-on-violation logic below were deleted entirely).
    for (const row of rows) {
      expect(row.deadlineMs).toBeGreaterThan(invokeTimeoutMs)
    }

    expect(() =>
      assertDeadlinesAreExempted(rows, longRunningChannels, invokeTimeoutMs)
    ).not.toThrow()
  })

  // Self-test (WR-08 style): proves the guard can actually FAIL. A synthetic channel with a
  // 300_000ms deadline, absent from LONG_RUNNING_CHANNELS, must trip the assertion and name the
  // channel in its failure message -- a guard that has never been shown to fail is not a guard
  // (this file's own header comment on the class of defect this phase's fully-green suites kept
  // missing).
  test('self-test: a synthetic 300_000ms-deadline channel absent from LONG_RUNNING_CHANNELS trips the guard', () => {
    const rows = [{ channel: 'probeChannel', deadlineMs: 300_000 }]
    const longRunningChannelsWithoutProbe = extractLongRunningChannels() // real list, does not contain 'probeChannel'

    expect(() =>
      assertDeadlinesAreExempted(rows, longRunningChannelsWithoutProbe, 60_000)
    ).toThrow(/probeChannel/)
  })

  // Second self-test: the SAME synthetic channel, once added to the exemption list, no longer
  // trips the guard -- proves the assertion is checking real membership, not merely "some list
  // was non-empty".
  test('self-test: the same synthetic channel does NOT trip the guard once added to LONG_RUNNING_CHANNELS', () => {
    const rows = [{ channel: 'probeChannel', deadlineMs: 300_000 }]
    const longRunningChannelsWithProbe = [
      ...extractLongRunningChannels(),
      'probeChannel'
    ]

    expect(() =>
      assertDeadlinesAreExempted(rows, longRunningChannelsWithProbe, 60_000)
    ).not.toThrow()
  })

  // Third self-test: a deadline at or below INVOKE_TIMEOUT never trips the guard even when
  // absent from the exemption list -- proves the ">" comparison is real, not a channel-name-only
  // check.
  test('self-test: a deadline at or below INVOKE_TIMEOUT never trips the guard, even when absent from LONG_RUNNING_CHANNELS', () => {
    const rows = [{ channel: 'probeChannel', deadlineMs: 60_000 }]
    const longRunningChannelsWithoutProbe = extractLongRunningChannels()

    expect(() =>
      assertDeadlinesAreExempted(rows, longRunningChannelsWithoutProbe, 60_000)
    ).not.toThrow()
  })

  test('parseMsConstantFromSource ignores a comment-only mention and reads only the real declaration', () => {
    const syntheticSource = [
      '// FAKE_DEADLINE_MS = 999_000 -- a comment naming a value that must NOT be read',
      'const FAKE_DEADLINE_MS = 300_000'
    ].join('\n')
    expect(parseMsConstantFromSource(syntheticSource, 'FAKE_DEADLINE_MS')).toBe(
      300_000
    )
  })

  test('parseMsConstantFromSource evaluates a multiplication expression (mirrors LOGIN_WATCH_TIMEOUT_MS = 10 * 60_000)', () => {
    const syntheticSource = 'export const FAKE_DEADLINE_MS = 10 * 60_000'
    expect(parseMsConstantFromSource(syntheticSource, 'FAKE_DEADLINE_MS')).toBe(
      600_000
    )
  })

  test('parseMsConstantFromSource rejects an expression containing characters outside the allowed numeric-arithmetic set', () => {
    const syntheticSource = 'const FAKE_DEADLINE_MS = someFunctionCall(300_000)'
    expect(() =>
      parseMsConstantFromSource(syntheticSource, 'FAKE_DEADLINE_MS')
    ).toThrow(/outside the allowed numeric-arithmetic set/)
  })
})
