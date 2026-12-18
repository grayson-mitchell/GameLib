/**
 * Phase 34 gap-closure suite (Plan 34-10) covering code-review findings WR-01 and WR-03
 * against `src-tauri/src/main.rs`. This extends the Wave-0 config-shape convention
 * (cargoFeatures.test.ts, tauriConf.test.ts) to the Rust shell source itself.
 *
 * WR-01: `use_dev_sidecar()` must not have a release-reachable env-var escape hatch into
 * `Command::new("node")` — it must reduce to `cfg!(debug_assertions)` alone.
 * WR-03: the sidecar child process must be explicitly killed and reaped on app exit
 * (`RunEvent::Exit`), not just held alive via an unused `_child` field.
 *
 * All assertions run against a COMMENT-STRIPPED copy of the source. main.rs's doc comments
 * quote the exact strings under assertion (e.g. the WR-01 doc comment literally contains
 * "GAMELIB_SIDECAR_ENTRY", and the WR-03 field comment contains "the child is not reaped"),
 * so an unfiltered grep/match would be self-satisfying and could pass on prose alone even if
 * the real code never changed.
 */
import {
  classifyCfgTestAttr,
  isExcludedShellFile,
  listRustTestModuleBlocks,
  listTauriShellSourceFiles,
  GENERATED_MODULES,
  HUMBLE_LOGIN_OPEN_STEPS,
  listStepLinkageProblems,
  PRE_SPLIT_SIBLING_MODULES,
  readHandlerBody,
  readHandlerBodyWithSteps,
  readMacosEpicEmbedSource,
  readTauriShellFile,
  readTauriShellProductionFile,
  readTauriShellProductionSource,
  readTauriShellSource,
  readTopLevelFnBody,
  readTopLevelFnStatements,
  stripRustTestModules
} from 'backend/testUtils/tauriShellSource'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  normalizeSourceWhitespace,
  stripSourceComments,
  stripTrailingLineComment
} from '../testUtils/stripSourceComments'
import { defined } from './helpers/defined'

const CAPABILITIES_PATH = join(
  __dirname,
  '..',
  '..',
  '..',
  'src-tauri',
  'capabilities',
  'default.json'
)

/**
 * Reads main.rs (or `source` if provided — the self-tests below drive this SAME code path
 * with synthetic input rather than reimplementing the stripping algorithm) and strips
 * comments so assertions run against code only. Two-stage order:
 *   1. `stripSourceComments` (shared util, `../testUtils/stripSourceComments`) FIRST — this
 *      removes `/* ... *\/` block comments, whose interior lines do NOT themselves start with
 *      a comment marker and therefore survive a line-prefix-only filter entirely. This stage
 *      is now LOAD-BEARING: Phase 34.3 Plan 07 adds positive-existence assertions (e.g.
 *      `fn clipboard_text_arg`) whose exact tokens also appear in main.rs's own prose (this
 *      file's pre-existing WR-03 gate has the identical property for `RunEvent::Exit` /
 *      `.kill()` / `try_state::<Arc<SidecarState>>`), so a block comment merely NAMING one of
 *      these tokens must not satisfy the gate.
 *   2. THEN a LOCAL trailing-`//` pass on that output — `stripSourceComments`'s own docstring
 *      directs callers needing trailing-comment stripping to layer its
 *      `stripTrailingLineComment` helper here. This drops:
 *        - every line whose trimmed form starts with `//` (covers `//`, `///`, `//!`)
 *        - a trailing `// ...` fragment from any mixed code/comment line
 * This stripping exists because main.rs's doc comments quote the very strings under
 * assertion below — without it, every "does NOT contain X" test could pass vacuously
 * against a comment that merely mentions X was removed, and every "DOES contain X" test
 * could pass vacuously against a comment that merely describes X.
 *
 * WR-08 (resolved in 34.4.1): stage 2 was a naive `/\/\/.*$/` replace, accepted on the premise
 * that no assertion here matched a `//`-bearing string literal. Phase 34.4.1's login-window
 * arms broke that premise — main.rs's `#[cfg(test)]` fixtures now assert on real
 * `"https://..."` / `"file:///..."` URLs. Per that guard's own instruction the local pass was
 * reconsidered, not the assertion weakened: it is now the string-literal-aware
 * `stripTrailingLineComment`, which cuts only at a `//` found OUTSIDE a quoted string.
 */
function loadMainRsCode(source?: string): string {
  const raw = source ?? readTauriShellProductionSource()
  return stripSourceComments(raw)
    .split('\n')
    .filter((line) => !line.trim().startsWith('//'))
    .map(stripTrailingLineComment)
    .join('\n')
}

/**
 * End offset (exclusive, just past the closing `}`) of the column-0 fn starting at `start` in
 * `code` (Phase 71 D-10): replaces the old "next `#[cfg(target_os = "macos")]`" bound, which
 * ran into whatever item followed in the combined text and so depended on file order. Delegates
 * to `readTopLevelFnBody` so a missing, duplicated or near-empty fn fails loudly.
 */
function fnEndAfter(code: string, start: number): number {
  const name = /^(?:pub\(crate\) )?fn (\w+)/.exec(code.slice(start))
  if (!name) throw new Error('fnEndAfter: start is not at a fn definition')
  readTopLevelFnBody(code, name[1] ?? '', 1)
  const close = code.indexOf('\n}\n', start)
  if (close < 0) throw new Error(`fnEndAfter: ${name[1]} is unterminated`)
  return close + 2
}

/**
 * Body of the `rpc_humble_login_open` handler (Phase 71 D-10): the dispatcher arm is a one-line
 * call, the body lives in `login_window/humble_open.rs`. `readHandlerBody` throws when the fn is
 * missing, duplicated or near-empty, so a pin over this body cannot pass on an empty slice. The arm
 * is the handler with each named step's statements (`HUMBLE_LOGIN_OPEN_STEPS`) spliced in at its
 * call (quick 261111-buh), so ordering pins read across the call sequence as they did before the
 * split.
 */
function humbleLoginOpenHandlerBody(code: string): string {
  return readHandlerBodyWithSteps(
    code,
    'humble_login_open',
    HUMBLE_LOGIN_OPEN_STEPS
  )
}

describe('rpc_humble_login_open named steps (quick 261111-buh)', () => {
  const rust = (...lines: string[]): string => lines.join('\n')
  const handlerFn = (...calls: string[]): string =>
    rust(
      'pub(crate) fn rpc_x(args: &[Value]) -> Result<Value, String> {',
      ...calls.map((c) => `    ${c}();`),
      '    Ok(Value::Null)',
      '}'
    )
  const stepFn = (name: string): string =>
    rust(`fn ${name}() {`, '    a();', '    b();', '    c();', '}')
  const STEPS = ['step_one', 'step_two']
  const clean = rust(
    handlerFn('step_one', 'step_two'),
    stepFn('step_one'),
    stepFn('step_two')
  )

  test('the real handler calls every step exactly once, from nowhere else, in list order', () => {
    expect(HUMBLE_LOGIN_OPEN_STEPS.length).toBeGreaterThan(0)
    expect(
      listStepLinkageProblems(
        loadMainRsCode(),
        'humble_login_open',
        HUMBLE_LOGIN_OPEN_STEPS
      )
    ).toEqual([])
  })

  test("every step's statements appear in the spliced handler body", () => {
    const code = loadMainRsCode()
    const body = humbleLoginOpenHandlerBody(code)
    for (const step of HUMBLE_LOGIN_OPEN_STEPS) {
      expect(body).toContain(readTopLevelFnStatements(code, step))
    }
  })

  test('RED proof: a clean synthetic source reports no problems', () => {
    expect(listStepLinkageProblems(clean, 'x', STEPS)).toEqual([])
  })

  test('RED proof: calls out of list order are reported', () => {
    const src = rust(
      handlerFn('step_two', 'step_one'),
      stepFn('step_one'),
      stepFn('step_two')
    )
    const problems = listStepLinkageProblems(src, 'x', STEPS)
    expect(problems.length).toBeGreaterThan(0)
    expect(problems.join('\n')).toContain('step_one')
  })

  test('RED proof: a step defined but never called is reported', () => {
    const src = rust(
      handlerFn('step_one'),
      stepFn('step_one'),
      stepFn('step_two')
    )
    const problems = listStepLinkageProblems(src, 'x', STEPS)
    expect(problems.length).toBeGreaterThan(0)
    expect(problems.join('\n')).toContain('step_two')
  })

  test('RED proof: a step called twice is reported', () => {
    const src = rust(
      handlerFn('step_one', 'step_two', 'step_two'),
      stepFn('step_one'),
      stepFn('step_two')
    )
    const problems = listStepLinkageProblems(src, 'x', STEPS)
    expect(problems.length).toBeGreaterThan(0)
    expect(problems.join('\n')).toContain('step_two')
  })

  test('RED proof: a step also called from another fn is reported', () => {
    const src = rust(
      clean,
      'fn other() {',
      '    step_one();',
      '    d();',
      '    e();',
      '}'
    )
    const problems = listStepLinkageProblems(src, 'x', STEPS)
    expect(problems.length).toBeGreaterThan(0)
    expect(problems.join('\n')).toContain('step_one')
  })

  test('RED proof: a step that is not defined is reported', () => {
    const src = rust(handlerFn('step_one', 'step_two'), stepFn('step_one'))
    const problems = listStepLinkageProblems(src, 'x', STEPS)
    expect(problems.length).toBeGreaterThan(0)
    expect(problems.join('\n')).toContain('step_two')
  })

  test('splicer: a vertical-signature step lands between its neighbours, signature dropped', () => {
    const src = rust(
      'pub(crate) fn rpc_x(args: &[Value]) -> Result<Value, String> {',
      '    pre();',
      '    step_one();',
      '    post();',
      '}',
      'fn step_one(',
      '    x: u8,',
      ') {',
      '    s1();',
      '    s2();',
      '    s3();',
      '}'
    )
    const spliced = readHandlerBodyWithSteps(src, 'x', ['step_one'])
    expect(spliced).not.toContain('x: u8')
    expect(spliced.indexOf('pre();')).toBeGreaterThanOrEqual(0)
    expect(spliced.indexOf('pre();')).toBeLessThan(spliced.indexOf('s1();'))
    expect(spliced.indexOf('s3();')).toBeLessThan(spliced.indexOf('post();'))
  })

  test('splicer: a lone handler with no step fns is returned unchanged', () => {
    const src = rust(handlerFn('a', 'b'))
    expect(readHandlerBodyWithSteps(src, 'x', STEPS)).toBe(
      readHandlerBody(src, 'x')
    )
  })
})

describe('loadMainRsCode comment-stripping helper (self-test)', () => {
  test('a comment-only phrase from main.rs is NOT present in the stripped output', () => {
    // Without correct stripping this phrase (from the pre-fix _child field doc comment)
    // would leak through and make the WR-03 "_child is gone" assertion vacuously pass.
    expect(loadMainRsCode()).not.toContain(
      'Kept alive so the child is not reaped'
    )
  })

  test('a /* */ block comment whose interior line names fn clipboard_text_arg does NOT survive stripping', () => {
    // RED direction: against the PRE-Task-2 loadMainRsCode (line-prefix filter only), this
    // synthetic source's interior line `fn clipboard_text_arg` does not itself start with a
    // comment marker, so it would survive stripping and make Task 3's positive-existence
    // assertion for `fn clipboard_text_arg` pass on prose alone.
    const source = [
      '/*',
      ' * see fn clipboard_text_arg for the argument-parsing helper',
      ' */',
      'fn other() {}'
    ].join('\n')
    expect(loadMainRsCode(source)).not.toContain('clipboard_text_arg')
  })

  test('a // line naming clipboard_write_text does NOT survive stripping (regression guard)', () => {
    const source = [
      '// clipboard_write_text is handled below',
      'fn other() {}'
    ].join('\n')
    expect(loadMainRsCode(source)).not.toContain('clipboard_write_text')
  })
})

describe('main.rs sidecar dispatch gate (WR-01 -- no release-reachable node override)', () => {
  test('the stripped code does NOT contain the defective env-var-or-debug expression', () => {
    expect(loadMainRsCode()).not.toContain(
      'std::env::var("GAMELIB_SIDECAR_ENTRY").is_ok() ||'
    )
  })

  test('use_dev_sidecar reduces to the debug-assertions gate alone', () => {
    expect(loadMainRsCode()).toMatch(
      /fn\s+use_dev_sidecar\s*\(\s*\)\s*->\s*bool\s*\{\s*cfg!\(debug_assertions\)\s*\}/
    )
  })

  test('resolve_sidecar_entry still honors GAMELIB_SIDECAR_ENTRY (dev override preserved)', () => {
    expect(loadMainRsCode()).toContain('std::env::var("GAMELIB_SIDECAR_ENTRY")')
  })
})

describe('main.rs sidecar lifecycle (WR-03 -- sidecar terminated on app exit)', () => {
  test('the stripped code contains a RunEvent::Exit handler', () => {
    expect(loadMainRsCode()).toContain('RunEvent::Exit')
  })

  test('the stripped code contains a .kill() call', () => {
    expect(loadMainRsCode()).toContain('.kill()')
  })

  test('the SidecarState field is no longer the unused-marked _child', () => {
    // Deliberately narrower than a blanket `_child` substring check: the WR-03 fix adds a
    // legitimately-named `shutdown_child()` method, which itself contains the substring
    // `_child`. What must actually be gone is the stale FIELD declaration
    // (`_child: Mutex<Child>`), not every symbol that happens to end in "_child".
    expect(loadMainRsCode()).not.toMatch(/_child\s*:\s*Mutex<Child>/)
  })

  test('the exit handler reaches the managed SidecarState via try_state', () => {
    expect(loadMainRsCode()).toContain('try_state::<Arc<SidecarState>>')
  })
})

describe('REQ-34.1-07 main.rs tray construction (Phase 34.1 Plan 06, D-11)', () => {
  test('REQ-34.1-07 constructs a TrayIconBuilder', () => {
    expect(loadMainRsCode()).toContain('TrayIconBuilder')
  })

  test('REQ-34.1-07 embeds both icon variants via include_bytes!', () => {
    const code = loadMainRsCode()
    expect(code).toContain('include_bytes!("../../public/icon-tray-dark.png")')
    expect(code).toContain('include_bytes!("../../public/icon-tray-light.png")')
  })

  test('REQ-34.1-07 the tray id string gamelib-tray appears in both the builder and the tray_by_id lookup', () => {
    const code = loadMainRsCode()
    expect(code).toContain('TRAY_ICON_ID: &str = "gamelib-tray"')
    expect(code).toMatch(/TrayIconBuilder::with_id\(TRAY_ICON_ID\)/)
    expect(code).toMatch(/tray_by_id\(TRAY_ICON_ID\)/)
  })

  test('REQ-34.1-07 no unwrap() or expect( appears inside the tray-building block', () => {
    // Production text only (Phase 71 D-10): the tray tests now live in tray.rs's own `mod tests`.
    const code = loadMainRsCode(readTauriShellProductionSource())
    const startMarker = 'MenuItemBuilder::with_id("show"'
    const startIdx = code.indexOf(startMarker)
    expect(startIdx).toBeGreaterThan(-1)
    // The tray-building block ends where the (real, non-comment) debug_assertions cfg
    // attribute gating the devtools-only block begins.
    const endMarker = '#[cfg(debug_assertions)]'
    const endIdx = code.indexOf(endMarker, startIdx)
    expect(endIdx).toBeGreaterThan(startIdx)
    const traySetupBlock = code.slice(startIdx, endIdx)
    expect(traySetupBlock).not.toMatch(/unwrap\(\)|expect\(/)
  })
})

describe('REQ-34.1-07 macOS tray template wiring (gap G3 redirect, 34.1-13)', () => {
  test('embeds the macOS template asset via include_bytes!, cfg-gated to macOS only', () => {
    const code = loadMainRsCode()
    expect(code).toContain(
      'include_bytes!("../../public/icon-tray-template.png")'
    )
    // The embed must be reachable only under a macOS cfg gate, not unconditional --
    // Windows/Linux builds must not try to embed a file that only exists for the template
    // path's own generator to have produced.
    const templateLineIdx = code.indexOf('TRAY_ICON_TEMPLATE')
    expect(templateLineIdx).toBeGreaterThan(-1)
    const precedingCfg = code.lastIndexOf(
      '#[cfg(target_os = "macos")]',
      templateLineIdx
    )
    expect(precedingCfg).toBeGreaterThan(-1)
    // No unrelated code between the cfg attribute and the const it gates.
    expect(code.slice(precedingCfg, templateLineIdx)).not.toContain(';')
  })

  test('the tray builder marks the icon as a template via icon_as_template', () => {
    const code = loadMainRsCode()
    expect(code).toMatch(/\.icon_as_template\(tray_is_template\(\)\)/)
  })

  test('tray_set_icon uses the atomic set_icon_with_as_template setter, not a bare set_icon', () => {
    const armBody = readHandlerBody(
      loadMainRsCode(readTauriShellProductionSource()),
      'tray_set_icon'
    )
    expect(armBody).toMatch(
      /set_icon_with_as_template\(Some\(tray_image\(dark\)\), tray_is_template\(\)\)/
    )
    expect(armBody).not.toMatch(/\.set_icon\(Some\(tray_image/)
  })

  test('tray_is_template reduces to cfg!(target_os = "macos") -- no env-var or runtime escape hatch', () => {
    const code = loadMainRsCode()
    const fnIdx = code.indexOf('fn tray_is_template()')
    expect(fnIdx).toBeGreaterThan(-1)
    const bodyEnd = code.indexOf('\n}', fnIdx)
    const body = code.slice(fnIdx, bodyEnd)
    expect(body).toContain('cfg!(target_os = "macos")')
    expect(body).not.toMatch(/env::var|std::env/)
  })

  test('tray_image falls through to the colour dark/light selection if the macOS template fails to decode (T-34.1-22)', () => {
    const code = loadMainRsCode()
    const fnIdx = code.indexOf('fn tray_image(dark: bool)')
    expect(fnIdx).toBeGreaterThan(-1)
    const bodyEnd = code.indexOf('\n}', fnIdx)
    const body = code.slice(fnIdx, bodyEnd)
    // The slice above relies on `\n}` -- a close brace at COLUMN 0 -- marking the end of the
    // function. rustfmt indents every brace it emits inside a body (`    } else {`, `    };`),
    // so that stays true across a reformat. Asserted rather than assumed, because a truncated
    // body would make the fallback search below fail for a reason that has nothing to do with
    // what this test is about (fast task 261003-t8r).
    //
    // The check is a BRACE BALANCE, not "no `\n}` in body": `body` is cut at the first `\n}`,
    // so it can never contain one and that check could not fail (todo 2026-10-05). If the cut
    // brace really closes the function, every `{` in the body is matched except the fn's own
    // opener -- balance exactly 1. An earlier column-0 `}` leaves nested blocks open and the
    // balance above 1. String literals are blanked first (`{dark}` in a format string).
    // Proven by moving the `if let Ok(img) = Image::from_bytes(bytes) {` block's closing
    // brace to column 0 in main.rs: the old check and the ordering check below both passed on
    // that truncated body; this one fails.
    expect(bodyEnd).toBeGreaterThan(fnIdx)
    const bodyNoStrings = body.replace(/"(?:[^"\\]|\\.)*"/g, '""')
    const braceBalance =
      (bodyNoStrings.match(/\{/g) ?? []).length -
      (bodyNoStrings.match(/\}/g) ?? []).length
    expect(braceBalance).toBe(1)
    // The macOS block must not be the only path -- TRAY_ICON_DARK/LIGHT selection must still
    // appear textually after it as the fallback for both platforms.
    //
    // Matched against WHITESPACE-NORMALISED text (fast task 261003-t8r). This gate used to
    // search the raw body for `TRAY_ICON_DARK } else { TRAY_ICON_LIGHT`, which exists only
    // while `main.rs` keeps that selection on one line; `cargo fmt` expands it across five
    // lines and the `indexOf` became -1. The assertion's INTENT is unchanged -- it is still an
    // ordering claim, fallback strictly after the macOS block -- but it no longer doubles as a
    // pin on the file's hand formatting. BOTH indices are derived from `flat`: an offset taken
    // from normalised text is not comparable with one taken from raw text.
    const flat = normalizeSourceWhitespace(body)
    const macBlockIdx = flat.indexOf('TRAY_ICON_TEMPLATE')
    const fallbackIdx = flat.indexOf('TRAY_ICON_DARK } else { TRAY_ICON_LIGHT')
    expect(macBlockIdx).toBeGreaterThan(-1)
    expect(fallbackIdx).toBeGreaterThan(macBlockIdx)
  })
})

/**
 * The arm-scraping regexes for the census gate below (quick task `260905-foh`).
 *
 * MODULE SCOPE ON PURPOSE, not inlined at the call site where they used to live. The
 * self-test at the bottom of this file exercises THESE BINDINGS, so narrowing the character
 * class here fails that test. An earlier draft of the self-test hardcoded its own copies of
 * both the old and new patterns, which made it prove a fact about regexes in general and
 * NOTHING about the gate -- it passed cleanly with the real gate reverted. That is the
 * "gesture blind to its own defect" shape; sharing the binding is what closes it.
 *
 * `[a-z0-9_]+`, NOT `[a-z_]+` (widened by the same task). Under the original class an arm
 * whose name contained a DIGIT -- `wake_lock_2`, `oauth2_begin` -- was invisible to the scrape
 * and passed the gate BY NOT BEING SEEN: fail-open behaviour in a gate whose entire job is to
 * catch the undeclared, and the one shape of miss it could never report. Measured before
 * landing: on today's main.rs both classes scrape a byte-identical 36-name set, so this
 * changes nothing that exists and can only ever catch more.
 *
 * Safe to share despite the `g` flag: every consumer uses `String.prototype.match`, which
 * resets `lastIndex` before iterating. Do not switch a consumer to `.exec()` without making
 * these factories instead.
 */
const DISPATCH_ARM_LINE_RE = /^ {8}RustInvokeChannel::[A-Za-z0-9]+\s*=>/gm
const DISPATCH_ARM_NAME_RE = /RustInvokeChannel::([A-Za-z0-9]+)/
/** `RustInvokeChannel::Oauth2Begin` arm line -> the wire name `oauth2_begin` (67-11: arms match the generated enum). */
function dispatchArmName(line: string): string | undefined {
  return line
    .match(DISPATCH_ARM_NAME_RE)?.[1]
    ?.replace(/([a-z0-9])([A-Z])/g, '$1_$2')
    .toLowerCase()
}

describe('REQ-34.1-07 main.rs tray_set_icon dispatch arm (Phase 34.1 Plan 06, D-11)', () => {
  test('REQ-34.1-07 dispatch_rust_channel has exactly one "tray_set_icon" arm', () => {
    const code = loadMainRsCode()
    const matches = code.match(/RustInvokeChannel::TraySetIcon\s*=>/g) ?? []
    expect(matches.length).toBe(1)
  })

  test('71-07 rust_dispatch.rs is a flat router: 260 one-line arms and no catch-all arm', () => {
    const router = readTauriShellProductionFile('rust_dispatch.rs')
    // Phase 85 plan 16: 122 -> 123, store_read_only_notice.
    // Phase 86 plan 08: 123 -> 125, info_recent_add and info_recent_remove.
    // Phase 86 plan 10: 125 -> 129, the four info_overrides_* ops.
    // Phase 86 plan 12: 129 -> 132, the three info_anticheat_* ops.
    // Phase 86 plan 18: 132 -> 133, info_gog_discounts.
    // Phase 86 plan 19: 133 -> 134, info_crossover_rating_map.
    // Phase 86 plan 20: 134 -> 135, info_umu_get.
    // Phase 86 plan 22: 135 -> 137, info_wiki_get and info_wiki_cache_clear.
    // Phase 87 plan 18: 137 -> 139, wine_runtime_is_installed and wine_runtime_download.
    // Phase 87 plan 20: 139 -> 143, the four wine-manager ops.
    // Phase 87 plan 24: 143 -> 145, wine_valid and wine_run_command.
    // Phase 87 plan 26: 145 -> 147, wine_discover_alternatives and wine_discover_crossover.
    // Phase 87 plan 31: 147 -> 148, engine_set_online.
    // Phase 87 plan 34: 148 -> 149, wine_dxvk_install_remove.
    // Phase 87 plan 35: 149 -> 154, wine_winetricks_apply, _available, _installed, _install and _list_installed.
    // Phase 87 plan 36: 154 -> 156, wine_run_command_for_game and wine_tool_call.
    // Phase 87 plan 42: 156 -> 167, the eleven bottle, ledger and selection ops.
    // Phase 87 plan 52: 167 -> 172, engine_launch_select, _arm_deadline, _end, _settings_get and engine_state_get.
    // Phase 87 plan 53: 172 -> 173, engine_dialog_displayed.
    // Phase 87 plan 54: 173 -> 183, the four decision ops, the CrossOver bin-dir lookup, the three engine-state writes and the two
    // bridge-deadline ops.
    // Phase 87 plan 55: 183 -> 185, engine_run_tool and engine_cancel.
    // Phase 87 plan 56a: 185 -> 188, engine_resolve_tool_settings, engine_non_crossover_engine and engine_fallback_ensure.
    // Phase 87 plan 70: 188 -> 189, engine_bottle_remove_per_game.
    // Phase 88 plan 12: 189 -> 191, knownfix_launch_overrides and knownfix_fetch_remote.
    // Phase 88 plan 13: 191 -> 193, knownfix_apply_profile_registry and knownfix_profile_overlay_env.
    // Phase 88 plan 14: 193 -> 195, knownfix_apply_registry and knownfix_resolve_overlay_env.
    // Phase 88 plan 15: 195 -> 196, knownfix_report_detected.
    // Phase 94 plan 11: 189 -> 190, shortcuts_exist.
    // Phase 94 plan 22: 190 -> 195, shortcuts_add, shortcuts_remove and the three shortcuts_steam_* ops.
    // Debug humble-library-cloudflare-403: 202 -> 205, humble_action_open, _post and _close.
    // Phase 88.1 plan 07: 205 -> 210, launch_setup_wrapper_env_vars, launch_setup_env_vars, launch_setup_wine_env_vars,
    // launch_setup_wrappers and launch_known_fix_env.
    // Phase 88.1 plan 08: 210 -> 211, launch_verify_wine_prefix.
    // Phase 88.1 plan 11: 211 -> 213, launch_epic_service_offline and launch_prepare.
    // Phase 88.1 plan 12: 213 -> 214, launch_prepare_wine_begin.
    // Phase 88.1 plan 13: 214 -> 215, launch_prepare_wine_finish.
    // Phase 88.1 plan 14: 215 -> 216, launch_check_wine_before_launch.
    // Phase 88.1 plan 19: 216 -> 207, the nine channels no TS caller reaches any more (wine_runtime_is_installed,
    // wine_runtime_download, wine_manager_install, wine_manager_list, wine_winetricks_list_installed,
    // engine_launch_arm_deadline, knownfix_apply_profile_registry, knownfix_profile_overlay_env and wine_manager_refresh).
    // Phase 88.2 plan 15: 207 -> 210, launch_runner_call, launch_runner_kill and launch_runner_abort.
    // Phase 88.2 plan 17: 210 -> 213, launch_wine_command, launch_wine_path and launch_script_run.
    // Phase 88.2 plan 17 task 2: 213 -> 217, launch_spawn_async, launch_tracked_kill, launch_tracked_kill_all and launch_games_running.
    // Phase 88.2 plan 20: 217 -> 218, launch_ask_force_uninstall.
    // Phase 88.3 plan 06: 218 -> 219, launch_run.
    // Phase 88.3 plan 11: 219 -> 222, launch_flight_begin, launch_flight_wait and launch_flight_end.
    // Phase 88.3 plan 12: 222 -> 223, launch_readopted_announce.
    // Phase 88.3 plan 13: 223 -> 224, launch_window_raise.
    // Phase 88.3 plan 19: 224 -> 223, launch_script_run, which no TS caller reaches any more (the Rust funnel runs the launch scripts).
    // Phase 89 plan 12: 223 -> 240, the seventeen steamlib_* channels (the sixteen of the plan and steamlib_update_needs_pics).
    // Phase 89 plan 18: 240 -> 239, steampoll_native_in_flight (the owner holds the flag, 89-18, D-26).
    // Quick 261128-7wv: 239 -> 240, windows_shell_folder_read.
    // Phase 90 plan 14: 240 -> 247, the seven steamsvc_* channels.
    // Phase 90 plan 19: 247 -> 226, the twenty steamcm_* channels and steamlib_apply_refresh that carried session policy or a
    // token (P-11).
    // Phase 90.1 plan 19 (2026-12-04): 226 -> 227, steaminstall_install.
    // Phase 90.1 plan 19 task 2 (2026-12-04): 227 -> 249, the other twenty-two steaminstall_* ops.
    // Phase 90.1 plan 27 (2026-12-04): 249 -> 245, the four depot job channels (depot_job_run, depot_job_cancel, depot_finalize,
    // depot_manifest_summary): gamelib-steaminstall runs depot jobs in process (SC2).
    // Phase 90.2 plan 07 (2026-12-05): 245 -> 246, steamlib_bridge_running (ruling 5).
    // Phase 90.2 plan 20 (2026-12-05): 246 -> 247, steamlaunch_play.
    // Phase 90.2 plan 20 task 2 (2026-12-05): 247 -> 255, the other eight steamlaunch_* ops.
    // Phase 90.2 plan 26 (2026-12-05): 255 -> 254, steamlib_update_set_estimate (the 90.1 deferred sweep): gamelib-steaminstall
    // records the estimate on the owner in process, so the crate op stays and no TS caller reaches the channel.
    // Phase 90.2 plan 26 task 2 (2026-12-05): 254 -> 250, steamlib_resume, steamlib_update_needs_pics, steamlib_update_observe
    // (crate ops kept for gamelib-steaminstall's in-process callers) and steamsvc_ensure_client_ready (no caller).
    // Quick 261204-l6w (merged in 90.2-28): 250 -> 251, launch_games_list.
    // Debug orphan-winedevice-stale-claim (2026-12-06): 251 -> 252, engine_bottle_reap_survivors.
    // Phase 94 plan 29 (2026-12-07): 252 -> 255, humble_sign_in_probe, humble_is_logged_in and humble_recompute_ownership.
    // Phase 94 plan 32 (D-26, 2026-12-07): 255 -> 254, humble_reveal_post, deleted once item 2 of the live gate reveal-posted through humble_action_post.
    // Phase 91 plan 19 (merged 2026-12-08): 254 -> 256, legendary_install and legendary_update.
    // Phase 95 plan 01 (2026-12-08): 256 -> 257, steambridge_resolve_launch_exe.
    // Phase 95 plan 10 (2026-12-08): 257 -> 258, steambridge_place_shim.
    // 95-21 (2026-12-08): 258 -> 257, steamlib_bridge_uninstalled retired with its uncalled shim (95-20); the crate op stays for the 95.3 Rust bridge uninstall.
    // 95.1-07 (2026-12-09): 257 -> 258, steambridge_redist_install.
    // 95.1-14 (2026-12-09): 258 -> 259, engine_bottle_remove_bridge.
    // 95.1-20 (2026-12-09): 259 -> 258, steaminstall_shared_redist retired (the bridge runner downloads in process).
    // 95.1-21 (2026-12-09): 258 -> 256, store_version_gate and store_backup_file retired (Q3).
    // 95.2-06 (2026-12-09): 256 -> 258, steambridge_install and steambridge_install_finish.
    // 95.2-16 (2026-12-09): 258 -> 257, steamlib_bridge_installed retired with its uncalled shim; the crate op stays for the bridge install op's in-process `OwnerInstallLibrary`.
    // 95.3-07 (2026-12-09): 257 -> 258, steambridge_uninstall.
    // 95.3-10 (2026-12-10): 258 -> 260, steambridge_update and steambridge_verify.
    // 95.3-20 (2026-12-10): 260 -> 254, six channels retired: steaminstall_bridge_update_context, steaminstall_estimate_update, steaminstall_download_depots, steaminstall_verify, steaminstall_read_acf_installed_depots and steamlib_update_invalidate (the crate ops and library functions stay for the in-process bridge update).
    // 96-13 (2026-12-10): 254 -> 256, steambridge_helper_hosting and steambridge_helper_stop.
    // 96-15 (2026-12-10): 256 -> 259, steambridge_helper_ensure, steambridge_other_session and steambridge_play_here.
    // 96.1-06 (2026-12-10): 259 -> 261, steambridge_bottle_stop and steambridge_bottle_settle.
    // 96.1-07 (2026-12-10): 261 -> 264, steambridge_bottle_provision, steambridge_bottle_provision_cancel and steambridge_bottle_discard.
    // 96.1-09 (2026-12-10): 264 -> 259, the five bridge-only engine bottle channels retired (their engine ops stay for the in-process BridgeEngine).
    // 96.2-11 (2026-12-11): 259 -> 262, steambridge_launch, steambridge_session_stop and steambridge_session_phase.
    // 96.2-21 (2026-12-11): 262 -> 260, engine_deadline_arm and engine_deadline_cancel retired with the TS bridge deadline (SC2).
    // Phase 91.1 plan 12 (2026-12-08): 256 -> 260, legendary_logout, legendary_login, legendary_probe and legendary_is_logged_in.
    // Phase 91.1 plan 17 (2026-12-09): 260 -> 261, legendary_library_snapshot (the Epic mirror's boot pull).
    // Phase 91.1 plans 21-23 (2026-12-09): 261 -> 278, the seventeen thin-stub channels (the eight read ops, apply_mac_arch, force_uninstall and the six long ops of the thin stub, plus extra_info).
    // Phase 91.2 plan 09 (2026-12-10): 278 -> 279, legendary_default_save_path (the save-sync dialog's Epic default path).
    // Phase 91.2 plan 10 (2026-12-10): 279 -> 281, legendary_clear_cache and legendary_cleanup (the Epic cache clear and `legendary cleanup`).
    // 96.3-12 (2026-12-12): 285 -> 286, steambridge_remove_all_copies.
    // 96.4-06 (2026-12-12): 286 -> 285, steambridge_helper_stop retired (no TS sender since 96.2-20; HELPER_STOP_OP stays for the session's in-process stop).
    // 96.4-06 (2026-12-12): 285 -> 280, steambridge_helper_ensure, steambridge_redist_install, engine_bottle_reap_survivors, engine_ledger_mark_running and engine_ledger_mark_stopped retired (their crate ops stay for the in-process session, launch and lifecycle).
    // 96.4-06 (2026-12-12): 280 -> 275, steaminstall_install, steam_api_pin_resolve, steamfiles_read_loginusers_offline_mode, launch_flight_begin and launch_flight_wait retired (their ops stay: the install route, the bridge helper's pin resolver, the bridge launch's offline read and the funnel's flights run them in process).
    // Merge of main into phase/95 (2026-12-11): 256 + 4 (Phase 95-96.2) + 25 (Phase 91.1-91.2) = 285.
    // 97.1-11 (2026-12-14): 275 -> 276, steambridge_drm_prefetch (D-15).
    // 97.3-05 (2026-12-15): 304 -> 305, steambridge_dialog_displayed.
    // 97.3-10 (2026-12-15): 305 -> 304, launch_flight_end retired.
    // 97.3-17 (2026-12-15): 305 -> 287, steambridge_launch and 17 more channels without a TS sender retired end to end.
    // 92.3-01 (2026-12-17): 287 -> 304, the seventeen Amazon channels (nile_library_snapshot and sixteen more) the 92.3 router reaches over `rustInvoke`.
    // 92.3-06 (2026-12-17): 304 -> 306, sideload_stop and sideload_uninstall (the sideload router's stop and uninstall).
    // 92.3-11 (2026-12-17): 306 -> 304, legendary_default_save_path and gog_default_save_paths (`getDefaultSavePath` went native; 306 - 2 = 304).
    // 92.3-15 (2026-12-17): 304 -> 305, nile_is_logged_in, nile_probe_session and nile_user_data are added (+3) and legendary_login and legendary_logout (`login` and `logoutLegendary` went native) are gone (-2).
    // 92.3-17 (2026-12-17): 305 -> 304, info_gog_discounts (item 18a: the native `getGogDiscounts` runs the info crate op in process, so the routed arm had no caller).
    // 92.3-17 (2026-12-17): 304 -> 301, launch_setup_wine_env_vars, launch_wine_path and launch_ask_force_uninstall (item 18a: no TS caller; the funnel and the crate keep the functions).
    // 92.3-20 (2026-12-17): 294 -> 293, `steamsvc_probe_credential` (its one TS shim had no caller; the sign-in owner calls the handler in process).
    // 92.3-19 (2026-12-17): 301 -> 294, the seven sign-in probe channels (legendary_probe, gog_probe_session, humble_sign_in_probe, humble_is_logged_in, nile_is_logged_in, nile_probe_session, nile_user_data): the sign-in owner calls the ops in process.
    // 93-08 (2026-12-17): 293 -> 297, the four download manager ops (downloads_enqueue, downloads_info, downloads_is_running, downloads_mark_quitting).
    // 93-14 (2026-12-17): 297 -> 298, `downloads_run_settled` (the bridge hand-off's answer, deleted in Phase 98).
    // Merge of main into 97.3 (2026-12-18): 298 -> 297, the union with the 97.3 security fix that retired steambridge_bottle_stop.
    // 98-09 (2026-12-18): 297 -> 298, connectivity_status (the sidecar connectivity mirror's boot seed); 298 -> 299, connectivity_recheck (the mirror's
    // fresh offline finding for the Rust owner). Re-measured at 299.
    expect((router.match(DISPATCH_ARM_LINE_RE) ?? []).length).toBe(299)
    expect(router).not.toContain('_ =>')
  })

  test('REQ-34.1-07 the tray_set_icon arm appears after the rustInvoke:unknown-channel guard (arms are only reachable through RustInvokeChannel::from_name)', () => {
    const code = loadMainRsCode()
    const armIdx = code.indexOf('RustInvokeChannel::TraySetIcon =>')
    const catchAllIdx = code.indexOf('rustInvoke:unknown-channel')
    expect(armIdx).toBeGreaterThan(-1)
    expect(catchAllIdx).toBeGreaterThan(-1)
    expect(catchAllIdx).toBeLessThan(armIdx)
  })

  test('REQ-34.1-07 this is the ONLY new dispatch arm across the phase -- no other new match arm exists beyond the pre-34.1-06 set', () => {
    const code = loadMainRsCode()
    // Scoped to exactly the outer `match channel { ... }` arms of dispatch_rust_channel
    // (8-space indent, verified against every existing arm) -- NOT nested inner matches
    // like dialog_message's `"error"`/`"warning"` MessageDialogKind arms, and NOT the
    // unrelated `"show"`/`"quit"` MenuId matches inside the tray's own on_menu_event
    // closure (a different match statement entirely, at a different indent depth).
    const armMatches = code.match(DISPATCH_ARM_LINE_RE) ?? []
    const armNames = armMatches.map((line) => dispatchArmName(line))
    const preExistingArms = [
      'keyring_get',
      'keyring_set',
      'keyring_delete',
      'keyring_available',
      'dialog_open',
      'dialog_message',
      'notification_show',
      'shell_show_item_in_folder',
      'shell_open_path',
      'app_exit',
      'app_relaunch',
      'dialog_save',
      // Phase 34.3 Plan 03 (D-01/D-02, REQ-34.3-03) legitimately added exactly these two new
      // arms after 34.1-06 landed -- the clipboard seam's Cargo tests (main.rs's own
      // #[cfg(test)] mod) are the behavioral proof for these two; this gate only pins that no
      // OTHER, undeclared arm has crept in since.
      'clipboard_write_text',
      'clipboard_read_text',
      // Phase 34.4.1 Plan 01 (D-01/D-02, REQ-34.4.1-01) legitimately added exactly these five
      // login-window arms -- main.rs's own #[cfg(test)] mod is the behavioral proof for their
      // pure logic (URL/arg validation, label generation, cookie domain-suffix matching); this
      // gate only pins that no OTHER, undeclared arm has crept in since.
      'humble_login_open',
      'humble_login_cookies',
      'humble_login_take_events',
      'humble_login_close',
      'humble_login_clear_cookies',
      // 34.4.1 gap cycle plan 15 (F-6 BLOCKING, REQ-34.4.1-06/REQ-34.4.1-GAP-03) legitimately
      // added exactly this one origin-scoped storage-clear arm -- main.rs's own #[cfg(test)]
      // mod is the behavioral proof for its pure logic (arg validation, script templating/
      // escaping/await-ordering); this gate only pins that no OTHER, undeclared arm has crept
      // in since.
      'humble_login_clear_storage',
      // Debug humble-library-cloudflare-403 (2026-11-25) legitimately added exactly these three
      // server-action session arms: Cloudflare blocks `Next-Action` POSTs from non-browser
      // clients, so Humble's library and reveal POSTs run as in-page `fetch()` from one hidden
      // webview. `login_window/humble_action.rs`'s own #[cfg(test)] mod is the behavioral proof
      // for their pure logic (arg validation, the script's fixed head + one JSON value, the
      // base64url return channel, the bounded cancellable wait, the idle-TTL session table).
      // PROOF STATUS: the window build, the page-load wait and the in-page POST need a live
      // engine and an authenticated session, so they are proven only by the Phase 94 live gate
      // (macOS, then WebKitGTK and WebView2, unverified). This gate only pins that no OTHER,
      // undeclared arm has crept in since.
      'humble_action_open',
      'humble_action_post',
      'humble_action_close',
      // Phase 34.4.1 Plan 22 (F-6 Defect A, REQ-34.4.1-GAP-07) legitimately added exactly this
      // one correctly-directed domain-scoped cookie-read arm -- main.rs's own #[cfg(test)] mod
      // (the humble_login_cookies_for_domain_* cases) is the behavioral proof for its
      // direction; the describe block below this one pins that direction specifically. This
      // gate only pins that no OTHER, undeclared arm has crept in since.
      'humble_login_cookies_for_domain',
      // quick task 260815-vvz (commit 206a31db7, "wire platformApi app.hide to Tauri
      // AppHandle::hide") legitimately added exactly this one arm; this gate only pins that no
      // OTHER, undeclared arm has crept in since.
      //
      // PROOF STATUS -- deliberately weaker than every entry above, and recorded as such rather
      // than papered over: main.rs's own #[cfg(test)] mod does NOT exercise app_hide, because
      // there is no pure logic to exercise. The arm is a `#[cfg(target_os = "macos")]`
      // `app.hide()` call (an AppHandle side effect) and a declared `eprintln!` no-op everywhere
      // else. Its actual automated guard is quick-vvz's AST gate
      // (`externalDynamicImportGate.test.ts`), which pins the static-import shape the arm's
      // sidecar caller depends on -- that guards the CALLER, not this arm's behavior. The macOS
      // hide itself is unproven by any automated test.
      'app_hide',
      // Bridge-notice display hardening (debug bridge-notice-display-unconfirm): raises the main
      // window before a bridge-notice dialog. Same
      // unminimize/show/set_focus calls as the tray About arm, plus a macOS
      // Critical-attention fallback; no args, no pure logic to unit-test, so its proof is live only.
      'main_window_raise',
      // Quick 261108-kpc: hides GameLib for a game launch (macOS AppHandle::hide, elsewhere
      // window.hide); no args, no pure logic to unit-test, so its proof is live only.
      'main_window_hide',
      // Phase 81 live gate item 10 (e): raises Steam's own window on Windows for the adoption
      // note's "Open Steam" (a signed-out Steam holds steam://open/main until login). The pure
      // window pick and the exe-name parse are unit-tested in `steam_window.rs`; the Win32 walk and
      // raise are proven by its #[ignore]d live test plus the operator gate on Windows.
      'steam_window_raise',
      // Phase 35 Plan 08 (D-08/D-05, REQ-35-06) legitimately added exactly these two wake-lock
      // arms, replacing platformApi's `powerSaveBlocker` logged no-op; this gate only pins that
      // no OTHER, undeclared arm has crept in since.
      //
      // PROOF STATUS -- split, and recorded as such. main.rs's own #[cfg(test)] mod IS the
      // behavioral proof for these arms' pure logic: kind validation (`wake_lock_kind` rejects
      // anything that is not one of the two Electron literals rather than defaulting -- threat
      // T-35-32) and the id registry (unique non-zero ids, `forget` returning the kind its id
      // names, unknown/double `stop` erroring rather than panicking -- threat T-35-31). The
      // SYSCALLS behind them are NOT unit-tested and deliberately so: `IOPMAssertionCreateWithName`
      // and `SetThreadExecutionState` need a real OS power API a #[test] cannot stand up, and a
      // mock would assert only that the mock was called. macOS is verified live at this plan's
      // Task 3 against `pmset -g assertions`; Windows and Linux are recorded NOT ATTEMPTED.
      'wake_lock_start',
      'wake_lock_stop',
      // ── Phase 40 + quick task 260905-e61: the ten in-app store-embed arms ───────────────
      //
      // WHY THIS BLOCK EXISTS AT ALL. This gate went RED at `4e269d321` (`feat(40-02)`,
      // 2026-09-04) when five `store_embed_*` arms landed without being declared here, and
      // stayed red through plan 40-07's four more and six further commits to main.rs. Nothing
      // in Phase 40's planning record mentions this gate. So it did exactly what it was built
      // to do -- refuse an undeclared capability -- and nobody acted on the refusal, which is
      // the failure mode a known-red gate always decays into. Declared retroactively by quick
      // task `260905-foh`.
      //
      // SCOPE OF EVERY PROOF BELOW: **CI runs no cargo step.** Re-derived at HEAD rather than
      // inherited from the clipboard block's own claim below -- `grep -rn "cargo"
      // .github/workflows/*.yml` returns zero hits across all 11 workflows. Every Rust unit
      // test named below is therefore HAND-RUN and CI-invisible, and THIS jest gate is the only
      // CI-visible proxy for these arms' existence. Read no green pipeline into any line here.
      //
      // CORRECTION (quick task `261012-f25`, 2026-10-12): the "CI runs no cargo step" paragraph
      // above is no longer true. `.github/workflows/rust-test.yml` runs `cargo test --bin
      // gamelib-shell` on windows-latest and macos-latest (no Linux leg), so its zero-hits grep
      // claim no longer holds. That workflow's current green/red state is NOT claimed here.
      //
      // ALSO COMMON TO ALL TEN: each arm's branch for a target outside macOS/Linux/Windows
      // returns `:unsupported-platform` rather than compiling away, so a missing arm stays
      // distinguishable from a dead channel; since quick task `261012-f25` no shipped target
      // compiles that branch. D-03's `unstable` feature gating (macOS, since quick task
      // `260930-blh` a Linux table too, and since `261012-f25` a Windows table) was proven for
      // macOS by a `cargo tree --target`
      // DIFF and NOT by a cross-target `cargo check`: only `aarch64-apple-darwin` is installed,
      // and the attempted `--target x86_64-pc-windows-msvc` run failed `E0463` in unrelated
      // crates before reaching this code. `40-02-SUMMARY.md` records that as an environment
      // limitation, explicitly NOT a passed proof. Do not upgrade it to one.
      //
      // LINUX (quick task `260930-blh`): the Linux `unstable` gating is COMPILED and EXERCISED on
      // this Linux host, not inferred -- `cargo build` and `cargo test --bin gamelib-shell`
      // ran there, and the live layout run's evidence is in
      // `.planning/quick/260930-blh-build-the-gtk-box-native-linux-layout/evidence/`. The Rust
      // `store_embed_*` unit tests (parsers, scheme policy, history, queue) now also RUN on
      // Linux, but they are still HAND-RUN: CI runs no cargo step. The macOS build leg was NOT
      // compiled by that change (no apple target is installed on the Linux host), so macOS is
      // protected only by its statements being left inside their `#[cfg(target_os = "macos")]`
      // blocks unchanged. The live Linux run used a dev binary, an X11 session and the
      // DMABUF-DISABLED renderer path; the packaged AppImage, Wayland and HiDPI were not run.
      //
      // WINDOWS (quick task `261012-f25`): the Windows `unstable` gating is COMPILED natively on
      // x86_64-pc-windows-msvc on the operator's Windows box -- `cargo check` and `cargo test
      // --bin gamelib-shell` ran there. The `store_embed` Rust tests went from 1 passed (only
      // the ungated source-text test) to 26 passed, and the full suite from 286 to 313. Windows
      // positions the embed through the macOS `set_position`/`set_size` path (spike 027:
      // WS_CHILD HWND, unconditional `SetWindowPos`). The shipped-app live Windows run is NOT
      // done: the Phase 38 sitting-13 PASS was the spike 027 harness, not this app. macOS and
      // Linux were NOT compiled by that change.

      // Plan 40-02 (D-01/D-03/D-17/D-18/D-21, REQ-40-02). PROOF STATUS -- SPLIT.
      // PROVEN (pure): `store_embed_open_args` and `store_embed_set_bounds_args` are covered by
      // four wire-contract tests in main.rs's own `#[cfg(test)] mod`, double-end pinned against
      // `meta/fixtures/store-embed-wire-args.json` -- the TS side asserts the seam EMITS those
      // bytes (`storeEmbedWireContract.test.ts`), the Rust side asserts the parsers ACCEPT them.
      // That fixture exists because the seam shipped POSITIONAL arrays against parsers reading a
      // single OBJECT, and both store routes rendered blank; `store_embed_wire_contract_rejects_
      // the_positional_shape_that_shipped` is the regression lock.
      // NOT PROVABLE HERE (native): `window.add_child`, `set_position`/`set_size`, and
      // `hide()`/`show()`/`close()` need a live `AppHandle` and a real webview, which this
      // file's own `mod tests` cannot construct (see its comment near `mod tests`).
      // LIVE-VERIFIED INSTEAD: `40-LIVE-GATE.md` Item 1 (D-33 suppression gesture, PASS, launch
      // 3, commit `54ca5b400`) exercises open + hide + show + set_bounds with a 0 px slot-rect
      // delta across captures A/B/C. Item 3 exercises `set_bounds` under sustained motion and
      // FAILED on its first run, passing only on re-run after `b4517366e` -- so that arm carries
      // an observed behavioural proof, not an assumed one.
      // NOT ATTEMPTED: `store_embed_close`'s `webview.close()`. It fires only on `beforeunload`
      // app teardown, which no live-gate item exercises.
      'store_embed_open',
      'store_embed_set_bounds',
      'store_embed_hide',
      'store_embed_show',
      'store_embed_close',

      // Plan 40-07 (D-22/D-25, REQ-40-06). PROOF STATUS -- SPLIT, and WEAKER than the group
      // above. Say so plainly: these four are the least-verified arms in this list.
      // PROVEN (pure): the Rust-side history cursor -- six `StoreEmbedState` tests plus two
      // `store_embed_nav_state_json` tests. `40-VERIFICATION.md` REQ-40-06 names three by name,
      // including `store_embed_state_back_moves_the_cursor_it_does_not_append_a_new_entry`,
      // which was verified RED against an append-based `go_back`. `store_embed_navigate_args` is
      // in the same wire-contract fixture as the group above. Zero page-side JS injection:
      // `Webview::navigate(Url)` / `reload()`, never `eval` or `history.back()` (D-22 makes that
      // a hard rule after the 2026-08-03 Talon root-cause named document-side injection as the
      // confirmed fingerprint vector).
      // NOT ATTEMPTED -- THE BUTTONS THEMSELVES. `40-VERIFICATION.md` Observable Truth 6,
      // "Chrome back/forward reflect the live page", is recorded ✗ FAILED. Live-gate Item 2 did
      // click an in-page link, but its pass condition is input FEEL, so nobody scored the Back
      // button. A correct cursor and a working button are different claims and only the first
      // is evidenced.
      'store_embed_back',
      'store_embed_forward',
      'store_embed_reload',
      'store_embed_navigate',

      // Quick task `260905-e61` (GAP-D, D-22, REQ-40-06) -- the drain that closes plan 40-07's
      // half-built inversion: `on_page_load` moved the cursor and emitted nothing, so an
      // in-embed link click never reached the renderer.
      // PROOF STATUS -- SPLIT.
      // PROVEN (pure): five queue tests in main.rs's `#[cfg(test)] mod`. THREE of the five were
      // verified RED by neutering `push`'s `enqueue_nav_event()` call; the other two
      // (suppressed-push, clear) assert EMPTINESS and so stay vacuously green under that
      // mutation -- they guard the no-duplicate and D-21-teardown properties instead. Recorded
      // rather than counted as five reds. The renderer half is proven by
      // `useStoreEmbedHost.test.tsx` property 10, also RED-proven -- and properties 1-9 stayed
      // GREEN under the same mutation, which is what showed the old suite was structurally blind
      // to a navigation the PAGE initiated rather than the chrome.
      // NOT ATTEMPTED: the live confirmation on `/store/gog` that the host label moves from
      // `af.gog.com` to `www.gog.com`. It needs real hardware and is recorded UNTICKED on the
      // closed todo, not implied by the automated half passing.
      'store_embed_take_nav_events',

      // Phase 63 plan 06 (D-03, D-08) -- six pass-through arms into the Tauri-free
      // `gamelib-scan` crate, one per RUST_SCAN_* channel in sidecarTransport.ts. Each arm is
      // `gamelib_scan::dispatch("scan_...", args)`, the same dispatch gamelib-scan-cli uses.
      // PROVEN: `scan_channels_are_gamelib_scan_app_ops` (main.rs shell test) pins the arm set
      // to the crate's app ops, and `scanChannelParity.test.ts` pins it to RUST_SCAN_CHANNELS.
      // NOT ATTEMPTED here: a live rustInvoke round trip; that is the 63-12 live gate.
      'scan_steam_api_imports',
      'scan_steam_drm',
      'scan_steamstub_section',
      'scan_pe_imported_dlls',
      'scan_contained_real',
      'scan_winemac_metal_exports',

      // Phase 82 plan 05 (D-06, D-07) -- two pass-through arms into the Tauri-free `gamelib-safety`
      // crate, one per RUST_SAFETY_* channel. PROVEN: `safetyChannelParity.test.ts` pins arms ==
      // crate OPS == RUST_SAFETY_CHANNELS, and the shell tests in main.rs
      // (`safety_channels_are_gamelib_safety_app_ops`, the nested-known-install round trip) pin the
      // arm through the generated Args. NOT ATTEMPTED here: a live sidecar round trip.
      'safety_check_removal',
      'safety_remove_tree',

      // Phase 85 plan 18 (D-17) added `store_version_gate` and `store_backup_file`, two arms into
      // `gamelib-store` for the bottle-local versioned files. 95.1-21 (Q3) retired both: after 95.1-19 no
      // TS file called them, and the Rust bridge ledger asks `gamelib_store` in process. The retirement is
      // pinned in `steamInstallPortComplete.test.ts` (RETIRED_CHANNELS).

      // Phase 85 plan 16 (D-12) -- the read-only stores notice raised by Rust: TS's entries merged
      // with the StoreHost's, mapped to areas, de-duplicated and pushed once per process. PROVEN:
      // the `store_native` notice tests (merge, dedupe, once, bad args) and the appShellFlows
      // rust-mode case for the sidecar side. NOT ATTEMPTED here: a live sidecar round trip.
      'store_read_only_notice',

      // Phase 73 plan 12 (D-03, D-06, D-08) added four pass-through arms into `gamelib-depot`
      // (depot_finalize, depot_job_cancel, depot_job_run, depot_manifest_summary). Phase 90.1 plan 27
      // (2026-12-04, SC2) retired all four: gamelib-steaminstall runs depot jobs in process, and
      // `depotChannelParity.test.ts` pins that no constant, allowlist entry or arm remains.

      // Phase 75 plan 12 (P75-F) -- ten pass-through arms into the Tauri-free `gamelib-steamfiles`
      // crate. PROVEN: `steamFilesChannelParity.test.ts` pins arms == crate OPS minus CLI-only ==
      // RUST_STEAMFILES_CHANNELS, and `steamfiles_channels_are_gamelib_steamfiles_app_ops` (main.rs).
      // NOT ATTEMPTED here: a live rustInvoke round trip.
      'steamfiles_find_acf',
      'steamfiles_parse_valve_manifest',
      'steamfiles_read_acf',
      'steamfiles_read_installscript',
      'steamfiles_read_library_folders',
      'steamfiles_read_localconfig_beta_key',
      'steamfiles_read_running_app_id',
      'steamfiles_scan_acfs',
      'steamfiles_shortcuts_apply',
      'steamfiles_shortcuts_read',

      // Phase 79 -- the gamelib-steamcm pass-through arms, declared late (they were never added to
      // this list). PROVEN: `steamCmChannelParity.test.ts`.
      'steamcm_content_servers',
      'steamcm_depot_key',
      'steamcm_manifest_request_code',
      'steamcm_product_info',
      'steamcm_session_release',
      'steamcm_store_appdetails',
      'steamcm_store_enrich',

      // Phase 80 plan 18 -- 24 pass-through arms into the Tauri-free `gamelib-steampoll` crate.
      // PROVEN: `steamPollChannelParity.test.ts` pins arms == crate OPS == RUST_STEAMPOLL_CHANNELS.
      // NOT ATTEMPTED here: a live rustInvoke round trip.
      'steampoll_acf_enumerate_copies',
      'steampoll_acf_find_other_manifests',
      'steampoll_acf_read_state',
      'steampoll_acf_read_update',
      'steampoll_acf_read_update_from_dir',
      'steampoll_acf_remove_copy',
      'steampoll_acf_scan_downloading',
      'steampoll_adoption_read',
      'steampoll_adoption_unwatch',
      'steampoll_adoption_watch',
      'steampoll_breadcrumb_installed_on_disk',
      'steampoll_bridge_finalized',
      'steampoll_hold_discard',
      'steampoll_hold_drain',
      'steampoll_install_cancel_delegated',
      'steampoll_install_start',
      'steampoll_install_stop',
      'steampoll_mac_arch_verdict',
      'steampoll_next_notice_seq',
      'steampoll_read_running_app_id',
      'steampoll_running_hold',
      'steampoll_running_last_app_id',
      'steampoll_running_release',
      'steampoll_running_start',
      'steampoll_running_stop',
      'steampoll_status',
      'steampoll_uninstall_start',
      'steampoll_uninstall_stop',

      // Phase 89 plan 12 (D-19) -- the Steam library owner's channels, pass-through arms into the
      // Tauri-free `gamelib-steamlib` dispatch (seventeen ops). No sidecar fallback; until plan 89-13 installs the owner
      // each answers `{op}:no-owner`. PROVEN: `gamelib-steamlib` `tests/dispatch.rs` drives the op table
      // (reply shape, bad-args, no-owner) and `rustInvokeSchemas.test.ts` the zod schemas. NOT ATTEMPTED
      // here: a live rustInvoke round trip (no TS caller until 89-16).
      'steamlib_install_set',
      'steamlib_apply_enrichment',
      'steamlib_bridge_failed',
      // Phase 90.2 plan 07 (ruling 5): the bridge TS writes the union of its launch tables to the owner. PROVEN: the
      // crate's `tests/bridge_running.rs` and `steamlib_dispatch::tests` drive the op and the EOF clear.
      'steamlib_install_clear',
      'steamlib_mac_arch',
      'steamlib_reconcile',
      'steamlib_session_native',
      'steamlib_snapshot',
      'steamlib_uninstall_observe',
      // Phase 90.2 plan 26 (2026-12-05): steamlib_resume, steamlib_update_needs_pics, steamlib_update_observe and
      // steamlib_update_set_estimate are retired as channels (the 90.1 deferred sweep). `steamLibChannelParity.test.ts`
      // pins that no constant, allowlist entry or arm remains; the crate ops stay for gamelib-steaminstall's in-process
      // callers. 95-21 (2026-12-08) retires steamlib_bridge_uninstalled the same way (its only TS caller went in 95-20) and 95.2-16 (2026-12-09) steamlib_bridge_installed (its only TS caller, `markBridgeGameInstalled`, went with the install cutover). 95.3-20 (2026-12-10) retires steamlib_update_invalidate (its last TS caller, the update shim's finish, went with the TS bridge update).
      // Phase 90 plan 14: the Steam services channels. PROVEN: `steamsvc_dispatch::tests` drives each arm's decode, not-ready and answer
      // over fake ports; `gamelib-steamsvc`'s own goldens replay the crate.
      'steamsvc_session_acquire',
      // Phase 90.2 plan 26 (2026-12-05): steamsvc_ensure_client_ready is retired with its uncalled shim; the gate runs in
      // process inside steaminstall_handoff (and the install op the steamlaunch and steambridge routes run).
      'steamsvc_note_auth_trigger',
      'steamsvc_note_refresh_trigger',
      'steamsvc_refresh',
      // Phase 90.1 plan 19: the Steam install ops. PROVEN: `steaminstall_dispatch::tests` drives each arm's two decodes, the
      // not-ready answer and a scripted crate answer over fake ports; `gamelib-steaminstall`'s goldens replay the crate.
      'steaminstall_cancel',
      'steaminstall_delete_cancelled',
      'steaminstall_detect_updates',
      'steaminstall_handoff',
      'steaminstall_helper_request',
      'steaminstall_library_targets',
      'steaminstall_prescreen',
      'steaminstall_queue_head_installed',
      'steaminstall_read_acf_installdir',
      'steaminstall_resume',
      'steaminstall_uninstall_native',
      'steaminstall_update_native',
      'steaminstall_update_prompt_answer',
      'steaminstall_update_prompt_plan',
      'steaminstall_validate',
      // Phase 90.2 plan 20: the Steam launch, adoption and route ops. PROVEN: `steamlaunch_dispatch::tests` drives the arm's
      // two decodes, the not-ready answer and Play and route answers over scripted hosts wired as the boot wires them;
      // `gamelib-steamlaunch`'s `ops` tests decode every op strictly and its goldens replay the crate.
      'steamlaunch_direct_launch_verdict',
      'steamlaunch_enrich',
      'steamlaunch_install',
      'steamlaunch_launch_without_steam_once',
      'steamlaunch_play',
      'steamlaunch_route',
      'steamlaunch_stop',
      'steamlaunch_uninstall',
      'steamlaunch_update',
      // Phase 95 plan 01: the Steam bridge install ops (the tracer, `steambridge_resolve_launch_exe`). PROVEN:
      // `steambridge_dispatch::tests` drives the arm's two decodes, the not-ready answer and a stored-target answer over a
      // scripted store, and `gamelib-steambridge`'s own tests decode strictly and resolve every stored-target edge.
      // NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 95-13).
      // Phase 95 plan 10: shim placement. PROVEN: `steambridge_dispatch::tests` drives the arm's generated and strict decodes,
      // the not-ready answer, a typed refusal for an exe outside the bottle and a real placement over a temp bottle (the
      // built shim copied, the original kept as .gamelib-orig); `gamelib-steambridge`'s golden_place replays all 83 recorded
      // placements. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 95-13).
      // 95.1-07: the shared redist pass's own channel retired in 96.4-06 (the bridge install and launch run it in process).
      // 95.2-06: the whole bridge install of one game and its owed finish. PROVEN: `steambridge_dispatch::tests` drives each
      // arm's generated and strict decodes (an unknown member, another bottle, both or neither of settings and skip reason, a
      // relative bin dir), the not-ready and not-macos answers and the finish's `{ sent: false }`; `gamelib-steambridge`'s install
      // tests hold the entry rules, the cancel registration, the single flight, the depot exits and the owed finish. NOT
      // ATTEMPTED here: a live rustInvoke round trip (no TS caller until 95.2-15).
      'steambridge_install',
      'steambridge_install_finish',
      // 95.3-07: the bridge uninstall, the tracer of the maintenance ops. PROVEN: `golden_uninstall` replays all 7 recorded
      // uninstall_flow cases through `ops::dispatch` (the ordered engine and observe calls and the answer the TS driver
      // maps), `steambridge_dispatch::tests` drives the arm's generated and strict decodes (a planted bottle among them), the
      // not-ready answer and the not-macos answer, and `gamelib-steambridge`'s uninstall tests hold the entry rules, the single
      // flight, the reply mapping and the observe. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 95.3-15).
      'steambridge_uninstall',
      // 96.3-12: the remove-all-copies sweep of one Steam title: the safety pre-check and the removal of each copy, the app's own
      // per-game bridge bottle through the engine's guarded op, and the owner's one closing observe. PROVEN: `golden_remove_all_copies`
      // replays all 13 recorded remove_all_copies cases through `ops::dispatch` (the ordered steampoll, safety, engine and observe
      // calls and the `{ removed, refused, error? }` tally), `gamelib-steambridge`'s `maintenance::remove_all` tests hold the strict
      // decode, the bounds, the unresolved-root refusal, the unplaceable-copy refusal, the own-bottle-only rule, the shared flight and
      // the not-ready and shutting-down words, and `steambridge_dispatch::tests` drives the arm's generated and strict decodes and the
      // answers over the shell's boot contexts. NOT ATTEMPTED here: a live rustInvoke round trip (the TS handler that gathers the
      // facts is this plan's `steamRemoveAllCopies` registration; a live sweep is the operator's).
      'steambridge_remove_all_copies',
      // 95.3-10: the bridge update and verify. PROVEN: `golden_update` replays every recorded update_flow case and `golden_verify`
      // every verify_flow case through `ops::dispatch` (the ordered depot, library and follow-up calls and the answer the TS driver
      // maps), `steambridge_dispatch::tests` drives each arm's generated and strict decodes (a planted bottle, both or neither of
      // settings and skip reason, a repeated opt-in DLC id), the not-ready and not-macos answers, and
      // `steambridge_rpc_verify_and_update_answer_in_the_profile_language` runs both ops through the real channel over the shell's
      // own depot port under a `de` catalog. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 95.3-16).
      'steambridge_update',
      'steambridge_verify',
      // 97.1-11 (D-15): the DRM downloads' install-time warm-up, separate from the install and the update. PROVEN:
      // `gamelib-steambridge`'s `drm::prefetch` tests hold the strict decode, the three reply shapes, every failed stage's step word,
      // the progress frames and the not-applicable and invalid-appId arms over scripted sub-steps; `shutdown_drm` holds the one
      // `steambridge-drm` registrant and the quit; `drm_log_hygiene` holds the log lines; `steambridge_dispatch::tests` drives the
      // arm's generated and strict decodes and the not-ready answer; `real_crossover::prefetch_real_warm_cache` runs the op's work over
      // a copy of this Mac's warm caches and downloads nothing. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until
      // 97.1-12).
      'steambridge_drm_prefetch',
      // 96-13: the native bridge helper's quit-dialog question (its per-app stop channel retired in 96.4-06). PROVEN: `gamelib-steambridge`'s `helper::ops` tests
      // hold the registry answers (not-ready before boot, bad-args on any argument, `{ hosting }` following the registry, `{ stopped }`
      // for only the named app), and `steambridge_dispatch::tests` drives each arm's generated and strict decodes and the answers over
      // the installed helper context. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 96-17).
      'steambridge_helper_hosting',
      // 96-15: the rest of the helper on the wire (the ensure's channel retired in 96.4-06). PROVEN: `gamelib-steambridge`'s `helper::ops` tests hold
      // the ensure shape over a ready helper (status, port and the launch secret), its not-macos and shutting-down words with nothing
      // spawned, a refused spawn's own word, the guard reading's three kinds, the kick's outcomes and `bad-app-id` before any run, and the one
      // caller of the kick; `golden_helper_ready` and `golden_other_session` replay the recorded cases through the same machine;
      // `steambridge_dispatch::tests` drives each arm's generated and strict decodes and the answers over the installed helper
      // context. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 96-17).
      'steambridge_play_here',
      // 96.1-07: the bottle provision, its cancel and the discard. PROVEN: `gamelib-steambridge`'s `bottle::ops` tests hold the
      // strict decode of all three (the both-or-neither fallback, the object checks, the cancel id rule, every bound), the
      // answers over a scripted engine (a ready bottle reused with no call, a CrossOver and a built-in create with the pin
      // recorded, a refused name answered and never used as a path, a cancel nobody knew, a discard of only a bottle this
      // process created) and the not-ready and shutting-down words; `bottle::provision` holds the late-cancel removal;
      // `steambridge_dispatch::tests` drives each arm's generated and strict decodes over the installed bottle context.
      // NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 96.4 moves the install driver onto them).
      'steambridge_bottle_provision',
      'steambridge_bottle_provision_cancel',
      'steambridge_bottle_discard',
      // 96.2-11: the bridged launch session on the wire: the user's Stop and the phase query (the launch op retired in 97.3-17). PROVEN:
      // `gamelib-steambridge`'s `session::ops` tests hold the strict decode of all three (every member, the digits-only appId,
      // the launch's caps and UTF-16 bounds), the launch answering `started` at the wine spawn with the generation and no other
      // member while the child still runs, a refused spawn answering `started: false` with the session ended, the Stop ending the
      // session once and answering `false` after, the phase answering `starting`, `running` or `null`, the not-ready and
      // shutting-down words, and the dispatcher routing all three under the `steambridge` registrant;
      // `steambridge_dispatch::tests` drives each arm's generated and strict decodes and the answers over the installed session
      // context. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 96.2-12 gives the shims and 96.2-16 and
      // 96.2-18 move the callers).
      'steambridge_session_phase',
      // 97.3-05: the renderer's echo of a `head:` ack id. PROVEN: `steambridge_dispatch::session_tests` drives the strict decode, the not-installed
      // and unknown-id `false`, and the once-only confirm; `head_ack_timer_*` drive the 15 s expiry on a paused clock.
      'steambridge_dialog_displayed',
      'steambridge_session_stop',

      // Quick 261117-ubb -- the pinned libsteam_api.dylib resolver (macOS bridge helper). Its `steam_api_pin_resolve` channel retired
      // in 96.4-06 (no TS sender); the helper context calls `depot_dispatch::resolve_steam_api_pin` in process, and
      // `gamelib_depot::steam_api_pin` tests hold the cache, snapshot, CDN and every integrity failure.

      // Phase 86 plan 08 -- recent games, pass-through arms into the Tauri-free `gamelib-info`
      // crate. PROVEN: `golden_recent.rs` replays every 86-04 TS golden against the crate's op, and
      // `info_dispatch::tests` drives the arm's validation against a FakeHome host.
      // NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 86-09).
      'info_recent_add',
      'info_recent_remove',

      // Phase 86 plan 10 -- per-game overrides, pass-through arms into `gamelib-info`. PROVEN:
      // `golden_overrides.rs` replays every 86-04 TS golden against the crate's ops (results, image
      // listings and store bytes), and `info_dispatch::tests` drives the arms' validation against a
      // FakeHome host. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 86-11,
      // D-29 row 7).
      'info_overrides_attach',
      'info_overrides_get',
      'info_overrides_get_all',
      'info_overrides_set',

      // Phase 86 plan 12 -- anti-cheat, pass-through arms into `gamelib-info`. PROVEN:
      // `golden_anticheat.rs` replays every 86-04 TS golden (lookups and the recorded downloads)
      // against the crate's ops, and `info_dispatch::tests` drives the arms' validation against a
      // FakeHome host. NOT ATTEMPTED here: a live rustInvoke round trip (no TS caller until 86-13,
      // D-29 row 7).
      'info_anticheat_download',
      'info_anticheat_info',
      'info_anticheat_status',

      // Phase 86 plan 19 -- the CrossOver rating map, a pass-through arm into `gamelib-info`. PROVEN:
      // `golden_crossover.rs` replays every 86-06 TS golden (19 cases: the live index by entry count
      // and canonical-JSON SHA-256, the five rejections leaving the cache bytes identical, the
      // back-off, the bundled fallback, the rating map on three platforms) and `info_dispatch::tests`
      // drives the arm's validation. The one caller is the TS resolver `getCrossoverIndex`
      // (info/crossover.ts), whose request is proven by its own jest test.
      'info_crossover_rating_map',

      // Phase 86 plan 20 -- the umu id lookup, a pass-through arm into `gamelib-info`. PROVEN:
      // `golden_umu.rs` replays every direct `getUmuId` 86-06 TS golden (9 cases: the hit, the cached
      // null re-fetched, the expired truthy id kept, no store catalog, the 500 and the transport failure
      // writing nothing) request for request and cache byte for byte, and `info_dispatch::tests` drives
      // the arm's validation. The callers are the store managers' shims (86-23).
      'info_umu_get',

      // Phase 86 plan 22 -- the wiki game info lookup and the wiki cache clear, two pass-through arms into
      // `gamelib-info`. PROVEN: `golden_wiki.rs` replays all 31 wiki 86-06 TS goldens through
      // `info_wiki_get` (results, requests, cache bytes, the stale rules, the dotted title, the GOG
      // `tsOnly` requests) and proves the clear empties the wiki cache and leaves umu untouched, twice
      // over; `info_dispatch::tests` drives both arms' validation. The callers are the non-Steam shortcut
      // resolver's and `clearCache`'s shims (86-23).
      'info_wiki_get',
      'info_wiki_cache_clear',

      // Phase 87 plan 18's two wine runtime arms (`wine_runtime_is_installed`, `wine_runtime_download`) went in 88.1-19:
      // the launch's runtime check and download run in Rust, in process, over the crate's ops.

      // Phase 87 plan 20 -- the wine-manager ops, pass-through arms into `gamelib-wine`. PROVEN:
      // `golden_wine_manager.rs` replays every 87-07 TS golden (refresh, install, remove) against the
      // crate's ops, and `wine_dispatch::tests` drives the arms' validation and the not-ready answer.
      // The callers are the shims in enginewine/wineManager.ts (config.ts and the releasesInfoReady
      // listener); `wine_manager_refresh`, `wine_manager_install` and `wine_manager_list` went in 88.1-19 (Rust runs them in process).
      'wine_releases_info_ready',

      // Phase 87 plan 24 -- the two wine-core ops, pass-through arms into `gamelib-wine`. PROVEN:
      // `golden_wine_core.rs` replays the 87-08 TS vectors and goldens (19 valid_wine, 61 wine_env, 16
      // wine_command) against the crate's ops, and `wine_dispatch::tests` drives the arms' validation, the
      // legacy-key and no-wine answers and the not-ready answer. The caller of `wine_valid` is the
      // renderer's `wine.isValidVersion` (the `validWine` shim and the TS runner's `runWineCommand` twin were
      // deleted in 88.2-24); `wine_run_command` has no TS caller.
      'wine_valid',
      'wine_run_command',

      // Phase 87 plan 26 -- the two wine-discovery ops. PROVEN: `golden_discovery.rs` replays the 87-08 TS goldens
      // (33 macOS, 18 Linux) and the default-wine vectors against the crate, and `wine_dispatch::tests` drives the
      // arms' validation (one boolean or nothing, a fixed bad-args literal, not-ready before install) and the
      // shell's own DiscoveryHost. The callers are the `discoverAlternativeWine` shim (enginewine/wineDiscovery.ts);
      // the `discoverCrossover` intra-phase shim (enginewine/intraPhase.ts) went with the engine TS (87-56).
      'wine_discover_alternatives',
      'wine_discover_crossover',

      // Phase 87 plan 31 -- the engine's online flag. PROVEN: `engine_dispatch::tests` drives the arm's strict
      // decode (one object, one boolean) and its not-ready answer, `gamelib-engine`'s own test drives the op.
      // 98-09 (2026-12-18): the `setEngineOnline` shim is deleted and the arm has no TS caller; the connectivity owner calls
      // `rpc_engine_set_online` in process. The arm stays for 98-13.
      'engine_set_online',

      // Phase 87 plan 34 -- the DXVK family's one op. PROVEN: `wine_dispatch::tests` drives the arm's strict
      // decode (one object, a fixed bad-args literal, not-ready before install) and the shell's own host facts
      // (environment, Darwin release, public directory, online); `gamelib-wine`'s `golden_dxvk` and the
      // op's own test drive the install. The callers are the three `engineWineResolvers.ts` toggles and the
      // `dxvkInstallRemove` shim (enginewine/tools.ts).
      'wine_dxvk_install_remove',

      // Phase 87 plan 35 -- the Winetricks family's five arms. PROVEN: `wine_dispatch::tests` drives each arm's strict
      // decode (a fixed bad-args literal, the object and list shapes, not-ready before install), the shell's own
      // wine host facts and the install arm's per-verb answers; `gamelib-wine`'s `golden_winetricks` and
      // `run_for_game_guard` drive the ops. The callers are the three `engineWineResolvers.ts` Winetricks resolvers
      // and the `winetricksInstallVerbs` and `winetricksListInstalled` shims (enginewine/tools.ts).
      'wine_winetricks_apply',
      'wine_winetricks_available',
      'wine_winetricks_installed',

      // Phase 87 plan 36 -- the wine command on a game. PROVEN: `wine_dispatch::tests` drives the arm's strict
      // decode (a fixed bad-args literal, one object, not-ready before install) and the shell's own wine host facts;
      // `gamelib-wine`'s `run_for_game_guard` drives the guards and the spawn. The callers are the
      // `runWineCommandForGame` resolver (`engineWineResolvers.ts`), for the renderer and the launcher.
      'wine_run_command_for_game',
      // ... and its tool-button twin: the `callTool` registration (`engineWineResolvers.ts`) is its one caller.
      'wine_tool_call',

      // Phase 87 plan 42 -- the bottle, ledger and selection ops. PROVEN: `engine_dispatch::tests` drives each arm's
      // one-object decode (a fixed bad-args literal, not-ready before install) and the registry's change frame;
      // `gamelib-engine`'s own tests drive the ops (strict arguments, the ledger, the quiet selection clear).
      // 96.4-06 retired the survivor reap and the two ledger marks (no TS sender; the session and launch ops run them in process).
      // 96.1-09 retired the five bridge-only ones (the fallback creation and its cancel, the created-bottle removal and the two
      // creation markers); their engine ops stay in `gamelib-engine` for the in-process bridge engine. The callers are the shims in `enginewine/bottles.ts` and the bridge and engine files that use them.
      'engine_bottle_prepare',
      'engine_bottle_kill_wineserver',

      // Phase 87 plan 52 -- the launch-time engine step. PROVEN: `engine_dispatch::tests` drives each arm's one-object
      // decode (a fixed bad-args literal, not-ready before install); `gamelib-engine`'s own tests and the 77 launch
      // goldens drive the ops (the step, the deadline and its watch, the end of a launch, the settings overlay). The
      // callers are the shims in `enginewine/launch.ts`, reached through `launchEngineStep.ts` and the launcher.
      'engine_launch_select',
      'engine_launch_end',
      'engine_launch_settings_get',
      // Phase 87 plan 52: the renderer's getEngineState, through the resolver in `sidecar/engineWineResolvers.ts`.
      'engine_state_get',
      // Phase 87 plan 53: the renderer's `dialogDisplayed` ack of an `engine:` id, forwarded by `appShellFlowRegistration.ts`
      // through the `engineDialogDisplayed` shim. PROVEN: `engine_dispatch::tests` drives the arm's decode and not-ready.
      'engine_dialog_displayed',
      // Phase 87 plan 54: the Steam bridge's engine decisions (`enginewine/decision.ts` shims) and the CrossOver bin-dir
      // lookup (its shim is 87-55's). PROVEN: `engine_dispatch::tests` drives each arm's decode and not-ready.
      'engine_decide_launch',
      'engine_decide_creation',
      'engine_cx_resolve_bin_dir',
      // Phase 87 plan 55: the bridge's tool runs (`enginewine/runTool.ts` shims). PROVEN: `engine_dispatch::tests` drives each
      // arm's decode and not-ready.
      'engine_cancel',
      // Phase 87 plan 56a: the Wine tools' settings (`enginewine/toolSettings.ts` shim). PROVEN: `engine_dispatch::tests`
      // drives the arm's decode and not-ready.
      'engine_resolve_tool_settings',
      'engine_non_crossover_engine',
      // Phase 87 plan 56a: the first-need pinned-engine download (`enginewine/fallback.ts` shim). PROVEN: `engine_dispatch::tests`
      // drives the arm's decode and not-ready.
      'engine_fallback_ensure',
      // Phase 87 plan 70: the per-game bottle removal (`enginewine/bottles.ts` removeGameBottle shim). PROVEN:
      // `engine_dispatch::tests` drives the arm on a FakeHome context (removed, sibling intact).
      'engine_bottle_remove_per_game',
      // 95.1-14: the Steam game's per-game bridge bottle removal (the `removePerGameBridgeBottle` shim lands in 95.1-15).
      // PROVEN: `engine_dispatch::tests` drives the channel's resolution and the strict decode (an unknown member, a planted
      // bottle name among them, answers the bad-args word) and pins the engine's bridge prefix to `bridge_facts`;
      // `gamelib-engine`'s `golden_bridge_bottle_remove` replays the 26 recorded removals. NOT ATTEMPTED here: a live
      // rustInvoke round trip (no TS caller until 95.1-15).
      'engine_bottle_remove_bridge',
      // Phase 88 plan 12: the managers' known-fix launch overrides (`launchrust/knownFixes.ts` shim). PROVEN:
      // `knownfix_dispatch::tests` drives the arm's decode, not-ready and a seeded read.
      'knownfix_launch_overrides',
      // Phase 88 plan 12: the download manager's install-time remote fixes fetch (`launchrust/knownFixes.ts` shim).
      // PROVEN: `knownfix_dispatch::tests` drives the arm's decode, not-ready and the crate's strict decode.
      'knownfix_fetch_remote',
      // Phase 88 plan 13's two launcher arms (`knownfix_apply_profile_registry`, `knownfix_profile_overlay_env`) went in
      // 88.1-19: the launch reaches those ops in Rust, in process.
      // Phase 88 plan 14: the Steam bridge's registry fixes and overlay env (`launchrust/knownFixes.ts` shims).
      // PROVEN: `knownfix_dispatch::tests` drives each arm's decode, not-ready and the crate's strict decode.
      'knownfix_apply_registry',
      'knownfix_resolve_overlay_env',
      // Phase 88 plan 15: the Steam library's opt-in detected-fix report (`launchrust/knownFixes.ts` shim).
      // PROVEN: `knownfix_dispatch::tests` drives the arm's decode, not-ready and the crate's strict decode.
      'knownfix_report_detected',
      // Phase 88.1 plan 07: the managers' wrapper env (`launchrust/builders.ts` shim). PROVEN: `launch_dispatch::tests` drives the
      // arm's decode, not-ready and the crate's strict decode.
      'launch_setup_wrapper_env_vars',
      // Phase 88.1 plan 07: the managers' game env, wrapper list and tier-1 known-fix env, and the wine env wired with its callers
      // in 88.1-08. PROVEN: `launch_dispatch::tests` drives each arm's decode, not-ready and a real answer on a FakeHome.
      'launch_setup_env_vars',
      'launch_setup_wrappers',
      'launch_known_fix_env',
      // Phase 88.1 plan 08: the prefix check (`launchrust/builders.ts` shim). PROVEN: `launch_dispatch::tests` drives the arm's decode,
      // not-ready and a crossover wine's empty result over a FakeHome; `gamelib-launch`'s tests drive the crate's strict decode.
      'launch_verify_wine_prefix',
      // Phase 88.1 plan 11: the Epic status check (its shim is `launchrust/launchUtils.ts`). PROVEN: `launch_dispatch::tests` drives the arm's decode, not-ready and
      // the offline answer over a FakeHome; `gamelib-launch`'s `utils_pieces.rs` replays golden/epic_status over recorded exchanges.
      'launch_epic_service_offline',
      // Phase 88.1 plan 11: the prepare step (its shim is `launchrust/prepare.ts`). PROVEN: `launch_dispatch::tests` drives the arm's decode, not-ready, the
      // reply with its log and the host facts the shell reads; `gamelib-launch`'s `golden_launch.rs` replays golden/prepare_launch.
      'launch_prepare',
      // Phase 88.1 plan 12: the first half of the wine prepare step (its shim is `launchrust/prepare.ts`). PROVEN: `launch_dispatch::tests` drives the arm's decode,
      // not-ready and the reply; `gamelib-launch`'s `golden_launch.rs` replays the begin half of golden/prepare_wine.
      'launch_prepare_wine_begin',
      // Phase 88.1 plan 13: the second half of the wine prepare step (its shim is `launchrust/prepare.ts`). PROVEN: `launch_dispatch::tests` drives the arm's decode,
      // not-ready and the host facts the shell builds; `gamelib-launch`'s `golden_launch.rs` replays the finish half of golden/prepare_wine.
      'launch_prepare_wine_finish',
      // Phase 88.1 plan 14: `checkWineBeforeLaunch`, the wine self-heal (its shim is `launchrust/launchUtils.ts`). PROVEN: `launch_dispatch::tests` drives the arm's decode,
      // not-ready and the dismissal of a context with no dialog source; `gamelib-launch`'s `utils_pieces.rs` replays golden/check_wine.
      'launch_check_wine_before_launch',
      // Phase 88.2 plan 15: a runner command, helper class, as one streaming call (its shim is `launchrust/runner.ts`). PROVEN: `launch_dispatch::tests` drives the arm's decode,
      // not-ready, the host facts the shell builds and a real `/bin/sh` call; `gamelib-launch`'s `golden_runner.rs` and `runner_real.rs` drive the crate.
      'launch_runner_call',
      // Phase 88.2 plan 15: ending a runner run (`runnerKill` and `runnerAbort` in `launchrust/runner.ts`). PROVEN: `launch_dispatch::tests` drives each arm's decode, not-ready,
      // the false answer for an id no run holds and a real `/bin/sh` run ended by its stream id and by its abort id.
      'launch_runner_kill',
      'launch_runner_abort',
      // Phase 88.2 plan 17: the wine command and the winepath translation (`wineCommandRun` and `winePathGet` in `launchrust/runner.ts`). PROVEN:
      // `launch_dispatch::tests` drives each arm's decode, not-ready and the fixed bad-args, and a wine that is not installed refused without a spawn; `gamelib-launch`'s
      // `golden_wine_launch.rs` and `golden_wine_path.rs` drive the crate. (`launch_script_run`, a game's launch script, was retired in 88.3-19: the Rust funnel runs it in process.)
      'launch_wine_command',
      // Phase 88.2 plan 17: `spawnAsync`, the tracked kill, the kill of every tracked run and the running-game query (`spawnAsyncRun`, `trackedKill`, `trackedKillAll` and `gamesRunning` in
      // `launchrust/runner.ts`). PROVEN: `launch_dispatch::tests` drives each arm's decode, not-ready and the fixed bad-args, a real `/bin/sh` spawnAsync that answers its result and the OS's text
      // for a program that cannot start, a tracked kill that ends a real run by its key and a kill-all that ends the rest; `gamelib-launch`'s `golden_spawn_async.rs` drives the crate.
      'launch_spawn_async',
      'launch_tracked_kill',
      'launch_tracked_kill_all',
      'launch_games_running',
      // Quick 261204-l6w: the running-game list the quit dialog names (`gamesList` in `launchrust/runner.ts`). PROVEN: `launch_dispatch::tests` drives the arm's not-ready, the fixed
      // bad-args, `[]` over an empty registry and over helper-only runs (helpers are not games); `gamelib-launch`'s `stub_game.rs` reads the list over a real running game.
      'launch_games_list',
      // Phase 88.3 plan 06: one Play through the Rust launch funnel (`launch_run`, `RUST_LAUNCH_RUN`). PROVEN: `launch_dispatch::tests` drives the arm's decode, not-ready, the fixed bad-args and a full
      // run (native game, scripted manager hooks) that answers `{ status: 'done' }` after `launch_facts` and `launch`; `gamelib-launch`'s `funnel.rs` replays golden/funnel against the crate.
      'launch_run',
      // Phase 88.3 plan 12: the announcement of the games the shell re-adopted at boot (`announceReadoptedGames`, called from the sidecar's `frontendReady` on every delivery).
      // PROVEN: `launch_dispatch::tests` drives the arm's not-ready and fixed bad-args and, over a real surviving game, the boot scan, the announce answering 1 with a `playing` push, `launch_games_running` reading
      // true and the quit's kill ending it by its proof; `gamelib-launch`'s `readopt.rs` tests drive the crate.
      'launch_readopted_announce',
      // Phase 88.3 plan 13: the Wine window raiser (`raiseWineWindow`, the boot's `windowRaiser`). PROVEN: `launch_dispatch::tests` drives the arm's
      // not-ready, its fixed bad-args and the no-op answer off macOS; `gamelib-launch`'s `golden_window_raise.rs` replays every recorded TS case.
      'launch_window_raise',
      // Phase 91 plan 19: the Rust Epic install and update (the D-12 shims of 91-20 are their callers). PROVEN: `legendary_dispatch::tests` drives each arm's decode, not-ready and the
      // fixed bad-args (no echo), the crate's strict refusal, and a scripted install that answers `{ status: 'done' }` with the shell's runner host appended; `gamelib-legendary`'s
      // `golden_flows_install.rs` replays every recorded TS install and update.
      'legendary_install',
      'legendary_update',
      // Phase 91.1 plan 12: the signed-in check (the Epic sign-out and sign-in of that plan, `legendary_logout` and `legendary_login`, went native in 92.3-15: `login` and
      // `logoutLegendary`; the session probe, `legendary_probe`, left in 92.3-19 with the TypeScript probe pass). PROVEN: `legendary_dispatch::tests` drives the arm's decode, not-ready and fixed bad-args.
      'legendary_is_logged_in',
      // Phase 91.1 plan 17: the Epic mirror's boot pull. PROVEN: `legendary_dispatch::tests` drives the arm's decode, not-ready and fixed bad-args (no echo), and the snapshot over a seeded context equals the crate's own `mirror::snapshot`.
      'legendary_library_snapshot',
      // Phase 91.1 plans 21-23: the thin legendary stub's rustInvoke channels. PROVEN: `legendary_dispatch::tests` and the crate's own op tests; this gate only pins that no OTHER, undeclared arm has crept in.
      'legendary_games_list',
      'legendary_repair',
      'legendary_uninstall',
      'legendary_move_install',
      'legendary_import',
      'legendary_sync_saves',
      'legendary_change_install_path',
      'legendary_apply_mac_arch',
      'legendary_force_uninstall',
      'legendary_library_init',
      'legendary_refresh',
      'legendary_refresh_installed',
      'legendary_game_info',
      'legendary_get_install_info',
      'legendary_list_updateable',
      'legendary_launch_options',
      'legendary_extra_info',
      // Phase 91.2 plan 10: the Epic cache clear and `legendary cleanup` (`legendaryrust/cacheShims.ts`, called by `utils.ts` and `appshell/language.ts`). PROVEN: `legendary_dispatch::tests` drives the clear arm (the closed scope, the stores emptied, no host) and the cleanup arm (the host appended, the logout's abort id, the fixed bad-args), and the crate's `cache_ops.rs` drives both ops over the stand-in binary.
      'legendary_clear_cache',
      'legendary_cleanup',
      // Phase 92.1 plan 01: the twelve GOG library channels the 92.1 router reaches over `rustInvoke` (`gog_dispatch::rpc_gog_op`). PROVEN: `gog_dispatch::tests` drives the not-ready and fixed bad-args answers of every one, the runner host append, `disableLogs` from the stored setting, the mirror wait before a library-changing reply and the READY resend; `gogChannelParity.test.ts` holds the constants, tuples, arms and the crate's `ops` equal both ways.
      'gog_library_snapshot',
      'gog_install_info',
      'gog_list_updateable',
      'gog_extra_info',
      'gog_launch_options',
      'gog_refresh',
      'gog_refresh_installed',
      'gog_apply_mac_arch',
      'gog_change_pinned_status',
      'gog_executable',
      'gog_product_api',
      'gog_check_offline_installer',
      // Phase 92.1 plan 02 (2026-12-13): the GOG cache clear and the presence, achievements and playtime channels. PROVEN: gog_dispatch::tests drives the clear over an installed context, the optional arguments, the host append and the fixed bad-args of each.
      'gog_clear_cache',
      'gog_presence_setting_changed',
      'gog_achievements',
      'gog_achievements_clear',
      'gog_playtime_get',
      // Phase 92.1 plan 02 (2026-12-13): nine more GOG channels (install, update, move_install, repair, import, force_uninstall, sync_saves, redist_queue_element, probe_session). PROVEN: gog_dispatch::tests drives the strict install and update objects, the save shapes, the host append and the fixed bad-args of each; the six long ones are unbounded (a download, a copy, a verify, a gogdl cloud run).
      'gog_install',
      'gog_update',
      'gog_move_install',
      'gog_repair',
      'gog_import',
      'gog_force_uninstall',
      'gog_sync_saves',
      'gog_redist_queue_element',
      // Phase 92.1 plan 02 (2026-12-13): gog_uninstall, the first GOG write channel. PROVEN: gog_dispatch::tests drives the host append, the strict census and the reply after the installed-list frame.
      'gog_uninstall',
      // Phase 92.3 plan 01: the seventeen Amazon channels the 92.3 router reaches over `rustInvoke` (`nile_dispatch::rpc_nile_op`). PROVEN: `nile_dispatch::tests` drives the not-ready and fixed bad-args answers; `nileChannelParity.test.ts` holds the constants, tuples, arms and the crate's `ops` equal both ways.
      'nile_library_snapshot',
      'nile_refresh',
      'nile_refresh_installed',
      'nile_install_info',
      'nile_list_updates',
      'nile_change_install_path',
      'nile_change_version_pinned_status',
      'nile_install_state',
      'nile_install',
      'nile_update',
      'nile_repair',
      'nile_stop',
      'nile_uninstall',
      'nile_import',
      'nile_move_install',
      'nile_force_uninstall',
      'nile_stop_game',
      // Phase 92.3 plan 06: the sideload ops the 92.3 router reaches over `rustInvoke` (`sideload_dispatch::rpc_sideload_op`). PROVEN: `sideload_dispatch::tests` drives the not-ready and fixed bad-args answers and the crate op over an installed context; `sideloadChannelParity.test.ts` holds the constants, tuples, arms and the crate's `ops` equal both ways.
      'sideload_stop',
      'sideload_uninstall',
      'downloads_enqueue',
      'downloads_info',
      'downloads_is_running',
      'downloads_mark_quitting',
      // Phase 93 plan 14: the bridge hand-off's answer (`steam/downloadHandOff.ts`, deleted in Phase 98). PROVEN:
      // `downloads_handoff::tests` drives the arm's strict decode, the unknown-token refusal and a waiting run's answer.
      'downloads_run_settled',
      // Phase 94 plan 11: the shortcut exists check (`shortcutsResolvers.ts` resolver). PROVEN: `shortcuts_dispatch::tests`
      // drives the arm's decode, not-ready and a real exists answer on a FakeHome; `golden_paths.rs` replays the TS goldens.
      'shortcuts_exist',
      // Phase 94 plan 22: the shortcut writes (`humbleshortcuts/shortcuts.ts` resolvers). PROVEN: `shortcuts_dispatch::tests` drives each
      // arm's decode and not-ready, and the real add, remove and Steam round trips on a FakeHome; `golden_add.rs`, `golden_remove.rs`
      // and `golden_steam.rs` replay the TS goldens.
      'shortcuts_add',
      'shortcuts_remove',
      'shortcuts_steam_add',
      'shortcuts_steam_remove',
      'shortcuts_steam_is_added',
      // Quick 261128-7wv: the raw Windows shell-folder read (`readWindowsShellFolder`). PROVEN: `shortcuts_dispatch::tests` drives the arm's decode,
      // its fixed bad-args and the fake-source answers; `gamelib-shortcuts`' `registry` tests drive the real read on Windows.
      'windows_shell_folder_read',
      // Phase 94 plan 29 (D-24): the sidecar's remaining Humble call (`humbleOwnership.ts`; the probe and the signed-in read left in 92.3-19). PROVEN: `humble_dispatch::tests`
      // drives the op through `gamelib_humble::dispatch_sync` (not-ready before the context installs, the fixed bad-args, and the recorded answers).
      'humble_recompute_ownership',
      // 97.3-12: the composed bridge bottle settings of one app. PROVEN: `steambridge_dispatch::session_tests` drives the strict decode and the
      // not-ready word; `gamelib-steambridge`'s `head::settings` tests drive the runner, engine and stock arms and the live flag.
      'steambridge_bridge_bottle_settings',
      // 98-09 (2026-12-18): the sidecar connectivity mirror's boot seed (`online_monitor.ts`). PROVEN: `connectivity_native::tests` drives the arm's
      // no-argument decode and its not-ready answer, and the owner it reads (first round, the countdown, a renderer claim, the shutdown token).
      'connectivity_status',
      // 98-09 (2026-12-18): the mirror's fresh offline finding (`online_monitor.ts` `recheckConnectivity`). PROVEN: `connectivity_native::tests` drives the
      // arm's two-string decode (nine malformed shapes refused, the not-ready answer) and the owner it feeds (an online status moves to check-online, any other is ignored).
      'connectivity_recheck'
    ]
    const newArms = armNames.filter(
      (name) => name && !preExistingArms.includes(name)
    )
    expect(newArms).toEqual(['tray_set_icon'])
  })
})

describe('main.rs TRAY_SETTINGS has exactly one initialiser (Phase 35 Plan 06 task 3, live-gate defect 3)', () => {
  // The defect: the lock sat at file scope with TWO `get_or_init` call sites --
  // `get_or_init(TraySettingsSnapshot::default)` in the accessor and
  // `get_or_init(load_tray_settings)` in `.setup()`. Whichever ran first won permanently. The
  // accessor's caller is the sidecar reader thread, so a `recentGamesChanged` frame arriving
  // before `.setup()` reached its initialiser would latch the lock to ALL-FALSE defaults, turn
  // the real load into a silent no-op, and disable every tray setting for the whole run.
  //
  // THE PRIMARY GUARANTEE IS THE COMPILER, NOT THIS TEST. The lock is now private to an inline
  // `mod tray_settings_lock`, so a second initialiser outside it does not compile -- verified by
  // adding one, which failed with `error[E0425]: cannot find value TRAY_SETTINGS in this scope`.
  //
  // This test exists for the case the compiler cannot catch: someone adding a second
  // `get_or_init` INSIDE the module, or reintroducing a `default()` initialiser there. The
  // invariant is only expressible as "the file contains exactly one of these", so it is asserted
  // at source level, deliberately and with that limitation stated.
  const countOf = (haystack: string, needle: string) =>
    haystack.split(needle).length - 1

  test('exactly one get_or_init, and it is the real loader', () => {
    const code = loadMainRsCode()
    expect(countOf(code, 'TRAY_SETTINGS.get_or_init')).toBe(1)
    expect(countOf(code, 'TRAY_SETTINGS.get_or_init(load_tray_settings)')).toBe(
      1
    )
    expect(countOf(code, 'static TRAY_SETTINGS')).toBe(1)
  })

  test('RED direction: a default() initialiser is absent', () => {
    // Non-vacuity proof for the assertions above. This exact string is what shipped and what
    // made the race lossy: a second initialiser that latches all-false and never errors.
    const code = loadMainRsCode()
    expect(code).not.toContain(
      'TRAY_SETTINGS.get_or_init(TraySettingsSnapshot::default)'
    )
  })
})

describe('main.rs main-window devtools is gated on visibility (Phase 35 Plan 06 task 3, live-gate defect 2)', () => {
  // The defect: `open_devtools()` FORCES a window visible. Gated only on
  // `#[cfg(debug_assertions)]`, it ran after `startInTray`'s hide and put the window straight
  // back on screen. The operator's terminal showed both lines in sequence:
  //   [shell] startInTray: main window starts hidden
  //   [shell] devtools opened for 'main' webview (debug build)
  // ...and the window appeared normally, so startInTray was scored a fail.
  //
  // The precedent was already in this file: the LOGIN window's devtools call is gated
  // `#[cfg(debug_assertions)]` AND `if visible`. This call site had the first and not the second.
  //
  // Source-level because the behaviour needs a real webview; `is_visible()` is not reachable
  // from a unit test.
  const collapse = (s: string) => s.replace(/\s+/g, ' ')

  test('the main-window open_devtools() call sits inside an is_visible() gate', () => {
    const code = collapse(loadMainRsCode())
    expect(code).toContain(
      'match window.is_visible() { Ok(true) => { window.open_devtools();'
    )
  })

  test('RED direction: the pre-fix ungated shape is absent', () => {
    // Non-vacuity proof. The shipped-and-broken code matched the window and called
    // open_devtools() directly, with nothing between them. If that shape returns, startInTray
    // silently stops working in dev builds again -- and, worse, the live gate's step 5c becomes
    // vacuous, because a visible window then appears whether or not the noTrayIcon override works.
    const code = collapse(loadMainRsCode())
    expect(code).not.toContain('Some(window) => { window.open_devtools();')
  })
})

describe('main.rs debug devtools auto-open is skipped on Linux (quick 260930-ea0)', () => {
  // Source-level because the call sites need a real webview. main.rs's own
  // `devtools_auto_open_*` unit tests cover the predicate; this pin covers the WIRING: that
  // both debug auto-open sites consult it, and that no third `open_devtools()` call site
  // appears without going through it.
  //
  // The pre-existing `Ok(true) => { window.open_devtools();` pin above still guards the
  // visibility gate, so the platform gate sits OUTSIDE that match.
  const countOf = (haystack: string, needle: string) =>
    haystack.split(needle).length - 1
  const collapse = (s: string) => s.replace(/\s+/g, ' ')

  test('both debug auto-open sites consult should_auto_open_devtools', () => {
    const code = collapse(loadMainRsCode())
    expect(
      countOf(code, 'should_auto_open_devtools(std::env::consts::OS)')
    ).toBe(2)
  })

  test('there are exactly two open_devtools() call sites', () => {
    const code = collapse(loadMainRsCode())
    expect(countOf(code, '.open_devtools()')).toBe(2)
  })
})

describe('main.rs exitToTray is decided at close time (Phase 35 Plan 06 task 3, live-gate defect 1)', () => {
  // The defect: `exitToTray` was read from the `.setup()` startup snapshot and the close
  // handler was attached only when it was ALREADY true, so turning the setting on mid-session
  // did nothing until relaunch. Measured live: the app quit on the red traffic-light with
  // `exitToTray: true` on disk.
  //
  // This is a SOURCE-level gate because the behaviour needs a real window and a real
  // CloseRequested event, which no unit test can construct. The decision function itself is
  // covered by main.rs's own #[cfg(test)] mod (`close_hides_only_when_...`,
  // `a_setting_changed_after_startup_changes_the_close_decision`).
  test('the close handler decides from a FRESH config read, not the startup snapshot', () => {
    const code = loadMainRsCode()
    expect(code).toContain('should_hide_on_close(load_tray_settings())')
  })

  test('RED direction: the pre-fix shape (deciding from the startup snapshot) is absent', () => {
    // Non-vacuity proof for the assertion above. The shipped-and-broken code read
    // `tray_settings.exit_to_tray` -- the `.setup()`-local snapshot binding -- to decide
    // whether to attach the handler at all. If that token ever comes back, the mid-session
    // toggle silently stops working again with no other symptom.
    //
    // Deliberately asserts the SNAPSHOT-FIELD access, not the bare word `exit_to_tray`: the
    // struct field, the decision function and several comments all legitimately contain
    // `exit_to_tray`, and a gate that matches those would fail for reasons it was never
    // written to catch.
    const code = loadMainRsCode()
    expect(code).not.toContain('tray_settings.exit_to_tray')
  })
})

describe('main.rs tray Quit routes through the sidecar handleExit (todo 2026-10-05 tray-quit-bypasses-the-pending-operations-confirm)', () => {
  // The defect: `"quit" => app_handle.exit(0)` skipped the sidecar's `handleExit()`, so tray
  // Quit with a download running killed it with no "pending operations" confirm. The routing
  // POLICY (probe, then send, else exit) is covered by main.rs's own #[cfg(test)] mod
  // (`tray_quit_*`); this gate pins that the tray arm actually uses it.
  test('the tray "quit" arm does not exit directly', () => {
    const code = loadMainRsCode()
    const armMatch = code.match(/^\s*"quit" =>[^\n]*$/m)
    expect(armMatch).not.toBeNull()
    const arm = armMatch ? armMatch[0] : ''
    expect(arm).not.toContain('.exit(')
    expect(arm).toContain('quit_via_sidecar(app_handle, ')
  })

  test('quit_via_sidecar sends the sidecar quit channel and keeps exit(0) only as a fallback', () => {
    const code = loadMainRsCode()
    const fnIdx = code.indexOf('fn quit_via_sidecar(')
    expect(fnIdx).toBeGreaterThan(-1)
    const body = code.slice(fnIdx, code.indexOf('\n}', fnIdx))
    expect(body).toContain('SIDECAR_QUIT_CHANNEL')
    expect(body).toContain('route_quit_via_sidecar(')
    expect(body).toContain('.exit(0)')
    expect(code).toMatch(/const SIDECAR_QUIT_CHANNEL: &str = "quit";/)
  })
})

describe('main.rs Cmd+Q and the red X route through the sidecar handleExit (todo 2026-10-05 cmd-q-and-red-x-quit-bypass-the-pending-operations-confirm)', () => {
  // The defect: with `exitToTray` off the red X fell through `prevent_close()` (a bare early
  // return) and macOS Cmd+Q was AppKit's `terminate:`, so both reached `RunEvent::Exit` and
  // `shutdown_child()` with no "pending operations" confirm. Cmd+Q never emits `ExitRequested`
  // on macOS in the pinned tao (no `applicationShouldTerminate:`), so it is fixed by replacing
  // the default app menu's predefined Quit with a custom item, not by intercepting an event.
  // The routing POLICY and `close_request_action` are covered by main.rs's own #[cfg(test)]
  // mod (`quit_routing_*`, `tray_quit_*`); this block pins the wiring no unit test can reach.

  // Blank every double-quoted literal so a `{` / `}` inside a format string cannot skew the
  // brace depth of the scan below.
  // Per line: a stray `'"'` char literal elsewhere in the file must not desync the quote
  // pairing for everything after it, and a line-local desync cannot move a brace's offset
  // because blanking preserves each line's length.
  const blankStrings = (s: string) =>
    s
      .split('\n')
      .map((line) =>
        line.replace(
          /"(?:[^"\\]|\\.)*"/g,
          (m) => '"' + ' '.repeat(m.length - 2) + '"'
        )
      )
      .join('\n')

  const closeHandlerSlice = (code: string) => {
    const idx = code.indexOf('WindowEvent::CloseRequested')
    expect(idx).toBeGreaterThan(-1)
    const end = code.indexOf('});', idx)
    expect(end).toBeGreaterThan(idx)
    return code.slice(idx, end)
  }

  test('the main-window CloseRequested handler is NOT inside the tray-existence gate', () => {
    const code = blankStrings(loadMainRsCode())
    const closeIdx = code.indexOf('WindowEvent::CloseRequested')
    expect(closeIdx).toBeGreaterThan(-1)
    const gate = 'if !tray_settings.no_tray_icon {'
    let from = 0
    for (;;) {
      const at = code.indexOf(gate, from)
      if (at === -1 || at > closeIdx) break
      let depth = 0
      let closedAt = -1
      for (let i = at + gate.length - 1; i < code.length; i++) {
        if (code[i] === '{') depth++
        else if (code[i] === '}') {
          depth--
          if (depth === 0) {
            closedAt = i
            break
          }
        }
      }
      expect(closedAt).toBeGreaterThan(-1)
      // The gate must have closed BEFORE the close handler registration.
      expect(closedAt).toBeLessThan(closeIdx)
      from = at + gate.length
    }
  })

  test('the close handler prevents the close BEFORE handing off, routes via close_request_action, and never early-returns', () => {
    const code = loadMainRsCode()
    const handler = closeHandlerSlice(code)
    const preventIdx = handler.indexOf('api.prevent_close()')
    const routeIdx = handler.indexOf('quit_via_sidecar(')
    expect(preventIdx).toBeGreaterThan(-1)
    expect(routeIdx).toBeGreaterThan(-1)
    expect(preventIdx).toBeLessThan(routeIdx)
    expect(handler).toContain('close_request_action(')
    expect(handler).toContain('should_hide_on_close(load_tray_settings())')
    expect(handler).not.toMatch(/\breturn\s*;/)
  })

  test('the macOS app menu replaces the predefined Quit with a custom item that routes to the sidecar', () => {
    const code = loadMainRsCode()
    expect(code).toContain('const APP_MENU_QUIT_ID: &str = "app_menu_quit";')
    const fnIdx = code.indexOf('fn route_app_menu_quit_through_sidecar(')
    expect(fnIdx).toBeGreaterThan(-1)
    const body = code.slice(fnIdx, code.indexOf('\n}', fnIdx))
    expect(body).toContain('remove_at(')
    expect(body).toContain('APP_MENU_QUIT_ID')
    expect(body).toContain('CmdOrCtrl+Q')
    expect(body).toContain('on_menu_event')
    expect(body).toContain('quit_via_sidecar(')
    expect(code).toContain('route_app_menu_quit_through_sidecar(app')
    // .setup() reaches it: a call site other than the definition.
    expect(code.split('route_app_menu_quit_through_sidecar(').length - 1).toBe(
      2
    )
  })

  test('the .run closure observes ExitRequested but never prevents the exit', () => {
    const code = loadMainRsCode()
    const runIdx = code.indexOf('.run(move |app_handle, event|')
    expect(runIdx).toBeGreaterThan(-1)
    let closure = code.slice(runIdx)
    const stops = [closure.indexOf('\nfn '), closure.indexOf('\nmod ')].filter(
      (i) => i > 0
    )
    if (stops.length) closure = closure.slice(0, Math.min(...stops))
    expect(closure).toContain('RunEvent::ExitRequested')
    expect(closure).not.toContain('prevent_exit')
  })

  // Dock Quit (todo 2026-10-08 dock-quit-and-logout-bypass-the-pending-operations-confirm): a
  // runtime-added `applicationShouldTerminate:` on tao's delegate. The reply POLICY is covered by
  // main.rs's `terminate_reply_tests`; this pins the wiring no unit test can reach.
  test('Dock Quit is vetoed into quit_via_sidecar, and a power-off or an exit in progress is not', () => {
    const code = loadMainRsCode()
    const modIdx = code.indexOf('mod macos_terminate_veto {')
    expect(modIdx).toBeGreaterThan(-1)
    const mod = code.slice(modIdx, code.indexOf('\n}\n', modIdx))
    expect(mod).toContain('applicationShouldTerminate:')
    expect(mod).toContain('quit_via_sidecar(app, "Dock Quit")')
    expect(mod).toContain('NSWorkspaceWillPowerOffNotification')
    expect(code).toMatch(/macos_terminate_veto::install\(app\.handle\(\)\)/)
    // The shell's own exit must disarm the veto, or a confirmed quit could cancel itself.
    expect(code).toContain('macos_terminate_veto::mark_exiting()')
  })
})

describe('main.rs tray scope boundary (Phase 34.1 Plan 06 D-11, NARROWED by Phase 35 Plan 06 D-06)', () => {
  // This gate pinned all five of 34.1's declared tray exclusions. Phase 35 Plan 06
  // (D-06/REQ-35-04) deliberately DISCHARGED two of them: the recent-games submenu and
  // the About item are now in scope and shipped. Those two assertions are retired WITH
  // their requirement — recorded here rather than deleted silently, so a reader can see
  // that the bound moved by decision and not by someone deleting a failing line.
  //
  // The other three exclusions still hold and are still pinned. 35-06-SUMMARY.md records
  // them as STILL NOT DONE, and main.rs carries the same list inline.
  test('the tray still excludes the macOS dock menu and every devtools affordance', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('dock')
    // `openDevTools` (camelCase) is the ELECTRON API name from `tray_icon.ts:135`'s Debug
    // item — the thing that must not be ported into the Tauri tray. Deliberately NOT
    // `open_devtools` (snake_case): that is Tauri's own Rust API and main.rs legitimately
    // calls it twice under `#[cfg(debug_assertions)]` to auto-open devtools in dev. Pinning
    // the snake_case form would assert something that has never been true and has nothing to
    // do with this bound.
    expect(code).not.toContain('openDevTools')

    // Reload/Debug are asserted as MENU IDS, not as bare substrings. A bare
    // `not.toContain('Debug')` false-positives on `#[derive(Clone, Debug, PartialEq)]`,
    // which has nothing to do with a Debug menu item — a gate that fails for a reason it
    // was never written to catch teaches people to edit the gate instead of the code.
    expect(code).not.toContain('with_id("reload"')
    expect(code).not.toContain('with_id("debug"')
    expect(code).not.toContain('with_id("Reload"')
    expect(code).not.toContain('with_id("Debug"')
  })
})

describe('loadMainRsCode comment-stripping self-test (REQ-34.1-07)', () => {
  test('a bare comment mentioning TrayIconBuilder does not by itself satisfy the tray-construction gate', () => {
    // Simulates what would happen if the ONLY occurrence of "TrayIconBuilder" were a
    // comment -- proves the stripping helper, not the file's real code, is what's under
    // test here for the sibling "constructs a TrayIconBuilder" assertion above.
    const commentOnly = '// TrayIconBuilder is used below\nfn other() {}'
    const stripped = commentOnly
      .split('\n')
      .filter((line) => !line.trim().startsWith('//'))
      .map((line) => line.replace(/\/\/.*$/, ''))
      .join('\n')
    expect(stripped).not.toContain('TrayIconBuilder')
  })

  // Quick task `260905-foh`. The sibling of the comment-stripping self-test above, and written
  // for the same reason: it proves the HELPER -- here the arm-scraping regex -- not main.rs.
  //
  // It drives `DISPATCH_ARM_LINE_RE`/`DISPATCH_ARM_NAME_RE`, THE BINDINGS THE GATE ITSELF USES,
  // never a local copy of the pattern. That distinction is the whole test: the first draft
  // hardcoded its own `NARROW`/`WIDE` literals and was measured GREEN with the real gate
  // reverted to the narrow class -- proving a fact about regexes and nothing about this file.
  test('the arm scrape SEES a digit-bearing arm name -- the fail-open hole the widened character class closes', () => {
    // Two synthetic arms at the same 8-space indent the real scrape targets. `plain_arm` is
    // matched by either character class; `oauth2_begin` only by the widened one, so it is the
    // discriminating case.
    const synthetic = [
      '        RustInvokeChannel::PlainArm => {',
      '        RustInvokeChannel::Oauth2Begin => {'
    ].join('\n')

    const scraped = (synthetic.match(DISPATCH_ARM_LINE_RE) ?? []).map((line) =>
      dispatchArmName(line)
    )

    // Narrowing the shared binding back to `[a-z_]+` drops the second entry and fails here.
    expect(scraped).toEqual(['plain_arm', 'oauth2_begin'])

    // Stated separately so the failure message names the PROPERTY, not just an array diff:
    // an undeclared digit-bearing arm must never be absent from the set the gate subtracts
    // the allowlist from, because absence there reads as "declared".
    expect(scraped).toContain('oauth2_begin')
  })
})

/**
 * REQ-34.3-08 main.rs clipboard seam (Phase 34.3 Plan 03, D-01/D-02/D-07).
 *
 * This gate proves CONTINUED EXISTENCE of the Rust source shapes below -- the two
 * dispatch_rust_channel arms, their two pure helpers, the plugin registration, and every
 * #[cfg(test)] fn plan 34.3-03 added -- it does NOT and CANNOT prove the Cargo tests still
 * pass. This project's CI runs no cargo step at all (`.github/workflows/*.yml` contains
 * neither `cargo test` nor `cargo check`), so `cd src-tauri && cargo test` is hand-run, and
 * its hand-verified RED proof is recorded in `34.3-03-SUMMARY.md`. Adding a cargo step to CI
 * is a deliberately deferred idea (D-07's own rejected-alternatives list), not an oversight.
 *
 * All positive-existence assertions below run against `loadMainRsCode()`'s comment-stripped
 * output -- see this file's own Task 2 hardening (the block-comment stripper) for why that
 * matters here specifically: `fn clipboard_text_arg` et al. also appear in main.rs's own
 * prose (the doc comments above the arms name every one of these symbols), so an unstripped
 * gate could pass on comment text alone even if the real code were deleted.
 */
describe('REQ-34.3-08 main.rs clipboard seam (Phase 34.3 Plan 03, D-01/D-02/D-07)', () => {
  test('REQ-34.3-08 the clipboard_write_text dispatch arm exists', () => {
    expect(loadMainRsCode()).toContain(
      'RustInvokeChannel::ClipboardWriteText =>'
    )
    // Phase 71 D-04: the arm is a one-line call; the plugin write lives in the handler.
    const body = readHandlerBody(
      readTauriShellProductionSource(),
      'clipboard_write_text',
      4
    )
    expect(body).toContain('ClipboardWriteTextArgs::from_args(args)?')
    expect(body).toContain('app.clipboard()')
    expect(body).toContain('.write_text(a.text)')
  })

  test('REQ-34.3-08 the clipboard_read_text dispatch arm exists', () => {
    expect(loadMainRsCode()).toContain(
      'RustInvokeChannel::ClipboardReadText =>'
    )
    const body = readHandlerBody(
      readTauriShellProductionSource(),
      'clipboard_read_text',
      1
    )
    expect(body).toContain('clipboard_read_value(')
    expect(body).toContain('app.clipboard().read_text()')
  })

  // 71-19 vacuous pin found: `fn clipboard_text_arg` no longer exists in production (the hand
  // helper was replaced by the generated `ClipboardWriteTextArgs`); the old needle was satisfied
  // only by the `fn clipboard_text_arg_*` cargo test names. Re-pointed to the production construct.
  test('REQ-34.3-08 the clipboard write-args parse (ClipboardWriteTextArgs::from_args) exists', () => {
    expect(loadMainRsCode()).toContain('ClipboardWriteTextArgs::from_args')
  })

  test('REQ-34.3-08 the clipboard_read_value pure helper exists', () => {
    expect(loadMainRsCode()).toContain('fn clipboard_read_value')
  })

  test('REQ-34.3-08 the clipboard plugin is registered', () => {
    expect(loadMainRsCode()).toContain('tauri_plugin_clipboard_manager::init()')
  })

  test('REQ-34.3-08 the ClipboardExt trait is imported', () => {
    expect(loadMainRsCode()).toContain(
      'use tauri_plugin_clipboard_manager::ClipboardExt'
    )
  })

  // The real #[test] fn names plan 34.3-03 added to main.rs's #[cfg(test)] mod (verified by
  // direct read, not guessed) -- pinning the Cargo test module's continued existence against
  // a later refactor silently deleting it.
  const EXPECTED_CLIPBOARD_TEST_FN_NAMES = [
    'clipboard_text_arg_rejects_absent_args',
    'clipboard_text_arg_rejects_null',
    'clipboard_text_arg_rejects_number',
    'clipboard_text_arg_rejects_bool',
    'clipboard_text_arg_accepts_empty_string',
    'clipboard_text_arg_accepts_nonempty_string',
    'clipboard_text_arg_ignores_trailing_args',
    'clipboard_read_value_empty_string_is_not_null',
    'clipboard_read_value_nonempty_string_round_trips',
    'clipboard_read_value_propagates_error'
  ]

  test('REQ-34.3-08 every clipboard #[cfg(test)] fn plan 34.3-03 added still exists', () => {
    // D-10 raw: targets Rust test text (the clipboard cargo test fn names)
    const code = loadMainRsCode(readTauriShellSource())
    for (const fnName of EXPECTED_CLIPBOARD_TEST_FN_NAMES) {
      expect(code).toContain(`fn ${fnName}`)
    }
  })

  test('REQ-34.3-08 / D-05 no-fix: shutdown_child() is NOT called inside the app_relaunch arm body', () => {
    // Narrow, scoped to the app_relaunch arm's own body -- shutdown_child legitimately exists
    // as a method AND is legitimately called from the RunEvent::Exit handler (WR-03), so a
    // blanket substring check would be wrong. REQ-34.3-06 resolved to NO FIX: main.rs's own
    // comment above this arm (see Task 1's docstring citation) records that RunEvent::Exit
    // already fires and already kills the sidecar before the process re-execs.
    const armBody = readHandlerBody(
      loadMainRsCode(readTauriShellProductionSource()),
      'app_relaunch',
      1
    )
    expect(armBody).toContain('app.restart()')
    // Phase 83: the method takes the caller's grace, so the old zero-arg text would now pass
    // vacuously; the open-paren form catches a call with any argument.
    expect(armBody).not.toContain('shutdown_child(')
  })

  test('REQ-34.3-08 / D-05 no-fix: shutdown_child( has exactly one call site in the whole shell, inside handle_exit (the RunEvent::Exit path)', () => {
    const code = loadMainRsCode()
    const calls = code.match(/shutdown_child\(/g) ?? []
    const definitions = code.match(/fn shutdown_child\(/g) ?? []
    // Exactly one definition, and one call once the definition is excluded.
    expect(definitions.length).toBe(1)
    expect(calls.length - definitions.length).toBe(1)
    const exitBody = readTopLevelFnBody(code, 'handle_exit', 5)
    expect(exitBody.match(/shutdown_child\(/g)?.length ?? 0).toBe(1)
  })

  test('REQ-34.3-08 / D-02 zero-capability-grant: capabilities/default.json contains no "clipboard" string', () => {
    const capabilitiesRaw = readFileSync(CAPABILITIES_PATH, 'utf-8')
    expect(capabilitiesRaw).not.toContain('clipboard')
  })
})

// Phase 34.4.1 Plan 22 (F-6 Defect A, REQ-34.4.1-GAP-07): a static pin, from the JS suite,
// on the Rust-side directional asymmetry between the two cookie-read arms. Neither TS test
// double nor Rust unit test alone can observe this: `humble_login_cookies` and
// `humble_login_cookies_for_domain` each call the SAME `cookie_domain_matches` function with
// their arguments in OPPOSITE orders on purpose (the poll's page-host-first question vs. the
// census's cookie-domain-first question). A future "simplification" that collapsed the two
// arms into one, or silently swapped one arm's argument order to match the other, would break
// either the login poll (spike 014a's proven direction) or the disconnect census (this plan's
// fix) -- and neither this file's OWN existing gates nor any TS-side mock would catch it,
// because both arms still compile, both still resolve the same `{ total, matched }` shape, and
// the divergence is purely in argument ORDER inside a match arm body. This describe block
// extracts each arm's body from the (comment-stripped) source and pins the exact call shape.
describe('REQ-34.4.1-GAP-07 both humble cookie-read arms keep their proven-correct cookie_domain_matches direction (Plan 22, F-6 Defect A)', () => {
  test('both arms exist in source', () => {
    const code = loadMainRsCode()
    expect(code).toContain('fn rpc_humble_login_cookies(')
    expect(code).toContain('fn rpc_humble_login_cookies_for_domain(')
  })

  test('humble_login_cookies (the poll arm) still calls cookie_domain_matches with the caller-supplied host FIRST', () => {
    const code = loadMainRsCode()
    const armBody = readHandlerBody(code, 'humble_login_cookies')
    // The poll's direction, unedited by Plan 22: host (caller-supplied) first, the cookie's
    // own domain second.
    expect(armBody).toContain('cookie_domain_matches(host, c.domain())')
    // And NOT the census direction anywhere in this arm's body.
    expect(armBody).not.toContain('cookie_domain_matches(d, Some(domain))')
  })

  test("humble_login_cookies_for_domain (the census arm) calls cookie_domain_matches with the cookie's OWN domain FIRST", () => {
    const code = loadMainRsCode()
    const armBody = readHandlerBody(code, 'humble_login_cookies_for_domain')
    // The census's direction: the cookie's own domain (from the match on c.domain()) first,
    // the fixed target `domain` second -- mirrors humble_login_clear_cookies's own filter.
    expect(armBody).toContain('cookie_domain_matches(d, Some(domain))')
    // And NOT the poll's direction anywhere in this arm's body.
    expect(armBody).not.toContain('cookie_domain_matches(host, c.domain())')
  })
})

// Quick 260831-q93 (D-35-29-01): a static pin, from the JS suite, on the census arm's
// label-independent Epic fallback. This is the ONLY layer that can observe this defect.
// No TS mock can reach it (every TS test drives a seam double, so the Rust arm is not in
// the picture at all) and no Rust unit test can reach it either (the arm needs a live
// AppHandle and a live WKWebView; `mod tests` in main.rs can drive neither). That gap is
// exactly how the defect survived: `humble_login_cookies_for_domain` rejected
// `no-window:{label}` on EVERY Epic call for the whole of phase 35 while both suites stayed
// green, because "the read never returned anything" is not a property either suite asserts.
//
// Every assertion below is SOURCE-LEVEL only. None of them, individually or together, is
// evidence that the probe reads a real cookie — that is a live logout's job alone
// (this quick task's Task 3), and the identical gates were green throughout the entire
// period the probe returned nothing.
describe('D-35-29-01 (quick q93) the census arm falls back to the label-independent default-store read for Epic domains', () => {
  /**
   * The census handler's body, read through `readHandlerBody` (Phase 71 D-10): the dispatcher arm
   * is a one-line call, the body lives in `login_window/humble_cookies.rs`. `readHandlerBody`
   * throws (rather than calling `expect()`) when the fn is missing, duplicated or near-empty, so
   * this can be driven over a synthetic counterexample inside `censusFallbackViolations` below
   * without the counterexample run polluting this test's own assertion count.
   */
  function extractCensusArmBody(code: string): string {
    return readHandlerBody(code, 'humble_login_cookies_for_domain')
  }

  /**
   * The gate itself, expressed as a violation LIST rather than a pile of `expect`s, so the
   * negative self-test below can run the very same logic over a regressed arm and prove it
   * comes back non-empty. A gate that cannot fail its own counterexample is not a gate.
   *
   * Whitespace is collapsed entirely before matching because rustfmt is free to re-wrap any
   * of these expressions across lines (it already wraps the real `existing_window` binding
   * differently from the source literal a reader would guess), and a gate that a reformat
   * can silently satisfy or silently break is worse than no gate.
   */
  function censusFallbackViolations(code: string): string[] {
    const noWs = extractCensusArmBody(code).replace(/\s+/g, '')
    const violations: string[] = []
    if (!noWs.includes('letexisting_window=app.get_webview_window(label);')) {
      violations.push(
        'the arm does not bind `existing_window` from app.get_webview_window(label)'
      )
    }
    // Phase 40 plan 04 (D-15, T-40-04-07/-08) OR'd `store_logout_cookie_domain_matches`
    // into this guard so GOG/Amazon reach the same no-window census path. That is a
    // deliberate WIDENING, but the original pin was a bare substring on the
    // un-parenthesised two-term shape, so the extension broke it and left `test:ci` red
    // while the arm was more correct than before — a gate convicting correct code.
    //
    // Match the guard EXPRESSION instead of one literal spelling of it: require the
    // `existing_window.is_none() &&` conjunction, then require the Epic check somewhere
    // inside the conjoined condition. This still fails if the conjunction is dropped, if
    // the Epic check is deleted, or if the guard is replaced wholesale (all three proved
    // by the negative self-tests below), while tolerating further OR'd terms and the
    // operand order rustfmt or a later widening might choose.
    const guardCondition = noWs.match(/existing_window\.is_none\(\)&&([^{]*)\{/)
    if (
      !guardCondition ||
      !defined(guardCondition[1], 'guard condition').includes(
        'epic_cookie_domain_matches(domain)'
      )
    ) {
      violations.push(
        'the Epic fallback guard (existing_window.is_none() && epic_cookie_domain_matches(domain)) is missing'
      )
    }
    if (
      !noWs.includes('default_data_store_cookies_for_domain(app,domain,&names)')
    ) {
      violations.push(
        'the arm never reaches default_data_store_cookies_for_domain'
      )
    }
    // The regressed shape collapses to EXACTLY this string. The fixed shape cannot produce
    // it: it binds `existing_window` first and resolves it separately, below the guard.
    if (noWs.includes('app.get_webview_window(label).ok_or_else(')) {
      violations.push(
        'the arm still resolves the window straight into an unconditional no-window ok_or_else'
      )
    }
    const guardIdx = noWs.indexOf('existing_window.is_none()')
    const noWindowIdx = noWs.indexOf('no-window:')
    if (guardIdx < 0 || noWindowIdx < 0 || guardIdx > noWindowIdx) {
      violations.push(
        'the Epic fallback guard does not precede the no-window error path'
      )
    }
    return violations
  }

  test('POSITIVE: the real census arm satisfies every fallback requirement', () => {
    expect(censusFallbackViolations(loadMainRsCode())).toEqual([])
  })

  test('the no-window error is still REACHABLE for non-Epic callers (the guard narrows, it does not delete)', () => {
    // Humble/GOG/Amazon are all still routed through a live Tauri-managed window here, so
    // they must keep falling through to the unchanged error. A fallback that swallowed the
    // error path for everybody would also pass the POSITIVE test above.
    const armBody = extractCensusArmBody(loadMainRsCode())
    expect(armBody).toContain(
      'humble_login_cookies_for_domain:no-window:{label}'
    )
  })

  test('NEGATIVE self-test: this gate REJECTS the exact pre-fix arm shape it exists to catch', () => {
    // The verbatim pre-fix shape — the one that rejected
    // `humble_login_cookies_for_domain:no-window:{label}` on all five Epic hosts of every
    // live logout while this suite stayed green.
    const regressedArm = [
      'pub(crate) fn rpc_humble_login_cookies_for_domain(args: &[Value], app: &AppHandle) -> Result<Value, String> {',
      '    let label = args',
      '        .first()',
      '        .and_then(|v| v.as_str())',
      '        .ok_or_else(|| "humble_login_cookies_for_domain:bad-args".to_string())?;',
      '    let domain = args',
      '        .get(1)',
      '        .and_then(|v| v.as_str())',
      '        .ok_or_else(|| "humble_login_cookies_for_domain:bad-args".to_string())?;',
      '    let window = app',
      '        .get_webview_window(label)',
      '        .ok_or_else(|| format!("humble_login_cookies_for_domain:no-window:{label}"))?;',
      '    let all = window.cookies().map_err(|e| e.to_string())?;',
      '    Ok(serde_json::json!({ "total": all.len(), "matched": [] }))',
      '}'
    ].join('\n')

    const violations = censusFallbackViolations(loadMainRsCode(regressedArm))
    expect(violations.length).toBeGreaterThan(0)
    expect(violations).toEqual(
      expect.arrayContaining([
        expect.stringContaining('does not bind `existing_window`'),
        expect.stringContaining('fallback guard'),
        expect.stringContaining(
          'never reaches default_data_store_cookies_for_domain'
        ),
        expect.stringContaining('unconditional no-window ok_or_else')
      ])
    )
  })

  /**
   * NARROWNESS for the Phase 40 widening above. Relaxing the guard pin from a bare
   * substring to an expression match is only safe if it still convicts the removal it
   * exists to prevent — so drive it over arms that keep the Phase 40 shape but delete the
   * Epic term, and over one that severs the `existing_window.is_none()` conjunction.
   * Neither is caught by any other check in the list (both still bind `existing_window`
   * and still reach `default_data_store_cookies_for_domain`), so a false PASS here would
   * be invisible everywhere else in this suite.
   */
  // The clear arm carries a byte-identical guard, so every mutation below is anchored on
  // the census arm's OWN return statement. Without that anchor a plain `.replace()` would
  // edit the first (clear-arm) occurrence, leave the census arm untouched, and the
  // assertion would fail for a reason unrelated to what it is testing.
  //
  // The guard is matched by a whitespace-tolerant REGEX, never a literal: `cargo fmt`
  // re-wrapped it once (ec530001e), the multi-line literal stopped matching, `.replace()`
  // became a no-op and both NARROWNESS cases failed for the very reason their own comment
  // warns about. Capture groups 1-5 carry the source's own whitespace through, so the
  // mutated text differs from the original ONLY by the mutation, whatever rustfmt chose.
  const CENSUS_GUARD_RE =
    /(if\s+)existing_window\.is_none\(\)(\s*&&\s*\(\s*)epic_cookie_domain_matches\(domain\)(\s*\|\|\s*store_logout_cookie_domain_matches\(domain\)\s*\)\s*\{\s*return default_data_store_cookies_for_domain\(app, domain, &names\);)/

  function censusGuardMatches(code: string): number {
    return code.match(new RegExp(CENSUS_GUARD_RE.source, 'g'))?.length ?? 0
  }

  test('NARROWNESS anchor: the census arm guard matches the whitespace-tolerant pattern exactly once', () => {
    expect(censusGuardMatches(loadMainRsCode())).toBe(1)
  })

  test('NARROWNESS: the widened guard pin still REJECTS an arm that keeps the disjunction but drops the Epic term', () => {
    const code = loadMainRsCode()
    // Drop `epic_cookie_domain_matches(domain) ||`, keep the parenthesised remainder.
    const epicTermDeleted = code.replace(
      CENSUS_GUARD_RE,
      (_m, ifKw: string, andOpen: string, rest: string) =>
        `${ifKw}existing_window.is_none()${andOpen}${rest.replace(
          /^\s*\|\|\s*/,
          ''
        )}`
    )
    // Guard against the edit silently no-opping — a narrowness test that mutated nothing
    // would pass for the wrong reason (this repo has recorded exactly that failure).
    expect(epicTermDeleted).not.toEqual(code)
    expect(censusFallbackViolations(epicTermDeleted)).toEqual(
      expect.arrayContaining([expect.stringContaining('fallback guard')])
    )
  })

  test('NARROWNESS: the widened guard pin still REJECTS an arm whose Epic check is no longer conjoined with is_none()', () => {
    const code = loadMainRsCode()
    const conjunctionSevered = code.replace(
      CENSUS_GUARD_RE,
      (_m, ifKw: string, andOpen: string, rest: string) =>
        `${ifKw}true${andOpen}epic_cookie_domain_matches(domain)${rest}`
    )
    expect(conjunctionSevered).not.toEqual(code)
    expect(censusFallbackViolations(conjunctionSevered)).toEqual(
      expect.arrayContaining([expect.stringContaining('fallback guard')])
    )
  })

  test('the default-store census helper exists, is macOS-gated, and adds NO wry .cookies() round trip (F-34.4.2-12)', () => {
    const code = loadMainRsCode()
    const fnIdx = code.indexOf('fn default_data_store_cookies_for_domain(')
    expect(fnIdx).toBeGreaterThan(-1)
    // The cfg attribute sits immediately above the fn, as it does on the clear-side twin.
    const preamble = code.slice(Math.max(0, fnIdx - 200), fnIdx)
    expect(preamble).toContain('#[cfg(target_os = "macos")]')

    const bodyEnd = code.indexOf('\n}', fnIdx)
    expect(bodyEnd).toBeGreaterThan(fnIdx)
    const body = code.slice(fnIdx, bodyEnd)
    // Reads the process-wide default store — no window handle, so `with_webview`
    // reentrancy (the other half of the reproduced deadlock) is not in play.
    expect(body).toContain('WKWebsiteDataStore::defaultDataStore(mtm)')
    expect(body).toContain('cookie_store.getAllCookies(&completion)')
    expect(body).not.toContain('with_webview')
    // The deadlock trigger itself: wry's own blocking getter, banned on this path.
    expect(body).not.toContain('.cookies()')
    // Census direction, same as the arm it backs: the cookie's OWN domain first.
    expect(body).toContain(
      'cookie_domain_matches(&c.domain().to_string(), Some(&filter_domain))'
    )
  })
})

// Phase 34.4.1 Plan 23 (F-6 Defect B): a static guard, from the JS suite, against a future
// revert of humble_login_clear_cookies to the attempted-count shape this plan closes. Neither
// a Rust unit test (which can't drive the real match arm end-to-end without a live WKWebView)
// nor any TS-side mock can observe a regression here -- the bug is entirely in what expression
// the Rust arm computes its returned count from, a source-level property this file's existing
// convention (extracting arm bodies from comment-stripped source) is built to pin.
describe('REQ-34.4.1-06 (Plan 23, F-6 Defect B) humble_login_clear_cookies never returns the pre-removal attempted count', () => {
  test('the stripped source contains no matching.len()-style pre-computed delete count', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('matching.len()')
  })

  test('the arm references verified_delete_count on every platform (macOS and non-macOS branches)', () => {
    const code = loadMainRsCode()
    const matches = code.match(/verified_delete_count\(/g) ?? []
    expect(matches.length).toBeGreaterThanOrEqual(2)
  })

  test("the macOS branch references WKWebsiteDataStore's removal API, not wry's delete_cookie()", () => {
    const code = loadMainRsCode()
    expect(code).toContain('removeDataOfTypes_forDataRecords_completionHandler')
  })

  test('this file would catch a reintroduction of matching.len() as the returned delete count (self-test, temporarily broke and restored during Task 3 -- see 34.4.1-23-SUMMARY.md)', () => {
    // Simulates exactly the regression the first test above guards against: an arm body
    // that reverts to the pre-removal attempted-count shape.
    const regressed = `
        RustInvokeChannel::HumbleLoginClearCookies => {
            let matching: Vec<_> = window.cookies().unwrap();
            let deleted = matching.len();
            Ok(Value::Number(deleted.into()))
        }
    `
    expect(regressed).toContain('matching.len()')
  })
})

// Phase 34.4.1 Plan 24 (WR-07 + F-4): research Pitfall 3 in the flesh. `main.rs:1114-1116`
// (pre-Plan-24) claimed WR-07 was "enforced by the grep gate in this plan's own acceptance
// criteria, not by intent alone" -- a claim that was FALSE and misdirected two live gate
// operators, both of whom reported the title bar read the framework default ("Tauri app").
// A grep gate proving `.title(` is never hard-coded can only establish the ABSENCE of the
// prohibited value; it structurally cannot establish the PRESENCE of a tracking one. Every
// assertion below is a SOURCE-LEVEL check only. None of them, individually or together, can
// prove the live title bar tracks Humble's document title, or that the window actually
// raises -- both remain plan 29 item 1's job alone, named explicitly in each test's own
// title so a future reader who only sees a red/green dot still learns what did NOT close.
describe('WR-07 (Plan 24) title-tracking hook + F-4 visible-only presentation gating -- static half only, live half owned by plan 29 item 1', () => {
  /**
   * Scans forward from `openMarker`'s FIRST `{` and returns the full brace-matched block
   * (inclusive of both braces), counting depth rather than relying on a second string
   * marker -- this arm's `if visible` block contains a nested closure with its own braces
   * (`on_document_title_changed`'s callback) plus a `"...len={}"` format string, so a
   * naive "next known statement" marker would be fragile against reordering inside the
   * block. A `{}` pair inside a Rust string literal still nets to zero depth change, so it
   * does not perturb the outer match.
   */
  function extractBracedBlock(code: string, openMarker: string): string {
    const markerIdx = code.indexOf(openMarker)
    expect(markerIdx).toBeGreaterThan(-1)
    const braceStart = code.indexOf('{', markerIdx)
    expect(braceStart).toBeGreaterThan(-1)
    let depth = 0
    let i = braceStart
    for (; i < code.length; i++) {
      if (code[i] === '{') depth++
      else if (code[i] === '}') {
        depth--
        if (depth === 0) break
      }
    }
    expect(depth).toBe(0)
    return code.slice(markerIdx, i + 1)
  }

  test("on_document_title_changed is present in source -- static proof only, NOT proof the OS title bar tracks Humble's document title (that is plan 29 item 1)", () => {
    const code = loadMainRsCode()
    expect(code).toContain('on_document_title_changed')
  })

  // D-29-04 (gap cycle 3, plan 33). WebKit reports a transient EMPTY document title
  // mid-navigation -- the live gate saw 22 -> 0 -> 42 -- and applying it dropped the
  // document title from the bar and back again, because `login_window_title(origin,
  // Some(""))` falls through its own `!title.is_empty()` guard to the bare origin.
  //
  // The composer was already correct. The defect was that the CALLBACK called it with a
  // value it should have discarded, so the guard belongs at the callback, and this test
  // asserts it there -- ordered BEFORE any lock or set_title, since a guard that runs
  // after the write it is meant to prevent guards nothing.
  test('D-29-04: an EMPTY document title short-circuits before set_title, so the previous title survives', () => {
    const code = loadMainRsCode()
    const cbIdx = code.indexOf('.on_document_title_changed(')
    expect(cbIdx).toBeGreaterThan(-1)
    const cb = code.slice(cbIdx, cbIdx + 3000)

    const guardIdx = cb.indexOf('if title.is_empty()')
    const setTitleIdx = cb.indexOf('window.set_title(')
    const lockIdx = cb.indexOf('title_origin')

    expect(guardIdx).toBeGreaterThan(-1)
    expect(setTitleIdx).toBeGreaterThan(-1)
    // The ORDER is the property, not mere presence of both tokens.
    expect(guardIdx).toBeLessThan(setTitleIdx)
    expect(guardIdx).toBeLessThan(lockIdx)
    // The skip stays observable: "fired and ignored" and "never fired" are different
    // diagnoses, and only a logged skip separates them.
    expect(cb.slice(guardIdx, setTitleIdx)).toContain('SKIPPED len=0')
  })

  test('always_on_top never appears in non-comment source (F-4) -- proves the persistent-pin option was never wired, NOT that the one-shot raise plan 29 item 1 must observe actually happens', () => {
    const code = loadMainRsCode()
    // No exemption window: the one window that floated over a frontmost game (the bridge invite
    // picker) was removed in quick 261120-pp4, so every window stays pin-free.
    expect(code.includes('always_on_top')).toBe(false)
  })

  // AMENDED Phase 34.4.1 gap cycle 3, plan 33 (D-29-05). This test previously asserted
  // `expect(chain).not.toContain('.title(')` -- a blanket ban on the method.
  //
  // That measured the WRONG PROPERTY, and D-29-05's fix is what exposed it. WR-07 prohibits a
  // hard-coded APPLICATION title -- "the loaded document's own title must show, never a
  // hard-coded 'GameLib'". It does NOT prohibit an ORIGIN-DERIVED provisional title, and the
  // repo already builds exactly that elsewhere via `login_window_title(&origin, None)`. A
  // blanket ban forbids the correct construct alongside the prohibited one.
  //
  // The gate was amended rather than the code bent to satisfy it. Bending code to satisfy an
  // unpassable gate is a recorded failure on this project; so is a gate that is non-vacuous,
  // RED-proven, and still guards nothing. This version is strictly stronger in the direction
  // that matters: the old one could not have distinguished `.title("GameLib")` from
  // `.title(login_window_title(...))`, because it rejected both.
  test("no WebviewWindowBuilder chain passes a STRING LITERAL to .title( -- WR-07's negative half, amended: the prohibited thing is a hard-coded title, not the method", () => {
    const code = loadMainRsCode()
    // All the WebviewWindowBuilder call sites in this file (humble_login_open,
    // humble_login_clear_storage; the reveal post's chain was deleted by 94-32) -- each chain runs from its
    // `tauri::WebviewWindowBuilder::new(` call to its own `.build()`.
    const chainStarts = [
      ...code.matchAll(/tauri::WebviewWindowBuilder::new\(/g)
    ]
    expect(chainStarts.length).toBeGreaterThanOrEqual(3)
    for (const match of chainStarts) {
      const start = match.index ?? 0
      const end = code.indexOf('.build()', start)
      expect(end).toBeGreaterThan(start)
      const chain = code.slice(start, end + '.build()'.length)

      // The prohibited shape: a literal, in any of Rust's string forms.
      expect(chain).not.toMatch(/\.title\(\s*"/)
      expect(chain).not.toMatch(/\.title\(\s*r#*"/)
      expect(chain).not.toMatch(/\.title\(\s*format!/)

      // Whatever DOES reach .title( must be the origin-derived composer, so a future
      // `.title(some_other_string_var)` cannot slip through the literal check above.
      for (const t of chain.matchAll(/\.title\(([^)]*)/g)) {
        expect(t[1]).toContain('login_window_title(')
      }
    }
  })

  // D-29-05's POSITIVE half, and the reason it is a separate test: the amended negative test
  // above still cannot establish PRESENCE. The recorded asymmetry (main.rs's own WR-07
  // CORRECTION comment) is that a grep gate proving `.title(` is never hard-coded establishes
  // only the ABSENCE of the prohibited value -- it structurally cannot establish that the
  // required one is there. This test closes exactly that half at the source level.
  //
  // It does NOT close the live half. Whether the operator still SEES a "Tauri app" flash
  // between presentation and first title application is a visual, timing-dependent
  // observation owned by the gap-cycle-3 live gate (plan 35).
  test("D-29-05: humble_login_open's visible block builds an ORIGIN-DERIVED provisional title, so the window never presents as the framework default", () => {
    const code = loadMainRsCode()
    const arm = humbleLoginOpenHandlerBody(code)
    const visibleIdx = arm.indexOf('if visible {')
    expect(visibleIdx).toBeGreaterThan(-1)

    // The provisional title is set inside the visible block -- the hidden reveal/clear
    // windows have no title bar for a title to matter on (T-34.4.1-82).
    const visibleBlock = arm.slice(visibleIdx, visibleIdx + 4000)
    expect(visibleBlock).toContain('.title(login_window_title(&origin, None))')
  })

  test(".inner_size(/.center()/.focused(true)/on_document_title_changed appear ONLY inside humble_login_open's if-visible block -- the adjacent-already-present gating Plan 18 introduced and nothing had ever tested; proves source placement only, never that the operator actually saw the window raised (plan 29 item 1)", () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)

    const visibleBlock = extractBracedBlock(armBody, 'if visible {')
    const visibleStart = armBody.indexOf(visibleBlock)
    expect(visibleStart).toBeGreaterThan(-1)
    const beforeVisible = armBody.slice(0, visibleStart)
    const afterVisible = armBody.slice(visibleStart + visibleBlock.length)

    const presentationTokens = [
      '.inner_size(',
      '.center()',
      '.focused(true)',
      'on_document_title_changed'
    ]
    for (const token of presentationTokens) {
      // Load-bearing: each token must actually be found inside the block (guards
      // against a future refactor silently dropping one of the four presentation
      // calls without any test noticing).
      expect(visibleBlock).toContain(token)
      expect(beforeVisible).not.toContain(token)
      expect(afterVisible).not.toContain(token)
    }
  })

  test('the hidden storage-clear WebviewWindowBuilder chain gained neither the title hook nor the F-4 presentation calls', () => {
    const code = loadMainRsCode()
    const hiddenWindowsBody = readHandlerBody(
      code,
      'humble_login_clear_storage'
    )

    for (const token of [
      'on_document_title_changed',
      '.inner_size(',
      '.center()',
      '.focused(true)'
    ]) {
      expect(hiddenWindowsBody).not.toContain(token)
    }
    // The one hidden builder left (the reveal post's was deleted by 94-32) stays explicitly non-visible.
    expect((hiddenWindowsBody.match(/\.visible\(false\)/g) ?? []).length).toBe(
      1
    )
  })

  // Quick task 261003-nsk, Task 2 (D-3): the visible Humble sheet narrows from 900 to 572,
  // and narrowed again to 464x592 on 2026-10-03 (same CGWindowList measurement method);
  // the pristine Epic window (a DIFFERENT form layout, out of scope by D-3) stays 900. Two
  // helpers mirroring the file's existing find-start-then-find-end slicing idiom (identical
  // in shape to the sibling copies already defined in other describe blocks in this file).
  function extractPristineLoginFnBody(code: string): string {
    const start = code.indexOf('fn open_pristine_epic_login_window(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    return code.slice(start, end)
  }

  test("Guard 1 (D-3): humble_login_open's if-visible block carries the narrowed 464-wide sizing call and no longer carries the former 900-wide one", () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    const visibleBlock = extractBracedBlock(armBody, 'if visible {')
    expect(visibleBlock).toContain('.inner_size(464.0, 592.0)')
    // Scoped to this block only -- a file-wide negative would red on Epic's own legitimate
    // 900 at a different call site, which D-3 requires to stay (see Guard 2 below).
    expect(visibleBlock).not.toContain('.inner_size(900.0, 700.0)')
  })

  test("Guard 1 self-test (RED proof): a synthetic visible block still carrying the pre-fix 900-wide call fails this guard's positive clause", () => {
    const synthetic = [
      'pub(crate) fn rpc_humble_login_open(args: &[Value], app: &AppHandle) -> Result<Value, String> {',
      '  if visible {',
      '    builder = builder.inner_size(900.0, 700.0);',
      '  }',
      '}'
    ].join('\n')
    const code = loadMainRsCode(synthetic)
    const armBody = humbleLoginOpenHandlerBody(code)
    const visibleBlock = extractBracedBlock(armBody, 'if visible {')
    expect(visibleBlock).not.toContain('.inner_size(464.0, 592.0)')
  })

  test('Guard 2 (D-3 scope guard): open_pristine_epic_login_window keeps its own 900-wide sizing call, unaffected by the narrowed Humble sheet', () => {
    const code = loadMainRsCode()
    const pristineBody = extractPristineLoginFnBody(code)
    expect(pristineBody).toContain('.inner_size(900.0, 700.0)')
  })

  test("Guard 2 self-test (RED proof): a synthetic pristine body narrowed to 572 fails this guard's positive clause", () => {
    const synthetic = [
      'fn open_pristine_epic_login_window(',
      ') {',
      '  window_builder = window_builder.inner_size(572.0, 700.0);',
      '}',
      '#[cfg(target_os = "macos")]'
    ].join('\n')
    const code = loadMainRsCode(synthetic)
    const pristineBody = extractPristineLoginFnBody(code)
    expect(pristineBody).not.toContain('.inner_size(900.0, 700.0)')
  })
})

// Phase 34.5 Plan 27 (F-34.5-G6-04, T-34.5-G6-22/23/39): the login window shows no
// origin indicator, so the operator cannot tell which site they are entering
// credentials into. Both assertions below are scoped to the humble_login_open arm's
// OWN comment-stripped body (armStart -> the next arm's own start marker), never an
// unfiltered file-wide search -- this plan's own justifying prose names `on_navigation`
// repeatedly (explaining why it must NOT be used here), so a naive unscoped count would
// be satisfied by the prose alone even if the real arm still used it.
describe('F-34.5-G6-04 (Plan 27) login window origin title driven from on_page_load, never on_navigation', () => {
  // Quick 260927-o3h: finds the FIRST `{` at or after `headerIdx` and walks forward tracking
  // brace depth, returning the substring strictly between that `{` and its matching `}`.
  // Throws on unbalanced input rather than returning a partial slice, so a malformed source
  // fails loudly instead of producing a silently-wrong region for the assertions below to run
  // against. Brace-counting is safe over this region: the only nearby string literal carrying
  // braces is the origin-banner `eprintln!`'s `len={}` format, which is itself balanced.
  function sliceBracedBlock(body: string, headerIdx: number): string {
    const openIdx = body.indexOf('{', headerIdx)
    if (openIdx === -1) {
      throw new Error(
        'sliceBracedBlock: no opening brace found at or after headerIdx'
      )
    }
    let depth = 0
    for (let i = openIdx; i < body.length; i++) {
      if (body[i] === '{') {
        depth++
      } else if (body[i] === '}') {
        depth--
        if (depth === 0) {
          return body.slice(openIdx + 1, i)
        }
      }
    }
    throw new Error(
      'sliceBracedBlock: unbalanced braces -- no matching closing brace found'
    )
  }

  test("POSITIVE: the title-refresh call (set_title) lives inside the arm's .on_page_load( hook body", () => {
    const armBody = humbleLoginOpenHandlerBody(loadMainRsCode())
    const pageLoadStart = armBody.indexOf('.on_page_load(')
    expect(pageLoadStart).toBeGreaterThan(-1)
    const pageLoadEnd = armBody.indexOf('.build()', pageLoadStart)
    expect(pageLoadEnd).toBeGreaterThan(pageLoadStart)
    const pageLoadBlock = armBody.slice(pageLoadStart, pageLoadEnd)
    expect(pageLoadBlock).toContain('set_title(')
  })

  // Quick 260927-o3h REGRESSION (D-01, D-02). Without this test, nothing notices the guard
  // being deleted: the POSITIVE test above asserts only that `set_title(` appears SOMEWHERE
  // in the slice to `.build()`, which a fully unguarded call satisfies identically. This test
  // is two-sided: it pins both that `set_title` sits INSIDE the `is_started` guard, and that
  // the two statements D-02 protects (the `page_load_origin` write and the macOS
  // `update_native_login_bar_origin` call, quick-261029-osq -- formerly the banner eval) sit
  // OUTSIDE it -- with anti-vacuity controls proving those two statements still exist in the
  // closure at all, so deleting them outright could not turn the negative assertions green for
  // the wrong reason.
  //
  // The `on_page_load` closure is sliced alone, to the following `.build()` (the
  // `.on_navigation(` closure that used to follow it is deleted, quick-261029-osq).
  //
  // What turns this red once landed: (1) the guard is deleted and the call runs on both
  // events again -- the guard header is absent; (2) the guard is widened to the whole
  // `if visible {` block -- the origin write and the macOS bar update fall inside the guarded
  // slice and the two negative assertions fire; (3) `set_title` is moved out of the guard --
  // the positive assertion fires; (4) the origin write or the bar update is deleted to satisfy
  // the negatives -- the two control assertions fire. What it does NOT cover: this is a
  // source-shape gate, not a behavioural one -- it cannot observe a title bar.
  test('quick 260927-o3h REGRESSION: the on_page_load set_title refresh is guarded to PageLoadEvent::Started only, while the page_load_origin write and the macOS native-bar origin update keep running on both events', () => {
    const armBody = humbleLoginOpenHandlerBody(loadMainRsCode())
    const pageLoadStart = armBody.indexOf('.on_page_load(')
    expect(pageLoadStart).toBeGreaterThan(-1)
    const buildStart = armBody.indexOf('.build()', pageLoadStart)
    expect(buildStart).toBeGreaterThan(pageLoadStart)
    const onPageLoadClosure = armBody.slice(pageLoadStart, buildStart)

    // Anti-vacuity control: proves both protected statements still exist in the closure
    // BEFORE checking that neither sits inside the guard below.
    expect(onPageLoadClosure).toContain('page_load_origin.lock()')
    expect(onPageLoadClosure).toContain('update_native_login_bar_origin(')

    const guardHeaderIdx = onPageLoadClosure.indexOf('if is_started {')
    expect(guardHeaderIdx).toBeGreaterThan(-1)
    const guardedBlock = sliceBracedBlock(onPageLoadClosure, guardHeaderIdx)

    expect(guardedBlock).toContain('set_title(')
    expect(guardedBlock).not.toContain('page_load_origin.lock()')
    expect(guardedBlock).not.toContain('update_native_login_bar_origin(')
  })

  // RETIGHTENED AGAIN (quick-261029-osq): the sentinel-only .on_navigation( closure is
  // deleted with the injected cancel strip (the strip was the only sender of the sentinel). The
  // invariant this guard protects is unchanged and now simpler: NO on_navigation-driven
  // login-watch relay -- the arm has no .on_navigation( closure at all, and the relay is
  // driven only by .on_page_load( (spike 013: 5 of 8 on_navigation events were third-party
  // iframes).
  test('NEGATIVE/RETIGHTENED: the humble_login_open arm has no .on_navigation( call -- the login-watch relay is driven only by on_page_load', () => {
    const armBody = humbleLoginOpenHandlerBody(loadMainRsCode())
    expect((armBody.match(/\.on_navigation\(/g) ?? []).length).toBe(0)
    expect(armBody).toContain('.on_page_load(')
  })

  test('the login_window_title pure helper exists (AppHandle-free, mirrors clipboard_text_arg/login_window_url_arg)', () => {
    expect(loadMainRsCode()).toContain('fn login_window_title(')
  })

  test('the arm seeds its shared origin state from the validated open URL before .build()', () => {
    const armBody = humbleLoginOpenHandlerBody(loadMainRsCode())
    const seedIdx = armBody.indexOf('Arc::new(Mutex::new(origin.clone()))')
    const buildIdx = armBody.indexOf('.build()')
    expect(seedIdx).toBeGreaterThan(-1)
    expect(buildIdx).toBeGreaterThan(seedIdx)
  })
})

// Phase 34.5 Plan 27 (F-34.5-G6-05): black-on-black text in Amazon's verification-code
// field, unreadable until highlighted. Scoped to the same humble_login_open arm body as
// the describe block above, using the same extraction pattern this file already uses
// throughout (armStart -> the next arm's own start marker).
describe('F-34.5-G6-05 (Plan 27) login window requests a light interface style', () => {
  test('the humble_login_open arm requests .theme(Some(tauri::Theme::Light)) on the visible builder', () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    expect(armBody).toContain('.theme(Some(tauri::Theme::Light))')
  })
})

// Phase 34.4.2 Plan 01 (REQ-34.4.2-01..10): the two Tauri-managed login-window handle
// resolvers this phase's later plans (02/04) build against, plus the machine-enforced
// EPIC-UNTOUCHED scope guard that keeps this phase off the pristine Epic surface.
//
// PHASE_34_4_2_NEW_SYMBOLS is the extensible symbol list Test 3 below asserts absent from the
// pristine function's own sliced body. Plans 02, 03 and 04 MUST append their own new symbol
// names to this array as they land -- that is how the scope guard stays current without each
// plan inventing its own version of it.
const PHASE_34_4_2_NEW_SYMBOLS = [
  'login_window_ns_window',
  // Plan 07 (AppKit SHEET presentation -- supersedes Plan 02's child-window attachment,
  // operator's binding design decision 2026-08-04, `34.4.2-LIVE-GATE.md`'s "Binding Design
  // Decision" section):
  'present_login_window_as_sheet',
  'dismiss_login_window_sheet',
  'PRESENTED_LOGIN_SHEETS',
  'MAIN_WINDOW_LABEL',
  // Plan 08 (mandated close affordance -- Esc backstop, REQ-34.4.2-03). quick-261029-osq
  // dropped LOGIN_CANCEL_EXFIL_PATH / is_login_cancel_request / login_cancel_strip_script (the
  // injected strip and its sentinel are deleted) and added the native bar's cancel target and
  // origin updater. install_native_login_bar is DELIBERATELY NOT listed: the GOG pristine
  // window (open_pristine_epic_login_window, which this list is asserted absent from) calls it
  // for its own sheet; Test 1 of the Plan 08 describe pins its presence instead.
  'LoginSheetCancelTarget',
  'update_native_login_bar_origin',
  'request_login_sheet_cancel',
  'request_login_sheet_cancel',
  // Plan 11 (WR-07/WR-01 fixes -- 34.4.2-REVIEW.md):
  'register_presented_login_sheet',
  // Plan 14 (T-34.4.2-39/-41 single-flight guard on visible login windows):
  'PENDING_VISIBLE_LOGIN_WINDOW',
  'PENDING_VISIBLE_LOGIN_WINDOW_TTL',
  'pending_login_entry_is_stale',
  'clear_pending_visible_login_window'
]

// Phase 34.4.2 Plan 13 (operator decision D-A): the in-field autofill glyph mechanism --
// originally Plan 03's `login_window_wk_webview`/glyph-request channel and Plan 04's
// synthesized-right-click poster -- was DELETED, not disabled. These names MOVED here from
// PHASE_34_4_2_NEW_SYMBOLS: a name that no longer exists in the source cannot meaningfully be
// asserted absent from the two pristine Epic regions alone (that guard is now vacuous for
// these names), while asserting their FILE-WIDE absence is strictly stronger and is what the
// describe block below (Test 1) actually does.
const PHASE_34_4_2_REMOVED_AUTOFILL_SYMBOLS = [
  'login_window_wk_webview',
  'AUTOFILL_EXFIL_PATH',
  'AutofillRequest',
  'parse_autofill_request',
  'autofill_glyph_script',
  'css_rect_center_in_view',
  'clamp_point_to_view_bounds',
  'synth_autofill_mouse_event',
  'post_autofill_right_click',
  'LAST_AUTOFILL_POST',
  'AUTOFILL_POST_DEBOUNCE',
  'AUTOFILL_POST_DEBOUNCE_MAP_CAP',
  'GAMELIB_AUTOFILL_GLYPH'
]

// Tests 3 and 4 below encode a LOCKED USER SCOPE DECISION (2026-08-04): Epic is implemented
// LAST, after all other runners (Humble/GOG/Amazon) are ported and proven, because Epic's
// problems are unresolved (the parked deterministic pre-auth 403, the zero-injection
// constraint the pristine surface exists to satisfy, and the standing hCaptcha/UA
// constraint). This is NOT a technical limitation the code happens to have -- it is a
// decision the user made. Loosening either test requires the user's decision to change, not a
// planner's judgement.
describe('Phase 34.4.2 Plan 01 — login-window handle resolvers and the Epic scope guard', () => {
  /**
   * Slices `code` from `fn open_pristine_epic_login_window(` (inclusive) to the next
   * top-level `#[cfg(target_os = "macos")]` attribute (exclusive) -- the identical "next
   * top-level item" boundary this plan's own acceptance criteria pin against a raw `git diff`.
   * Asserts both bounds were actually found before slicing (an `indexOf` miss returning -1
   * must fail loudly rather than silently slice from the file start).
   */
  function extractPristineLoginFnBody(code: string): string {
    const start = code.indexOf('fn open_pristine_epic_login_window(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    return code.slice(start, end)
  }

  /**
   * Slices `code` from `define_class!(` (inclusive, the ONLY `define_class!(` call in this
   * file) to `impl EpicPristineNavDelegate {` (exclusive) -- the delegate's own trailing
   * `impl` block that follows the macro invocation. Asserts both bounds were actually found
   * before slicing, mirroring `extractPristineLoginFnBody`'s own discipline (Phase 34.4.2 Plan
   * 03, REQ-34.4.2-10: this is the pristine surface's OTHER machine-checkable body, alongside
   * `open_pristine_epic_login_window` itself).
   */
  function extractEpicPristineNavDelegateBody(code: string): string {
    const end = code.indexOf('impl EpicPristineNavDelegate {')
    expect(end).toBeGreaterThan(-1)
    // The define_class! that immediately precedes the impl (Phase 71 D-10: not the first in the combined text).
    const start = code.lastIndexOf('define_class!(', end)
    expect(start).toBeGreaterThan(-1)
    return code.slice(start, end)
  }

  // RE-ANCHORED (Phase 34.4.2 Plan 13, operator decision D-A): the end marker used to be
  // `fn login_window_wk_webview(`, which Plan 13 deleted (its sole caller,
  // `post_autofill_right_click`, went with it -- an orphan, not its own defect). Re-anchored
  // on `const PRESENTED_LOGIN_SHEETS_CAP` -- the next surviving top-level item after
  // `login_window_ns_window` -- rather than deleting this test, per this plan's own
  // instruction that Test 1 must not be dropped.
  // quick-261029-o1w: DELIBERATELY UPDATED. The resolver now falls back to `get_window(` so the
  // GOG pristine sheet (a plain `tauri::Window`) is reachable. Epic stays free-floating because
  // the resolver is only asked about presented/about-to-be-presented labels and Epic's label is
  // never registered -- the pristine body not containing `register_presented_login_sheet` is
  // already covered by PHASE_34_4_2_NEW_SYMBOLS (Test 3 below).
  test('Test 1: login_window_ns_window resolves via get_webview_window first, then falls back to get_window( (quick-261029-o1w, GOG sheet)', () => {
    const code = loadMainRsCode()
    const start = code.indexOf('fn login_window_ns_window(')
    expect(start).toBeGreaterThan(-1)
    const end = code.indexOf('const PRESENTED_LOGIN_SHEETS_CAP', start)
    expect(end).toBeGreaterThan(start)
    const fnBody = code.slice(start, end)
    expect(fnBody).toContain('get_webview_window(')
    expect(fnBody).toContain('get_window(')
    expect(fnBody.indexOf('get_webview_window(')).toBeLessThan(
      fnBody.indexOf('get_window(')
    )
  })

  // Test 2 (formerly "login_window_wk_webview references with_webview") DELETED (Phase 34.4.2
  // Plan 13, operator decision D-A): its subject, `login_window_wk_webview`, was deleted along
  // with the poster it existed solely to serve. Its absence is now asserted permanently by
  // `PHASE_34_4_2_REMOVED_AUTOFILL_SYMBOLS`, below.

  // GENERALIZED by Phase 34.4.2 Plan 03 (REQ-34.4.2-10): this guard used to check only
  // `open_pristine_epic_login_window`'s sliced body. It now runs the SAME
  // `PHASE_34_4_2_NEW_SYMBOLS` loop against `EpicPristineNavDelegate`'s sliced body too, so any
  // symbol a FUTURE plan appends to the array is automatically checked against BOTH pristine
  // regions with no further test edits -- the guard's coverage grows by mechanism, not by a
  // planner remembering to duplicate a hardcoded check for each new region.
  test("Test 3 (SCOPE GUARD, REQ-34.4.2-10, LOCKED USER SCOPE DECISION): neither open_pristine_epic_login_window NOR EpicPristineNavDelegate references any of this phase's new symbols", () => {
    const code = loadMainRsCode()
    const pristineBody = extractPristineLoginFnBody(code)
    const delegateBody = extractEpicPristineNavDelegateBody(code)
    for (const symbol of PHASE_34_4_2_NEW_SYMBOLS) {
      expect(pristineBody).not.toContain(symbol)
      expect(delegateBody).not.toContain(symbol)
    }
  })

  test('Test 4 (SCOPE GUARD, REQ-34.4.2-10, LOCKED USER SCOPE DECISION): the pristine slice still contains its pre-existing critical members -- proves this phase removed nothing from a surface it is not allowed to touch', () => {
    const pristineBody = extractPristineLoginFnBody(loadMainRsCode())
    expect(pristineBody).toContain(
      'addLocalMonitorForEventsMatchingMask_handler'
    )
    expect(pristineBody).toContain('makeFirstResponder')
    expect(pristineBody).toContain('NSEvent::removeMonitor')
    for (const selector of ['paste:', 'copy:', 'cut:', 'selectAll:', 'undo:']) {
      expect(pristineBody).toContain(selector)
    }
  })

  test('Test 5 (SUPERSEDED 2026-08-04, now POSITIVE, REQ-34.4.2-01/-03): the comment-stripped source CONTAINS beginSheet_completionHandler and endSheet exactly once each -- this negative was inverted by Plan 07 per the operator\'s binding design decision of 2026-08-04 (`34.4.2-LIVE-GATE.md`\'s "Binding Design Decision" section), responding to F-34.4.2-01/-02 (the child-window mechanism this negative used to protect went live-CONFIRMED unresponsive after minimize/restore and undismissable)', () => {
    const code = loadMainRsCode()
    expect(code).toContain('beginSheet_completionHandler')
    expect((code.match(/beginSheet_completionHandler/g) ?? []).length).toBe(1)
    expect(code).toContain('endSheet')
    expect((code.match(/endSheet/g) ?? []).length).toBe(1)
  })
})

// Phase 34.4.2 Plan 02 (REQ-34.4.2-01/02/03/04/05/08/10), SUPERSEDED 2026-08-04 by Plan 07's
// AppKit SHEET presentation (`present_login_window_as_sheet`/`dismiss_login_window_sheet`),
// per the operator's binding design decision recorded in `34.4.2-LIVE-GATE.md`'s "Binding
// Design Decision" section: the child-window attach/detach mechanism this describe block
// originally asserted went live-CONFIRMED broken (F-34.4.2-01/-02 -- unresponsive after
// minimize/restore, could not be closed). This block's tests are now INVERTED (Tests 1-4)
// or RETIRED (Test 5) to assert the sheet-presentation design and forbid the old mechanism,
// for the Tauri-managed login surface (Humble/GOG/Amazon -- REQ-34.4.2-10's locked scope,
// unchanged from Plan 01) -- alongside the permanent negatives that keep Tauri's own
// `.parent(` builder call and a focus-driven re-raise out (Tests 7/8, unchanged).
// PHASE_34_4_2_NEW_SYMBOLS (above) already carries this plan's three current symbol names
// (renamed by Plan 07), so Plan 01's own Test 3/Test 4 scope guard covers them without any
// change to that describe block; Test 9 below re-asserts the same absence directly, scoped
// to this plan's own file section, so deleting either describe block still leaves a guard
// in place.
describe('Phase 34.4.2 Plan 02 — AppKit sheet presentation (superseded from child-window attachment, 2026-08-04)', () => {
  /**
   * Scans forward from `openMarker`'s FIRST `{` and returns the full brace-matched block
   * (inclusive of both braces), counting depth rather than relying on a second string
   * marker. Mirrors the identical helper the WR-07 describe block (above) already uses --
   * kept as a local copy rather than a shared export since neither block currently imports
   * from the other.
   */
  function extractBracedBlock(code: string, openMarker: string): string {
    const markerIdx = code.indexOf(openMarker)
    expect(markerIdx).toBeGreaterThan(-1)
    const braceStart = code.indexOf('{', markerIdx)
    expect(braceStart).toBeGreaterThan(-1)
    let depth = 0
    let i = braceStart
    for (; i < code.length; i++) {
      if (code[i] === '{') depth++
      else if (code[i] === '}') {
        depth--
        if (depth === 0) break
      }
    }
    expect(depth).toBe(0)
    return code.slice(markerIdx, i + 1)
  }

  // quick-261029-o1w: DELIBERATELY UPDATED 1 -> 2 call sites. The second is GOG's sheet
  // (now `open_pristine_login_sheet`, renamed and shared with Epic by quick-261029-utr); the arm's own count stays 1.
  test('Test 1 (INVERTED 2026-08-04, updated quick-261029-o1w, updated quick-261029-utr): present_login_window_as_sheet( is CALLED exactly twice in the file -- once inside the humble_login_open arm, once inside open_pristine_login_sheet -- catches a future caller landing in (or being dropped from) the wrong place', () => {
    const code = loadMainRsCode()
    // Negative lookbehind excludes the `fn present_login_window_as_sheet(` definition
    // itself, which also ends in a trailing `(` -- this counts CALL sites only.
    const fileCallSites =
      code.match(/(?<!fn )present_login_window_as_sheet\(/g) ?? []
    expect(fileCallSites.length).toBe(2)

    const armBody = humbleLoginOpenHandlerBody(code)
    const armCallSites =
      armBody.match(/(?<!fn )present_login_window_as_sheet\(/g) ?? []
    expect(armCallSites.length).toBe(1)

    const gogStart = code.indexOf('fn open_pristine_login_sheet(')
    expect(gogStart).toBeGreaterThan(-1)
    const gogEnd = fnEndAfter(code, gogStart)
    expect(gogEnd).toBeGreaterThan(gogStart)
    expect(code.slice(gogStart, gogEnd)).toContain(
      'present_login_window_as_sheet('
    )
  })

  // quick-261029-o1w: DELIBERATELY UPDATED 2 -> 3. The third call is GOG's Destroyed hook in
  // `open_pristine_login_sheet` (renamed from `open_gog_login_sheet`, quick-261029-utr).
  test("Test 2 (INVERTED 2026-08-04, updated 2026-08-04 by Plan 08, updated quick-261029-o1w, updated quick-261029-utr): dismiss_login_window_sheet( is CALLED exactly THREE times in the file (third inside open_pristine_login_sheet) -- the original two: once directly inside the humble_login_open arm's WindowEvent::Destroyed branch (this test's original assertion), and once inside Plan 08's request_login_sheet_cancel, the shared dismissal entry point both close-affordance routes call -- catches either call site being dropped -- once directly inside the humble_login_open arm's WindowEvent::Destroyed branch (this test's original assertion), and once inside Plan 08's request_login_sheet_cancel, the shared dismissal entry point both close-affordance routes call -- catches either call site being dropped", () => {
    const code = loadMainRsCode()
    const fileCallSites =
      code.match(/(?<!fn )dismiss_login_window_sheet\(/g) ?? []
    expect(fileCallSites.length).toBe(3)

    const gogStart = code.indexOf('fn open_pristine_login_sheet(')
    expect(gogStart).toBeGreaterThan(-1)
    const gogEnd = fnEndAfter(code, gogStart)
    expect(gogEnd).toBeGreaterThan(gogStart)
    expect(code.slice(gogStart, gogEnd)).toContain(
      'dismiss_login_window_sheet('
    )

    const armBody = humbleLoginOpenHandlerBody(code)
    const destroyedBlock = extractBracedBlock(
      armBody,
      'if matches!(event, tauri::WindowEvent::Destroyed) {'
    )
    expect(destroyedBlock).toContain('dismiss_login_window_sheet(')

    const cancelStart = code.indexOf('fn request_login_sheet_cancel(')
    expect(cancelStart).toBeGreaterThan(-1)
    const cancelEnd = fnEndAfter(code, cancelStart)
    expect(cancelEnd).toBeGreaterThan(cancelStart)
    expect(code.slice(cancelStart, cancelEnd)).toContain(
      'dismiss_login_window_sheet('
    )
  })

  // quick-261029-osq: the present call site is now gated on `visible && native_bar_installed`
  // (the bar is installed and confirmed first). The `if visible` property still holds.
  test('Test 3 (INVERTED 2026-08-04): the present call site sits inside an if-visible guard -- hidden reveal/clear windows must never be presented', () => {
    const code = loadMainRsCode()
    const visiblePresentBlock = extractBracedBlock(
      code,
      'let sheet_presented = if visible && native_bar_installed {'
    )
    expect(visiblePresentBlock).toContain('present_login_window_as_sheet(')
  })

  test('Test 4 (INVERTED 2026-08-04, PERMANENT NEGATIVE): the comment-stripped source contains none of addChildWindow_ordered, removeChildWindow, attach_login_window_as_child, detach_login_window_from_parent, ATTACHED_LOGIN_CHILDREN -- the retired child-window mechanism must never reappear', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('addChildWindow_ordered')
    expect(code).not.toContain('removeChildWindow')
    expect(code).not.toContain('attach_login_window_as_child')
    expect(code).not.toContain('detach_login_window_from_parent')
    expect(code).not.toContain('ATTACHED_LOGIN_CHILDREN')
  })

  test('Test 5 (RETIRED 2026-08-04, now NEGATIVE): NSWindowDidDeminiaturizeNotification appears 0 times -- the deminiaturize re-raise observer was deliberately retired by Plan 07 Task 2 because a sheet is presented BY its parent and moves with it, so there is no child list to re-raise', () => {
    const code = loadMainRsCode()
    expect(
      (code.match(/NSWindowDidDeminiaturizeNotification/g) ?? []).length
    ).toBe(0)
  })

  test('Test 6 (SUPERSEDED 2026-08-04, now POSITIVE, REQ-34.4.2-03): the comment-stripped source CONTAINS beginSheet_completionHandler and endSheet exactly once each -- re-asserted here (Plan 01 already added this guard, above) so deleting either describe block still leaves it in place', () => {
    const code = loadMainRsCode()
    expect(code).toContain('beginSheet_completionHandler')
    expect((code.match(/beginSheet_completionHandler/g) ?? []).length).toBe(1)
    expect(code).toContain('endSheet')
    expect((code.match(/endSheet/g) ?? []).length).toBe(1)
  })

  test("Test 7 (NEGATIVE): no Tauri builder .parent(window) call appears anywhere in the comment-stripped source -- Tauri's builder .parent() cannot re-attach at runtime, which is exactly why AppKit-layer attachment was chosen instead. Scoped to exclude std::path::Path::parent() (a pre-existing, argument-less, unrelated call in this same file)", () => {
    const code = loadMainRsCode()
    // `.parent(` followed by anything other than an immediate `)` is a call WITH an
    // argument -- Tauri's `WindowBuilder`/`WebviewWindowBuilder::parent(&window)` always
    // takes one. `Path::parent()` (used twice elsewhere in this file, unrelated to
    // windows) always has empty parens and is deliberately excluded.
    expect(code).not.toMatch(/\.parent\([^)]/)
  })

  test("Test 8 (NEGATIVE, narrowed 2026-09-08 by quick-260908-ci2): no window-focus-gained re-raise of the LOGIN window exists -- a focus-driven re-raise would steal key focus back to the login window every time the user clicks the main window. Narrowed to exclude quick-260908-ci2's own, unrelated WindowEvent::Focused(true) match in `.setup()`: that block reacts to the MAIN window regaining focus by writing a sidecar refresh frame for install-badge reconciliation (SHELL_WINDOW_FOCUSED) and never touches the login window -- the two mechanisms share only the enum variant name. A blanket file-wide ban became a false positive the moment that unrelated, legitimate feature landed; everywhere ELSE in the file, WindowEvent::Focused must still never appear.", () => {
    const code = loadMainRsCode()
    // Pinned by COUNT, not by excluding a region. The first form of this narrowing sliced out
    // everything between quick-260908-ci2's own block and an unrelated
    // `load_recent_games_from_disk(` call: correct on the day it was written, but the end
    // anchor belongs to a different feature, so any code later inserted into that gap would
    // silently widen the exclusion and a genuine login-window focus-steal re-raise landing
    // there would pass unseen. Counting is anchor-free -- ANY second occurrence anywhere in
    // the file reds and forces a conscious decision, which is what a negative gate is for.
    const focusedOccurrences = code.match(/WindowEvent::Focused/g) ?? []
    expect(focusedOccurrences).toHaveLength(1)
    // ...and the one permitted occurrence is quick-260908-ci2's MAIN-window badge-refresh
    // handler, which reacts to focus GAINED and never touches the login window.
    expect(code).toContain('tauri::WindowEvent::Focused(true) = event')
    expect(code).not.toContain('WindowEvent::Focused(false)')
  })

  test("Test 9 (SCOPE GUARD, REQ-34.4.2-10, updated 2026-08-04 for Plan 07's renamed symbols): the PHASE_34_4_2_NEW_SYMBOLS-driven guard still passes with this plan's three current symbols appended -- none of them is referenced from open_pristine_epic_login_window's sliced body", () => {
    const code = loadMainRsCode()
    const start = code.indexOf('fn open_pristine_epic_login_window(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    const pristineBody = code.slice(start, end)
    for (const symbol of [
      'present_login_window_as_sheet',
      'dismiss_login_window_sheet',
      'PRESENTED_LOGIN_SHEETS',
      'MAIN_WINDOW_LABEL'
    ]) {
      expect(pristineBody).not.toContain(symbol)
    }
  })
})

// Phase 34.4.2 Plan 13 (operator decision D-A): the in-field autofill glyph mechanism --
// Plan 03's injected glyph + cancelled-navigation request channel, and Plan 04's
// synthesized-right-click poster that consumed it -- was DELETED, not disabled, after
// `34.4.2-LIVE-GATE-RERUN-2.md` item 3 measured it on real hardware: the synthesized
// right-click surfaces the system AutoFill menu but never fills the field, while an
// identical REAL right-click in the same sheet does (F-34.4.2-09, falsifying spike 022's own
// Recommendation #4). Cmd+V / Edit > Paste is now the sole credential-entry route
// (REQ-34.4.2-04/-05, SCOPE-CORRECTED). Supersedes the Plan 03 and Plan 04 describe blocks
// this file used to carry (their own guards are replaced by the permanent absence negative
// below); their one negative worth keeping forever -- T-34.4.2-20's private-selector ban --
// is RELOCATED into Test 3 here, unconditionally on the poster's own continued existence.
describe('Phase 34.4.2 Plan 13 — the in-field autofill mechanism is DELETED (operator decision D-A)', () => {
  test('Test 1 (PERMANENT ABSENCE, T-34.4.2-40): every PHASE_34_4_2_REMOVED_AUTOFILL_SYMBOLS member appears 0 times in the comment-stripped production source -- a future session reintroducing any of them violates operator decision D-A', () => {
    const code = loadMainRsCode()
    for (const symbol of PHASE_34_4_2_REMOVED_AUTOFILL_SYMBOLS) {
      const count = (
        code.match(
          new RegExp(symbol.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'g')
        ) ?? []
      ).length
      // Asserted as an object (not a bare number) so a failing symbol's NAME appears
      // directly in Jest's diff output -- a future session reintroducing one of these is
      // told exactly which operator decision (D-A) it is violating, not just "expected 0".
      expect({ symbol, count }).toEqual({ symbol, count: 0 })
    }
  })

  test('Test 2 (STRONGER THAN Test 1, PERMANENT): this application constructs and posts NO synthesized NSEvent of any kind -- postEvent_atStart and the full mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure selector each appear 0 times in the comment-stripped production source', () => {
    const code = loadMainRsCode()
    expect((code.match(/postEvent_atStart/g) ?? []).length).toBe(0)
    expect(
      (
        code.match(
          /mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure/g
        ) ?? []
      ).length
    ).toBe(0)
  })

  // T-34.4.2-20 RELOCATED (permanent, outlives the poster) -- NOT tied to the deleted
  // mechanism: this negative exists to stop a FUTURE session reaching for a private "open the
  // Passwords panel" call, which spike 022 proved does not exist. It must survive any future
  // login-window work, independent of whether an in-field affordance ever returns.
  test('Test 3 (NEGATIVE, PERMANENT, T-34.4.2-20 -- survives independently of the deleted poster): the comment-stripped source contains none of the Digital Credentials / private credential-storage selectors spike 022 enumerated, which are either the W3C Digital Credentials API (identity documents, not passwords) or private and inaccessible', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('_showDigitalCredentialsPicker')
    expect(code).not.toContain('_setCanUseCredentialStorage')
    expect(code).not.toContain('_canUseCredentialStorage')
    expect(code).not.toContain('_dismissDigitalCredentialsPicker')
  })

  // quick-261029-osq: Plan 13's Test 4 ("the surviving sentinel is alone") and Test 5 ("the
  // strip survived the deletion") are replaced -- the strip and its sentinel are deleted too.
  // The lasting content of Test 4 (no autofill sentinel parser) is kept as a file-wide negative.
  test('Test 4 (the sentinel channel is gone): parse_autofill_request and is_login_cancel_request appear nowhere in the comment-stripped source', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('parse_autofill_request')
    expect(code).not.toContain('is_login_cancel_request')
  })

  test('Test 5 (the injected chrome is gone, the native bar replaces it): none of login_cancel_strip_script, login_origin_banner_script, login_scrollbar_inset_script is referenced; install_native_login_bar is', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('login_cancel_strip_script')
    expect(code).not.toContain('login_origin_banner_script')
    expect(code).not.toContain('login_origin_banner_update_script')
    expect(code).not.toContain('login_scrollbar_inset_script')
    expect(code).toContain('fn install_native_login_bar(')
  })
})

// Phase 34.4.2 Plan 08 (REQ-34.4.2-03/04/06/07/08/10, T-34.4.2-33/-34/-35): the mandated close
// affordance for a presented login sheet -- an injected, self-re-appending cancel strip
// (primary, visible) plus a page-independent bare-Esc monitor (backstop, works on a blank/
// error/interstitial page), both funnelled through request_login_sheet_cancel, the single
// dismissal entry point. PHASE_34_4_2_NEW_SYMBOLS (above) already carries this plan's four new
// symbol names, so Plan 01's own generalized Test 3 (both pristine regions) covers them
// without any change to that describe block; this block's own Test 8 below re-asserts the
// same absence directly, scoped to this plan's own file section, so deleting either describe
// block still leaves a guard in place (mirrors Plan 02's Test 9 / Plan 03's Test 4 / Plan 04's
// Test 7 precedent).
describe('Phase 34.4.2 Plan 08 — mandated close affordance (cancel strip + Esc backstop)', () => {
  function extractPristineLoginFnBody(code: string): string {
    const start = code.indexOf('fn open_pristine_epic_login_window(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    return code.slice(start, end)
  }

  function extractEpicPristineNavDelegateBody(code: string): string {
    const end = code.indexOf('impl EpicPristineNavDelegate {')
    expect(end).toBeGreaterThan(-1)
    // The define_class! that immediately precedes the impl (Phase 71 D-10: not the first in the combined text).
    const start = code.lastIndexOf('define_class!(', end)
    expect(start).toBeGreaterThan(-1)
    return code.slice(start, end)
  }

  /** Production code only: each file's own test modules cut (Phase 71 D-10). */
  function productionCode(): string {
    return loadMainRsCode(readTauriShellProductionSource())
  }

  // quick-261029-osq: REPLACES Plan 08's Test 1 (login_cancel_strip_script( called exactly
  // once inside `if visible {`) and Test 2 (the .on_navigation( closure parses
  // is_login_cancel_request). The injected strip, the /login-cancel sentinel and the
  // .on_navigation( closure are all deleted. The new invariants: on macOS the arm installs the
  // native bar inside its `if visible` block BEFORE the sheet is presented, and a sheet whose
  // bar install is unconfirmed is never presented (no sheet without a visible exit,
  // T-34.4.2-15 / T-osq-02).
  test("Test 1: install_native_login_bar( is called inside the humble_login_open arm's visible macOS path, before present_login_window_as_sheet(, and a sheet is presented only when the install was confirmed", () => {
    const code = productionCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    const installIdx = armBody.indexOf('install_native_login_bar(')
    expect(installIdx).toBeGreaterThan(-1)
    expect(
      (armBody.match(/(?<!fn )install_native_login_bar\(/g) ?? []).length
    ).toBe(1)
    const presentIdx = armBody.indexOf('present_login_window_as_sheet(')
    expect(presentIdx).toBeGreaterThan(installIdx)
    // The install is confirmed over mpsc and gates the sheet; unconfirmed => no sheet.
    const gate = armBody.indexOf('let native_bar_installed = if visible {')
    expect(gate).toBeGreaterThan(-1)
    expect(gate).toBeLessThan(installIdx)
    expect(armBody).toContain(
      'let sheet_presented = if visible && native_bar_installed {'
    )
  })

  test('Test 2: the humble_login_open arm has no .on_navigation( closure and no is_login_cancel_request -- the /login-cancel sentinel channel is deleted', () => {
    const code = productionCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    expect(armBody).not.toContain('.on_navigation(')
    expect(code).not.toContain('is_login_cancel_request')
    expect(code).not.toContain('LOGIN_CANCEL_EXFIL_PATH')
  })

  // quick-261029-osq: DELIBERATELY UPDATED 3 -> 2. The injected cancel strip (and its
  // /login-cancel sentinel route) is gone; the two remaining callers are the Esc route and the
  // native x on the shared bar (`LoginSheetCancelTarget`, used by BOTH the injected sheets and
  // the GOG pristine sheet).
  test('Test 3 (ORDERING, load-bearing): request_login_sheet_cancel( is CALLED exactly two times in the file (Esc route + native bar x), and its own sliced body calls dismiss_login_window_sheet( at an index strictly less than .close() -- ending the sheet before closing the window', () => {
    const code = loadMainRsCode()
    // Negative lookbehind excludes the `fn request_login_sheet_cancel(` definition itself.
    const fileCallSites =
      code.match(/(?<!fn )request_login_sheet_cancel\(/g) ?? []
    expect(fileCallSites.length).toBe(2)

    const targetStart = code.indexOf('struct LoginSheetCancelTarget;')
    expect(targetStart).toBeGreaterThan(-1)
    const targetEnd = code.indexOf('fn install_native_login_bar(', targetStart)
    expect(targetEnd).toBeGreaterThan(targetStart)
    expect(code.slice(targetStart, targetEnd)).toContain(
      'request_login_sheet_cancel('
    )

    const start = code.indexOf('fn request_login_sheet_cancel(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    const body = code.slice(start, end)

    const dismissIdx = body.indexOf('dismiss_login_window_sheet(')
    const closeIdx = body.indexOf('.close()')
    expect(dismissIdx).toBeGreaterThan(-1)
    expect(closeIdx).toBeGreaterThan(-1)
    expect(dismissIdx).toBeLessThan(closeIdx)
  })

  test("Test 4 (NEGATIVE, T-34.4.2-35, privacy is a hard constraint): the Esc monitor's sliced handler body references neither characters nor charactersIgnoringModifiers", () => {
    const code = loadMainRsCode()
    const start = code.indexOf(
      'let esc_monitor_handler = block2::RcBlock::new('
    )
    expect(start).toBeGreaterThan(-1)
    const end = code.indexOf('let esc_monitor_token = unsafe {', start)
    expect(end).toBeGreaterThan(start)
    const body = code.slice(start, end)
    expect(body).not.toContain('characters')
    expect(body).not.toContain('charactersIgnoringModifiers')
  })

  // dialogs.rs carries one sanctioned monitor outside the login surface: 74-26's scoped Esc
  // monitor on the macOS three-button launch prompt. It is counted separately so this guard
  // still pins the login surface (pristine Epic arm + this plan's Esc monitor) at exactly 2.
  test("Test 7 (REGRESSION GUARD): addLocalMonitorForEventsMatchingMask_handler appears exactly twice in the comment-stripped login-surface source -- the pristine Epic arm's pre-existing monitor plus this plan's new Esc monitor; a count other than 2 means the byte-frozen pristine region was edited or refactored (dialogs.rs's launch-prompt monitor is pinned at 1 separately)", () => {
    const monitor = /addLocalMonitorForEventsMatchingMask_handler/g
    const all = loadMainRsCode().match(monitor) ?? []
    const dialogs =
      loadMainRsCode(
        readFileSync(
          join(__dirname, '..', '..', '..', 'src-tauri', 'src', 'dialogs.rs'),
          'utf-8'
        )
      ).match(monitor) ?? []
    expect(dialogs.length).toBe(1)
    expect(all.length - dialogs.length).toBe(2)
  })

  // Test 8 exists because the pristine Epic surface is excluded by a LOCKED USER SCOPE
  // DECISION (2026-08-04), not by a technical limitation -- Epic is implemented LAST, after
  // every other runner is ported and proven. Loosening this test requires the user's decision
  // to change, not a planner's judgement (mirrors Plan 01/02/03/04's own Test 3/4/9/4/7
  // rationale verbatim).
  test("Test 8 (SCOPE GUARD, REQ-34.4.2-10, LOCKED USER SCOPE DECISION): neither open_pristine_epic_login_window NOR EpicPristineNavDelegate references any PHASE_34_4_2_NEW_SYMBOLS member, including this plan's own four new symbols", () => {
    const code = loadMainRsCode()
    const pristineBody = extractPristineLoginFnBody(code)
    const delegateBody = extractEpicPristineNavDelegateBody(code)
    for (const symbol of PHASE_34_4_2_NEW_SYMBOLS) {
      expect(pristineBody).not.toContain(symbol)
      expect(delegateBody).not.toContain(symbol)
    }
  })
})

// Phase 34.4.2 Plan 11 (gap cycle 2) — review-finding fixes on the item 2/3/5 routes:
// WR-07 (never re-order a window that is already a presented sheet), WR-01 (a failed
// endSheet: hop must not permanently strand the parent), WR-03 (top-frame-only cancel strip),
// WR-04 (the strip's retry/observer must survive a throwing first build), IN-02 (the strip
// must not advertise a keyboard affordance it cannot deliver). Live behaviour is NOT claimed
// by any test below -- these are source guards only, per this plan's own acceptance criteria.
describe('Phase 34.4.2 Plan 11 — review-finding fixes on the item 2/3/5 routes', () => {
  /** Production code only: each file's own test modules cut (Phase 71 D-10). */
  function productionCode(): string {
    return loadMainRsCode(readTauriShellProductionSource())
  }

  // CONVERTED TO A ZERO-OCCURRENCE NEGATIVE (Phase 34.4.2 Plan 13, operator decision D-A):
  // this used to assert the WR-07 call site (inside the deleted synthesized-right-click
  // poster, its ONLY call site anywhere in the file) appeared exactly once, guarded by an
  // `isSheet()` check. That call site was deleted along with the poster -- an exactly-once
  // assertion over a subject with zero remaining call sites would FAIL, not vacuously pass,
  // so this is a real retightening, not housekeeping: it now asserts the call form is gone
  // entirely, which is what "the last call site left with the poster" actually means.
  test('Test 1: .makeKeyAndOrderFront(None) — the CALL form — appears 0 times in the comment-stripped PRODUCTION source; its sole call site left with the deleted synthesized-right-click poster (Plan 13, D-A)', () => {
    const code = productionCode()
    const callMatches = code.match(/\.makeKeyAndOrderFront\(None\)/g) ?? []
    expect(callMatches.length).toBe(0)
  })

  test("Test 2 (WR-01, ORDERING): dismiss_login_window_sheet's sliced body calls register_presented_login_sheet( at least twice, each at an index strictly greater than list.retain( -- removal still happens first, re-registration only after a failed hop", () => {
    const code = loadMainRsCode()
    const start = code.indexOf('fn dismiss_login_window_sheet(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    const body = code.slice(start, end)

    const retainIdx = body.indexOf('list.retain(')
    expect(retainIdx).toBeGreaterThan(-1)

    const registerMatches = [
      ...body.matchAll(/register_presented_login_sheet\(/g)
    ]
    expect(registerMatches.length).toBeGreaterThanOrEqual(2)
    for (const match of registerMatches) {
      expect(match.index).toBeGreaterThan(retainIdx)
    }
  })

  test('Test 3 (WR-01, T-34.4.2-08 preserved): register_presented_login_sheet( appears exactly three times as a call site in production source -- the present-path registration plus the two dismiss failure arms', () => {
    const code = productionCode()
    // Negative lookbehind excludes the `fn register_presented_login_sheet(` definition itself.
    const callSites =
      code.match(/(?<!fn )register_presented_login_sheet\(/g) ?? []
    expect(callSites.length).toBe(3)
  })

  test('Test 5 (SCOPE GUARD, REQ-34.4.2-10, LOCKED USER SCOPE DECISION): neither open_pristine_epic_login_window NOR EpicPristineNavDelegate references register_presented_login_sheet or any other PHASE_34_4_2_NEW_SYMBOLS member', () => {
    function extractPristineLoginFnBody(code: string): string {
      const start = code.indexOf('fn open_pristine_epic_login_window(')
      expect(start).toBeGreaterThan(-1)
      const end = fnEndAfter(code, start)
      expect(end).toBeGreaterThan(start)
      return code.slice(start, end)
    }
    function extractEpicPristineNavDelegateBody(code: string): string {
      const end = code.indexOf('impl EpicPristineNavDelegate {')
      expect(end).toBeGreaterThan(-1)
      // The define_class! that immediately precedes the impl (Phase 71 D-10: not the first in the combined text).
      const start = code.lastIndexOf('define_class!(', end)
      expect(start).toBeGreaterThan(-1)
      return code.slice(start, end)
    }
    const code = loadMainRsCode()
    const pristineBody = extractPristineLoginFnBody(code)
    const delegateBody = extractEpicPristineNavDelegateBody(code)
    for (const symbol of PHASE_34_4_2_NEW_SYMBOLS) {
      expect(pristineBody).not.toContain(symbol)
      expect(delegateBody).not.toContain(symbol)
    }
  })
})

// Phase 34.4.2 Plan 14 (T-34.4.2-39/-41): a second VISIBLE login window requested while one is
// already pending or presented must be refused at the shell entry point, before any window is
// built -- gate run 2's operator observed Amazon's slow nile spawn (~7-8s, F-34.4.2-06) let
// Humble's own click open and present FIRST, so Amazon's own sheet then queued behind it and
// surfaced unrequested the moment Humble was dismissed (origin confusion: typing one store's
// password into another store's just-arrived sheet). This describe block holds the
// source-level guard that makes that structurally impossible in place -- ordering,
// visible-only scoping, three-way clearing and a bounded (not unbounded) expiry.
describe('Phase 34.4.2 Plan 14 — single-flight guard on visible login windows (T-34.4.2-39)', () => {
  /**
   * Scans forward from `openMarker`'s FIRST `{` and returns the full brace-matched block
   * (inclusive of both braces), counting depth rather than relying on a second string marker
   * -- mirrors the identical helper the WR-07 and Plan 02 describe blocks (above) already use,
   * kept as a local copy per this file's own established convention (neither block imports
   * from the other).
   */
  function extractBracedBlock(code: string, openMarker: string): string {
    const markerIdx = code.indexOf(openMarker)
    expect(markerIdx).toBeGreaterThan(-1)
    const braceStart = code.indexOf('{', markerIdx)
    expect(braceStart).toBeGreaterThan(-1)
    let depth = 0
    let i = braceStart
    for (; i < code.length; i++) {
      if (code[i] === '{') depth++
      else if (code[i] === '}') {
        depth--
        if (depth === 0) break
      }
    }
    expect(depth).toBe(0)
    return code.slice(markerIdx, i + 1)
  }

  // ORDERING (updated quick-261029-utr). Epic's structural exemption (D-D) is lifted: the arm
  // no longer calls the pristine Epic window directly. It is reached only through
  // `open_pristine_login_sheet`, which must come AFTER the latch (a refused request never builds a
  // window) and BEFORE the shared `WebviewWindowBuilder` every other runner goes on to construct.
  // See .planning/todos/pending/2026-10-29-epic-login-window-as-macos-sheet-like-gog.md.
  test('Test 1 (ORDERING, updated quick-261029-utr): the arm no longer calls open_pristine_epic_login_window( directly; PENDING_VISIBLE_LOGIN_WINDOW is referenced before open_pristine_login_sheet( which precedes tauri::WebviewWindowBuilder::new(', () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    expect(armBody).not.toContain('open_pristine_epic_login_window(')
    const guardIdx = armBody.indexOf('PENDING_VISIBLE_LOGIN_WINDOW')
    const sheetIdx = armBody.indexOf('open_pristine_login_sheet(')
    const builderIdx = armBody.indexOf('tauri::WebviewWindowBuilder::new(')
    expect(guardIdx).toBeGreaterThan(-1)
    expect(sheetIdx).toBeGreaterThan(-1)
    expect(builderIdx).toBeGreaterThan(-1)
    expect(guardIdx).toBeLessThan(sheetIdx)
    expect(sheetIdx).toBeLessThan(builderIdx)
  })

  // VISIBLE-ONLY SCOPING. Brace-matched the way Plan 03's own `if visible` guard test does
  // (block first, containment second) rather than by proximity. The guard's condition is
  // deliberately `if visible == true {`, not the bare `if visible {` this arm uses elsewhere --
  // see the guard's own doc comment in main.rs for why (Plan 08 Test 1 / the WR-07 F-4 test
  // both locate the ORIGINAL `if visible {` block via the first `indexOf` match; an identical
  // bare condition here would silently redirect both to this new block instead).
  test('Test 2 (VISIBLE-ONLY SCOPING): the refuse-or-arm block is brace-matched from a condition referencing visible -- hidden reveal/clear windows never arm or are refused', () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    const guardBlock = extractBracedBlock(armBody, 'if visible == true {')
    expect(guardBlock).toContain('PENDING_VISIBLE_LOGIN_WINDOW')
    expect(guardBlock).toContain('visible')
  })

  // CLEAR-ON-EVERY-PATH. Negative-lookbehind excludes the `fn clear_pending_visible_login_window(`
  // definition itself -- counts CALL sites only, mirroring Plan 08 Test 1's identical idiom.
  // Six call sites (quick-261029-o1w: 3 -> 6, DELIBERATELY UPDATED). The humble_login_open arm
  // has three: sheet presentation confirmed, the visible-fallback
  // (`window.show()`/`window.set_focus()`), and `WindowEvent::Destroyed`. `open_pristine_login_sheet`
  // (renamed from `open_gog_login_sheet`, quick-261029-utr; shared by Epic and GOG) has three more: the pristine-build Err path, its own Destroyed hook, and the single
  // resolution call after presentation/fallback.
  test('Test 3 (CLEAR-ON-EVERY-PATH): clear_pending_visible_login_window( is CALLED exactly six times in comment-stripped production source, three of them inside open_pristine_login_sheet (updated quick-261029-utr)', () => {
    const code = loadMainRsCode()
    const callSites =
      code.match(/(?<!fn )clear_pending_visible_login_window\(/g) ?? []
    expect(callSites.length).toBe(6)

    const gogStart = code.indexOf('fn open_pristine_login_sheet(')
    expect(gogStart).toBeGreaterThan(-1)
    const gogEnd = fnEndAfter(code, gogStart)
    expect(gogEnd).toBeGreaterThan(gogStart)
    const gogCallSites =
      code
        .slice(gogStart, gogEnd)
        .match(/(?<!fn )clear_pending_visible_login_window\(/g) ?? []
    expect(gogCallSites.length).toBe(3)
  })

  // quick-261029-utr: Epic and GOG both route AFTER the latch (so a refused second login never
  // builds a window and both arm the latch); Epic's pre-latch early return (D-D) is gone.
  test('Test 3b (quick-261029-o1w ORDERING, updated quick-261029-utr): Epic and GOG both route after the latch -- no `if is_epic_login {` exemption survives, and `if visible == true {` precedes `if is_epic_login || is_gog_login {`', () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    // Line-anchored: the routing branch's own `let store = if is_epic_login { "epic" }` is fine.
    expect(armBody).not.toMatch(/^\s*if is_epic_login \{\s*$/m)
    const latchIdx = armBody.indexOf('if visible == true {')
    const routeIdx = armBody.indexOf('if is_epic_login || is_gog_login {')
    expect(latchIdx).toBeGreaterThan(-1)
    expect(routeIdx).toBeGreaterThan(latchIdx)
  })

  // BOUNDED, NOT UNBOUNDED (T-34.4.2-41). A latch with no expiry would convert this plan's own
  // spoofing mitigation into a denial-of-service surface -- see PENDING_VISIBLE_LOGIN_WINDOW_TTL's
  // own doc comment. The TTL's definition must reference the EXISTING watchdog constant, not an
  // independently invented magic number, so the two can never disagree.
  test('Test 4 (BOUNDED, NOT UNBOUNDED, T-34.4.2-41): the refuse-or-arm region references pending_login_entry_is_stale, and PENDING_VISIBLE_LOGIN_WINDOW_TTL is defined in terms of LOGIN_SHEET_PRESENT_WATCHDOG_TIMEOUT rather than an independent magic number', () => {
    const code = loadMainRsCode()
    const armBody = humbleLoginOpenHandlerBody(code)
    const guardBlock = extractBracedBlock(armBody, 'if visible == true {')
    expect(guardBlock).toContain('pending_login_entry_is_stale')

    const ttlDeclIdx = code.indexOf('const PENDING_VISIBLE_LOGIN_WINDOW_TTL')
    expect(ttlDeclIdx).toBeGreaterThan(-1)
    const ttlDeclEnd = code.indexOf(';', ttlDeclIdx)
    expect(ttlDeclEnd).toBeGreaterThan(ttlDeclIdx)
    const ttlDecl = code.slice(ttlDeclIdx, ttlDeclEnd)
    expect(ttlDecl).toContain('LOGIN_SHEET_PRESENT_WATCHDOG_TIMEOUT')
  })

  // SCOPE GUARD (REQ-34.4.2-10). All four Plan 14 symbols must be members of
  // PHASE_34_4_2_NEW_SYMBOLS so Plan 01's own array-driven Epic guard (Test 3, above) covers
  // them automatically -- no separate absence assertion needed here.
  test('Test 5 (SCOPE GUARD, REQ-34.4.2-10): all four Plan 14 symbols are present in PHASE_34_4_2_NEW_SYMBOLS', () => {
    for (const symbol of [
      'PENDING_VISIBLE_LOGIN_WINDOW',
      'PENDING_VISIBLE_LOGIN_WINDOW_TTL',
      'pending_login_entry_is_stale',
      'clear_pending_visible_login_window'
    ]) {
      expect(PHASE_34_4_2_NEW_SYMBOLS).toContain(symbol)
    }
  })

  // MUTATION DISCIPLINE (recorded again, with the reversal proof, in 34.4.2-14-SUMMARY.md).
  // Test 1's ordering assertion above was proven load-bearing by temporarily moving the
  // refuse-or-arm check's `if visible == true {` line (and its body) to directly above the
  // Epic early return in main.rs, re-running this describe block -- Test 1 FAILED
  // (`guardIdx` < `epicReturnIdx`) -- then reverting the edit and confirming
  // `git diff --stat -- src-tauri/src/main.rs` was empty afterward. Not encoded as a permanent
  // test here: it is a one-time proof the assertion actually fires, not a fixture this suite
  // re-runs every pass, mirroring Plan 13's own mutation check (`34.4.2-13-SUMMARY.md`'s
  // "Mutation Check" section), which was done and recorded the identical way.
})

/**
 * Phase 34.5 gap cycle 6 plan 44 (F-34.5-G6-09, REQ-34.5-01/05/12): pins the continued
 * existence of the five pure deep-link/single-instance argv helpers Task 1 added, and pins
 * D-44-A structurally -- the comment-stripped source must never gain either of the two
 * rejected Tauri plugins (`tauri-plugin-single-instance`, `tauri-plugin-deep-link`), so a
 * future "simplification" back to a plugin-based guard cannot land silently.
 *
 * Every assertion below (positive and negative) is paired with a self-test driving
 * `loadMainRsCode(syntheticSource)` with the token deliberately absent (for a positive
 * assertion) or deliberately present (for a negative assertion) -- the RED proof this file's
 * own conventions require, mirroring the clipboard/tray describe blocks above.
 */
describe('Phase 34.5 gap cycle 6 plan 44 (F-34.5-G6-09) deep-link/single-instance argv helpers', () => {
  // Each token carries a trailing `(` boundary deliberately: this file's own #[cfg(test)]
  // module (Task 1) names test fns like `cli_no_gui_requires_an_exact_flag_match` and
  // `protocol_url_arg_finds_url_among_the_vdf_launch_options` -- without the paren boundary,
  // `'fn cli_no_gui'` is a SUBSTRING of `fn cli_no_gui_requires_an_exact_flag_match(`, so the
  // gate would pass vacuously off the TEST function's own declaration even if the real
  // `fn cli_no_gui(` helper were deleted. Caught live: an early draft of this describe block
  // used the bare (unparenthesized) token and stayed green through a deliberate deletion of
  // `fn cli_no_gui` -- see this plan's SUMMARY for the failure transcript before the fix.
  const POSITIVE_TOKENS = [
    'fn protocol_url_arg(',
    'fn cli_no_gui(',
    'fn sidecar_forward_args(',
    'fn single_instance_socket_path(',
    'fn single_instance_dir('
  ]

  test.each(POSITIVE_TOKENS)('the real source contains %s', (token) => {
    expect(loadMainRsCode()).toContain(token)
  })

  test.each(POSITIVE_TOKENS)(
    'self-test (RED proof): a synthetic source lacking %s does NOT satisfy the gate',
    (token) => {
      const syntheticSource = 'fn some_other_helper() {}\n'
      expect(loadMainRsCode(syntheticSource)).not.toContain(token)
    }
  )

  // NARROWED by Phase 35 plan 07 (Task 1, operator decision `option-c`, 2026-08-29). This list
  // used to carry FOUR tokens -- both spellings of `tauri-plugin-single-instance` AND both
  // spellings of `tauri-plugin-deep-link` -- on the reading that D-44-A rejected "a plugin-based
  // guard" wholesale. It did not. Re-read the record it pins (`src-tauri/src/main.rs`, the
  // single-instance guard's own comment block): the mechanism is specifically that a PLUGIN
  // GUARD cannot run before `tauri::Builder::default()`, so a secondary process reaches
  // `.setup()` and spawns its own sidecar before the plugin could ever tell it "you are
  // secondary". That argument bites `tauri-plugin-single-instance` and nothing else --
  // `tauri-plugin-deep-link` is not a guard, registers no early-exit, and spawns no second
  // anything; it only asks the OS to associate a scheme and hands back the URL.
  //
  // So the deep-link half of this gate was over-broad: it forbade the ONE crate that can
  // perform the OS-level registration `src/backend/main.ts:501-507` performs today and which
  // dies with the Electron build. Plan 35-07 Task 1 put that conflict in front of the operator
  // as a blocking decision rather than letting an executor quietly widen the list, and
  // `option-c` was selected: register `gamelib://` on macOS and Linux via
  // `tauri-plugin-deep-link`, register NOTHING on Windows, and do NOT adopt
  // `tauri-plugin-single-instance`.
  //
  // The single-instance half below is therefore UNCHANGED and still load-bearing. What the
  // deep-link half used to assert is not simply dropped -- it is replaced, at greater strength,
  // by the positive describe block that follows this one, which pins that the plugin is wired
  // through `protocol_url_arg` and that Windows registration is structurally unreachable.
  const REJECTED_PLUGIN_TOKENS = [
    'tauri_plugin_single_instance',
    'tauri-plugin-single-instance'
  ]

  test.each(REJECTED_PLUGIN_TOKENS)(
    'the real source does NOT contain %s (D-44-A: hand-rolled guard, no single-instance plugin)',
    (token) => {
      expect(loadMainRsCode()).not.toContain(token)
    }
  )

  test.each(REJECTED_PLUGIN_TOKENS)(
    'self-test (RED proof): a synthetic source containing %s DOES fail the negative gate',
    (token) => {
      const syntheticSource = `// pretend plugin registration\nfn main() { let _x = "${token}"; }\n`
      expect(loadMainRsCode(syntheticSource)).toContain(token)
    }
  )
})

/**
 * Phase 35 plan 07 (D-07 / D-05, REQ-35-05 / REQ-35-16): the OS deep-link registration that
 * replaces `src/backend/main.ts:501-507`. Pins the three properties that make this addition
 * safe, each of which would otherwise be a silent regression:
 *
 *   1. The plugin is actually registered on the builder (without it the callback never fires
 *      and `gamelib://` silently stops working, with nothing failing anywhere).
 *   2. The callback's dispatch is guarded by `protocol_url_arg`, this file's single
 *      input-validation choke point (T-35-25 / T-34.5-G6-20) -- reached indirectly through
 *      `deep_link_decision`, so BOTH links are asserted, not just the outer one.
 *   3. Runtime `register_all()` stays Linux-only (T-35-28 / REQ-46-06 decision point (a)).
 *      Windows has a single-instance guard (phase 46: `CreateMutexW` + the named-pipe accept
 *      loop, `src-tauri/src/main.rs`), registers `gamelib://` at INSTALL time via the NSIS
 *      template, AND -- since quick-260925-uok -- self-heals that HKCU registration at runtime
 *      through the much narrower `repair_windows_gamelib_protocol_registration` path (pinned by
 *      its own describe below). That runtime self-heal is one HKCU subtree read plus a
 *      conditional write of the four values NSIS already writes; `register_all()` is the
 *      plugin's whole-scheme registration for every configured scheme. So the broader
 *      `register_all()` widening is still not needed, and for a second reason as well:
 *      `register_all()`'s own documented purpose is to cover installs that bypass a proper
 *      installer (e.g. an AppImage), which has no Windows analogue here -- GameLib ships
 *      Windows exclusively via NSIS. The decision is operator-overridable (see the REQ-46-06
 *      pin below). It is pinned STRUCTURALLY (the nearest enclosing `#[cfg(...)]` must be the
 *      Linux one) rather than by a "does not contain windows" substring search, because a
 *      substring gate cannot tell a cfg-gated call from an ungated one.
 *
 * This block is the replacement for the deep-link half of the D-44-A negative gate above,
 * which plan 35-07 narrowed. Every assertion is paired with a RED self-test driving
 * `loadMainRsCode(syntheticSource)`, per this file's own convention.
 */
describe('Phase 35 plan 07 main.rs OS deep-link registration (D-07/D-05)', () => {
  const DEEP_LINK_POSITIVE_TOKENS = [
    '.plugin(tauri_plugin_deep_link::init())',
    'use tauri_plugin_deep_link::DeepLinkExt;',
    'fn deep_link_decision(',
    'on_open_url('
  ]

  test.each(DEEP_LINK_POSITIVE_TOKENS)(
    'the real source contains %s',
    (token) => {
      expect(loadMainRsCode()).toContain(token)
    }
  )

  test.each(DEEP_LINK_POSITIVE_TOKENS)(
    'self-test (RED proof): a synthetic source lacking %s does NOT satisfy the gate',
    (token) => {
      expect(loadMainRsCode('fn main() {}\n')).not.toContain(token)
    }
  )

  test('T-35-25: the deep-link callback routes its candidate through deep_link_decision', () => {
    expect(loadMainRsCode()).toContain('deep_link_decision(&candidate)')
  })

  test('T-35-25: deep_link_decision itself calls protocol_url_arg -- the second half of the link', () => {
    // Asserted as a REGION, not as two independent substrings anywhere in the file: a
    // `deep_link_decision` that validated nothing, next to an unrelated `protocol_url_arg`
    // call a thousand lines away, would satisfy a naive two-token gate.
    const code = loadMainRsCode()
    const start = code.indexOf('fn deep_link_decision(')
    expect(start).toBeGreaterThan(-1)
    const body = code.slice(start, start + 400)
    expect(body).toContain('protocol_url_arg(')
  })

  test('self-test (RED proof): a deep_link_decision that validates nothing fails the region gate', () => {
    const vacuous =
      'fn deep_link_decision(candidate: &str) -> DeepLinkDecision {\n' +
      '    DeepLinkDecision::Dispatch(candidate.to_string())\n' +
      '}\n' +
      'fn elsewhere() { let _ = protocol_url_arg(&[]); }\n'
    const code = loadMainRsCode(vacuous)
    const start = code.indexOf('fn deep_link_decision(')
    expect(start).toBeGreaterThan(-1)
    expect(code.slice(start, start + 120)).not.toContain('protocol_url_arg(')
  })

  test('T-35-26: DeepLinkDecision::Reject carries a byte count, with no field able to hold the payload', () => {
    const code = loadMainRsCode()
    expect(code).toContain('Reject { bytes: usize }')
  })

  /**
   * Returns the nearest `#[cfg(...)]` attribute line ABOVE the (single) `register_all()` call
   * site, or null if there is none. Walking upward is what makes this a real gate: it cannot
   * be satisfied by a `#[cfg(target_os = "linux")]` sitting anywhere else in the file.
   */
  function cfgGuardAboveRegisterAll(source?: string): string | null {
    const lines = loadMainRsCode(source).split('\n')
    const callIdx = lines.findIndex((line) => line.includes('register_all()'))
    if (callIdx === -1) return null
    for (let i = callIdx; i >= 0; i--) {
      const trimmed = defined(lines[i], 'source line').trim()
      if (trimmed.startsWith('#[cfg(')) return trimmed
    }
    return null
  }

  test('T-35-28: register_all() has exactly one call site', () => {
    const occurrences = loadMainRsCode().split('register_all()').length - 1
    expect(occurrences).toBe(1)
  })

  test('T-35-28 / D-05: the only register_all() call site sits under #[cfg(target_os = "linux")]', () => {
    expect(cfgGuardAboveRegisterAll()).toBe('#[cfg(target_os = "linux")]')
  })

  test('self-test (RED proof): an UNGATED register_all() does not satisfy the cfg gate', () => {
    const ungated =
      'fn setup() {\n    let _ = app.deep_link().register_all();\n}\n'
    expect(cfgGuardAboveRegisterAll(ungated)).toBeNull()
  })

  test('self-test (RED proof): a register_all() gated on WINDOWS does not satisfy the cfg gate', () => {
    const windowsGated =
      'fn setup() {\n    #[cfg(windows)]\n    {\n        let _ = app.deep_link().register_all();\n    }\n}\n'
    expect(cfgGuardAboveRegisterAll(windowsGated)).toBe('#[cfg(windows)]')
    expect(cfgGuardAboveRegisterAll(windowsGated)).not.toBe(
      '#[cfg(target_os = "linux")]'
    )
  })

  // REQ-46-06 (decision point a): once Windows has a single-instance guard (phase 46), the
  // question of whether runtime `register_all()` should ALSO run there is a deliberate,
  // operator-overridable decision, not a leftover consequence of the missing guard. This test
  // pins the research default (RESEARCH.md Q7): stay Linux-only. That default now rests on TWO
  // legs, not one. (i) The AppImage-analogue argument: `register_all()`'s own documented purpose
  // -- covering installs that bypass a proper installer -- has no Windows analogue for a project
  // that ships Windows exclusively via NSIS. (ii) Since quick-260925-uok, the specific failure
  // that would have motivated widening (another application stealing or dangling the HKCU
  // `gamelib://` key) is handled by `repair_windows_gamelib_protocol_registration`, a targeted
  // HKCU read-compare-write that is strictly narrower than the plugin's whole-scheme
  // registration. Leg (ii) is why the 2026-09-25 live-gate hijack did NOT move this pin. To
  // override: widen the cfg to `#[cfg(any(target_os = "linux", windows))]`, keep the existing
  // `process.env.CI as_deref() == Ok("e2e")` guard so automated/CI Windows launches do not
  // rewrite the host's protocol association, and flip this test's expected string to
  // `#[cfg(any(target_os = "linux", windows))]`.
  test('REQ-46-06 (decision point a, operator-overridable): Windows relies on the NSIS installer plus the narrower runtime HKCU self-heal -- register_all() stays #[cfg(target_os = "linux")]', () => {
    expect(cfgGuardAboveRegisterAll()).toBe('#[cfg(target_os = "linux")]')
  })

  test('self-test (RED proof, REQ-46-06): a register_all() widened to cover Windows does not satisfy the Linux-only pin', () => {
    const widened =
      'fn setup() {\n    #[cfg(any(target_os = "linux", windows))]\n    {\n        let _ = app.deep_link().register_all();\n    }\n}\n'
    expect(cfgGuardAboveRegisterAll(widened)).not.toBe(
      '#[cfg(target_os = "linux")]'
    )
  })

  test("main.ts:501's `process.env.CI !== 'e2e'` guard is carried forward, not dropped", () => {
    // The Electron build refused to rewrite the host's OS protocol association during an
    // automated test run. That intent survives the port or a CI machine silently becomes the
    // default gamelib:// handler.
    expect(loadMainRsCode()).toContain(
      'std::env::var("CI").as_deref() == Ok("e2e")'
    )
  })

  test('self-test (RED proof): a source without the CI guard does NOT satisfy that gate', () => {
    expect(loadMainRsCode('fn main() {}\n')).not.toContain(
      'std::env::var("CI").as_deref() == Ok("e2e")'
    )
  })
})

/**
 * quick-260925-uok: the Windows `gamelib://` HKCU self-heal
 * (`repair_windows_gamelib_protocol_registration`, added 2026-09-25 to close the todo
 * `2026-09-25-windows-gamelib-registration-is-install-time-only.md`). Four gates, each paired
 * with a RED-proof self-test, in the same family as every other block in this file.
 *
 * WHAT THESE GATES ARE NOT, stated plainly because this repo's standing rule is that a gate must
 * never appear to cover more than it does: these are SOURCE gates. They parse the TEXT of
 * `main.rs` and prove the SHAPE of the code -- that the call site is Windows-gated, that the
 * `CI=e2e` short-circuit is on the repair path itself rather than merely somewhere in the file,
 * that the repair path is not a back-door second `register_all()`, and that the body cannot
 * panic or `?`-propagate out of a registry failure. They prove NOTHING about whether a real
 * registry repair works on a real machine. No test in this repo reads or writes a real registry
 * key, and the `#[cfg(windows)]` FFI function is compiled on the Windows CI leg but EXECUTED by
 * nothing -- it follows the `acquire_single_instance` precedent stated at the FFI-tier banner in
 * `main.rs`. The gate that would prove the behaviour is a live Windows session (hijack the key
 * from a second application, then confirm an external `gamelib://` open still reaches the running
 * instance); it has NOT been run, and it is recorded as outstanding in
 * `.planning/todos/completed/2026-09-25-windows-gamelib-registration-is-install-time-only.md`.
 *
 * Gate 5 (quick-260926-f3l) is a SOURCE gate too, for the same reason: it proves WHERE the
 * dev-build skip sits (after the CI=e2e guard, before the first registry call, logged via
 * `eprintln!` not `shell_log`) -- it proves nothing about whether a real `pnpm tauri:dev` run
 * actually leaves HKCU alone. That live check is Task 3 of quick-260926-f3l.
 */
describe('quick-260925-uok Windows gamelib:// HKCU self-heal on launch', () => {
  const REPAIR_FN_TOKEN = 'fn repair_windows_gamelib_protocol_registration('
  const REPAIR_CALL_TOKEN =
    'repair_windows_gamelib_protocol_registration(&app.config()'

  /**
   * `cfgGuardAboveRegisterAll` (above) generalised over its token: returns the nearest
   * `#[cfg(...)]` attribute line ABOVE the first line containing `token`, or null if there is
   * none. Walking UPWARD is what makes it a real gate rather than a substring search -- it
   * cannot be satisfied by a `#[cfg(windows)]` sitting anywhere else in the file, only by one
   * actually attached to this call site.
   *
   * Re-declared here rather than hoisted, per this file's own established convention (see
   * `extractBracedBlock`, declared three separate times).
   */
  function nearestCfgAbove(
    source: string | undefined,
    token: string
  ): string | null {
    const lines = loadMainRsCode(source).split('\n')
    const callIdx = lines.findIndex((line) => line.includes(token))
    if (callIdx === -1) return null
    for (let i = callIdx; i >= 0; i--) {
      const trimmed = defined(lines[i], 'source line').trim()
      if (trimmed.startsWith('#[cfg(')) return trimmed
    }
    return null
  }

  /**
   * Returns the substring of `code` from `code.indexOf(fnToken)` up to the next top-level item
   * boundary (`\nfn ` or `\n#[cfg`, i.e. a line starting at column 0), or to the end of the file
   * if there is no such boundary. Returns `null` if `fnToken` itself is absent. A REGION, not
   * two independent substrings anywhere in the file. Copied verbatim from the Phase 46
   * single-instance describe below, per this file's per-describe re-declaration convention.
   */
  function fnRegion(code: string, fnToken: string): string | null {
    const start = code.indexOf(fnToken)
    if (start === -1) return null
    // The 261109-vdw split left some of these fns LAST in their file, so the next-`\nfn`/`\n#[cfg`
    // heuristic ran on into the next concatenated file. Bound the region by the fn's own closing
    // brace (`fnEndAfter`) whenever the line is a plain fn definition.
    const lineStart = code.lastIndexOf('\n', start) + 1
    try {
      return code.slice(start, fnEndAfter(code, lineStart))
    } catch {
      // not a plain/unique `fn` definition line: fall back to the next-item heuristic
    }
    const searchFrom = start + fnToken.length
    const nextFn = code.indexOf('\nfn ', searchFrom)
    const nextCfg = code.indexOf('\n#[cfg', searchFrom)
    const boundaries = [nextFn, nextCfg].filter((i) => i !== -1)
    const end = boundaries.length > 0 ? Math.min(...boundaries) : code.length
    return code.slice(start, end)
  }

  test('fnRegion self-test: absent token returns null', () => {
    expect(fnRegion('fn other() {}\n', 'fn missing(')).toBeNull()
  })

  // ---- Gate 1: the call site exists and is #[cfg(windows)]-gated ---------------------------

  test('the repair function and its call site both exist in the real source', () => {
    expect(loadMainRsCode()).toContain(REPAIR_FN_TOKEN)
    expect(loadMainRsCode()).toContain(REPAIR_CALL_TOKEN)
  })

  test('Gate 1: the repair call site sits under #[cfg(windows)]', () => {
    expect(nearestCfgAbove(undefined, REPAIR_CALL_TOKEN)).toBe(
      '#[cfg(windows)]'
    )
  })

  test('self-test (RED proof, gate 1A): an UNGATED call site does not satisfy the cfg gate', () => {
    const ungated =
      'fn setup() {\n' +
      '    repair_windows_gamelib_protocol_registration(&app.config().identifier);\n' +
      '}\n'
    expect(nearestCfgAbove(ungated, REPAIR_CALL_TOKEN)).toBeNull()
  })

  test('self-test (RED proof, gate 1B): a call site gated on LINUX does not satisfy the cfg gate', () => {
    const linuxGated =
      'fn setup() {\n' +
      '    #[cfg(target_os = "linux")]\n' +
      '    repair_windows_gamelib_protocol_registration(&app.config().identifier);\n' +
      '}\n'
    expect(nearestCfgAbove(linuxGated, REPAIR_CALL_TOKEN)).toBe(
      '#[cfg(target_os = "linux")]'
    )
    expect(nearestCfgAbove(linuxGated, REPAIR_CALL_TOKEN)).not.toBe(
      '#[cfg(windows)]'
    )
  })

  // ---- Gate 2: the CI=e2e guard is on the REPAIR PATH, region-scoped (T-UOK-02) ------------
  //
  // The single most important test in this set. Locked decision (c): unlike the Linux
  // `register_all()` arm, this path WRITES to the real user registry, so an automated run that
  // reached it would permanently rewrite the host's `gamelib://` protocol association as a side
  // effect of merely starting the app. A whole-file `toContain` would pass off the Linux arm's
  // own copy of the guard string, which is exactly why this one is region-scoped.

  test('Gate 2 (T-UOK-02): the CI=e2e short-circuit is inside the repair function itself', () => {
    const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).toContain('std::env::var("CI").as_deref() == Ok("e2e")')
  })

  test('self-test (RED proof, gate 2): a repair fn with the guard in a DIFFERENT function fails the region gate', () => {
    const synthetic =
      'fn repair_windows_gamelib_protocol_registration(identifier: &str) {\n' +
      '    let _ = identifier;\n' +
      '    let _ = std::env::current_exe();\n' +
      '}\n' +
      'fn some_other_helper() {\n' +
      '    if std::env::var("CI").as_deref() == Ok("e2e") {\n' +
      '        return;\n' +
      '    }\n' +
      '}\n'
    const region = fnRegion(loadMainRsCode(synthetic), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).not.toContain('std::env::var("CI").as_deref() == Ok("e2e")')
  })

  // ---- Gate 3: the repair path is not a second register_all() ------------------------------

  test('Gate 3: the repair path delegates to the unit-tested decision helper and never calls register_all()', () => {
    const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).toContain('gamelib_protocol_repair_needed(')
    expect(region).not.toContain('register_all()')
  })

  test('Gate 3 (adjacent re-assertion): register_all() STILL has exactly one call site', () => {
    // Cheap, and this new describe is where a future reader will look first after adding a
    // second registration path. The authoritative pin (and its Linux-only cfg assertion) lives
    // in the Phase 35 plan 07 describe above; this is a deliberate duplicate, not a move.
    expect(loadMainRsCode().split('register_all()').length - 1).toBe(1)
  })

  test('self-test (RED proof, gate 3): a repair fn that DOES call register_all() fails the region gate', () => {
    const synthetic =
      'fn repair_windows_gamelib_protocol_registration(identifier: &str) {\n' +
      '    let _ = identifier;\n' +
      '    let _ = app.deep_link().register_all();\n' +
      '}\n'
    const region = fnRegion(loadMainRsCode(synthetic), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).toContain('register_all()')
  })

  // ---- Gate 4: fail-open shape (T-34.5-G6-24 / T-UOK-03) -----------------------------------

  const FORBIDDEN_ON_THE_REPAIR_PATH = [
    '.unwrap()',
    '.expect(',
    'panic!',
    'unreachable!'
  ]

  // `?` is checked with `/\?;\s*$/m`, NOT a bare substring: a question mark appears legitimately
  // inside Windows `\\?\` extended-length path literals and inside URLs, so a substring gate
  // would fire on prose-free, perfectly fail-open code. The narrower pattern matches only the
  // try-operator in statement position, which is the thing that can actually propagate an error
  // out of a function whose whole contract is that it never fails.
  const TRY_OPERATOR_IN_STATEMENT_POSITION = /\?;\s*$/m

  test.each(FORBIDDEN_ON_THE_REPAIR_PATH)(
    'Gate 4 (T-UOK-03): the repair path contains no %s',
    (forbidden) => {
      const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
      expect(region).not.toBeNull()
      expect(region).not.toContain(forbidden)
    }
  )

  test('Gate 4 (T-UOK-03): the repair path uses no `?` try-operator', () => {
    const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).not.toMatch(TRY_OPERATOR_IN_STATEMENT_POSITION)
  })

  test('self-test (RED proof, gate 4): a repair fn containing .unwrap() and a `?;` line fails both halves', () => {
    const synthetic =
      'fn repair_windows_gamelib_protocol_registration(identifier: &str) -> std::io::Result<()> {\n' +
      '    let exe = std::env::current_exe().unwrap();\n' +
      '    let _ = identifier;\n' +
      '    let _ = some_fallible_call(exe)?;\n' +
      '    Ok(())\n' +
      '}\n'
    const region = fnRegion(loadMainRsCode(synthetic), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).toContain('.unwrap()')
    expect(region).toMatch(TRY_OPERATOR_IN_STATEMENT_POSITION)
  })

  // ---- Gate 5: dev builds skip the repair (quick-260926-f3l) -------------------------------
  //
  // Closes the code half of
  // `.planning/todos/completed/2026-09-26-gamelib-self-heal-lets-dev-builds-take-over-gamelib-scheme.md`:
  // every `pnpm tauri:dev` run was rewriting HKCU to point at `src-tauri\target\debug\...`,
  // last-launch-wins hijacking the scheme away from an installed build. As with every other gate
  // in this describe, this is a SOURCE gate: it proves the skip sits after the CI=e2e guard and
  // before the first registry call, and that it logs via `eprintln!` (not `shell_log`, so a dev
  // launch does not append to `gamelib.log` on every run). It proves nothing about whether
  // a real `pnpm tauri:dev` run actually leaves HKCU alone -- that live check is Task 3 of
  // quick-260926-f3l.

  const DEV_BUILD_CALL_TOKEN = 'gamelib_protocol_exe_is_dev_build('
  const CI_GUARD_TOKEN = 'std::env::var("CI").as_deref() == Ok("e2e")'

  test('Gate 5A: the dev-build skip runs after the CI=e2e guard and before the first registry call', () => {
    const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    const ciIdx = region!.indexOf(CI_GUARD_TOKEN)
    const devBuildIdx = region!.indexOf(DEV_BUILD_CALL_TOKEN)
    const regOpenIdx = region!.indexOf('RegOpenKeyExW(')
    expect(ciIdx).toBeGreaterThan(-1)
    expect(devBuildIdx).toBeGreaterThan(-1)
    expect(regOpenIdx).toBeGreaterThan(-1)
    expect(devBuildIdx).toBeGreaterThan(ciIdx)
    expect(devBuildIdx).toBeLessThan(regOpenIdx)
  })

  test('Gate 5B: the dev-build skip is baked from compile-time cargo environment', () => {
    const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    expect(region).toContain('option_env!("CARGO_TARGET_DIR")')
    expect(region).toContain('env!("CARGO_MANIFEST_DIR")')
  })

  test('Gate 5C: the dev-build skip logs via eprintln!, not shell_log', () => {
    const region = fnRegion(loadMainRsCode(), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    const callIdx = region!.indexOf(DEV_BUILD_CALL_TOKEN)
    expect(callIdx).toBeGreaterThan(-1)
    const returnIdx = region!.indexOf('return;', callIdx)
    expect(returnIdx).toBeGreaterThan(-1)
    const skipBody = region!.slice(callIdx, returnIdx)
    expect(skipBody).toContain('eprintln!(')
    expect(skipBody).not.toContain('shell_log(')
  })

  // Region-scoped existence of the pure fns. Each token carries a trailing `(` boundary
  // deliberately, for the identical reason the Phase 46 describe's POSITIVE_TOKENS note below
  // (~line 2652) documents: this file's own `#[cfg(test)] mod tests` names test fns like
  // `gamelib_protocol_exe_is_dev_build_matches_only_inside_the_cargo_target_dir` -- without the
  // paren boundary, `'fn gamelib_protocol_exe_is_dev_build'` is a SUBSTRING of that test
  // function's own name, so the gate would pass vacuously off the TEST declaration even if the
  // real `fn gamelib_protocol_exe_is_dev_build(` helper were deleted.
  test('Gate 5D: the real source defines both pure dev-build helpers', () => {
    expect(loadMainRsCode()).toContain('fn gamelib_protocol_exe_is_dev_build(')
    expect(loadMainRsCode()).toContain('fn gamelib_protocol_dev_build_dirs(')
  })

  test('self-test (RED proof, gate 5A): a dev-build call AFTER RegOpenKeyExW fails the ordering check', () => {
    const synthetic =
      'fn repair_windows_gamelib_protocol_registration(identifier: &str) {\n' +
      '    let _ = identifier;\n' +
      '    if std::env::var("CI").as_deref() == Ok("e2e") {\n' +
      '        return;\n' +
      '    }\n' +
      '    let key = RegOpenKeyExW(0, std::ptr::null(), 0, 0, std::ptr::null_mut());\n' +
      '    if gamelib_protocol_exe_is_dev_build("x", &[]) {\n' +
      '        return;\n' +
      '    }\n' +
      '    let _ = key;\n' +
      '}\n'
    const region = fnRegion(loadMainRsCode(synthetic), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    const ciIdx = region!.indexOf(CI_GUARD_TOKEN)
    const devBuildIdx = region!.indexOf(DEV_BUILD_CALL_TOKEN)
    const regOpenIdx = region!.indexOf('RegOpenKeyExW(')
    expect(devBuildIdx).toBeGreaterThan(-1)
    expect(regOpenIdx).toBeGreaterThan(-1)
    const orderingOk = devBuildIdx > ciIdx && devBuildIdx < regOpenIdx
    expect(orderingOk).toBe(false)
  })

  test('self-test (RED proof, gate 5C): a skip logged via shell_log fails the eprintln check', () => {
    const synthetic =
      'fn repair_windows_gamelib_protocol_registration(identifier: &str) {\n' +
      '    let _ = identifier;\n' +
      '    if gamelib_protocol_exe_is_dev_build("x", &[]) {\n' +
      '        shell_log("dev build skip");\n' +
      '        return;\n' +
      '    }\n' +
      '}\n'
    const region = fnRegion(loadMainRsCode(synthetic), REPAIR_FN_TOKEN)
    expect(region).not.toBeNull()
    const callIdx = region!.indexOf(DEV_BUILD_CALL_TOKEN)
    expect(callIdx).toBeGreaterThan(-1)
    const returnIdx = region!.indexOf('return;', callIdx)
    expect(returnIdx).toBeGreaterThan(-1)
    const skipBody = region!.slice(callIdx, returnIdx)
    expect(skipBody).toContain('shell_log(')
    const loggingOk =
      skipBody.includes('eprintln!(') && !skipBody.includes('shell_log(')
    expect(loggingOk).toBe(false)
  })
})

/**
 * Phase 46 (REQ-46-01/03/04/07/08, U-34.5-18): the Windows half of the single-instance guard
 * (plans 46-01/46-02/46-03). The FFI itself (`CreateMutexW`/`CreateNamedPipeW`/Win32 security
 * calls) is live-gated only (REQ-46-10, plan 46-05) -- these are the automated source gates:
 * every security-relevant token or ordering pinned here fails CI the moment it is removed or
 * reordered, without needing a Windows machine to run `cargo test` on.
 */
describe('Phase 46 Windows single-instance guard (REQ-46-01/03/04/07/08, U-34.5-18)', () => {
  // Each token carries a trailing `(` boundary deliberately, for the identical reason the
  // D-44-A block above (`tauriShellSource.test.ts:2196-2203`) documents: this file's own
  // `#[cfg(test)] mod tests` names test fns like
  // `windows_pipe_sddl_returns_none_for_an_invalid_sid` -- without the paren boundary,
  // `'fn windows_pipe_sddl'` is a SUBSTRING of that test function's own name, so the gate
  // would pass vacuously off the TEST declaration even if the real `fn windows_pipe_sddl(`
  // helper were deleted.
  const POSITIVE_TOKENS = [
    'fn windows_single_instance_key(',
    'fn windows_mutex_name(',
    'fn windows_pipe_name(',
    'fn windows_pipe_sddl(',
    'fn windows_pipe_connect_should_retry(',
    'fn windows_pipe_owner_matches(',
    'fn single_instance_payload(',
    'fn acquire_single_instance_windows(',
    'fn create_single_instance_pipe_instance(',
    'fn deliver_to_running_instance_windows(',
    'fn run_windows_single_instance_accept_loop('
  ]

  test.each(POSITIVE_TOKENS)('the real source contains %s', (token) => {
    expect(loadMainRsCode()).toContain(token)
  })

  test.each(POSITIVE_TOKENS)(
    'self-test (RED proof): a synthetic source lacking %s does NOT satisfy the gate',
    (token) => {
      const syntheticSource = 'fn some_other_helper() {}\n'
      expect(loadMainRsCode(syntheticSource)).not.toContain(token)
    }
  )

  /**
   * Returns the substring of `code` from `code.indexOf(fnToken)` up to the next top-level item
   * boundary (`\nfn ` or `\n#[cfg`, i.e. a line starting at column 0), or to the end of the
   * file if there is no such boundary. Returns `null` if `fnToken` itself is absent. A REGION,
   * not two independent substrings anywhere in the file (the file's own established rule --
   * see `T-35-25: deep_link_decision itself calls protocol_url_arg` above) -- generalised from
   * that test's fixed 400-character slice because these Windows FFI function bodies exceed
   * 400 characters.
   */
  function fnRegion(code: string, fnToken: string): string | null {
    const start = code.indexOf(fnToken)
    if (start === -1) return null
    // The 261109-vdw split left some of these fns LAST in their file, so the next-`\nfn`/`\n#[cfg`
    // heuristic ran on into the next concatenated file. Bound the region by the fn's own closing
    // brace (`fnEndAfter`) whenever the line is a plain fn definition.
    const lineStart = code.lastIndexOf('\n', start) + 1
    try {
      return code.slice(start, fnEndAfter(code, lineStart))
    } catch {
      // not a plain/unique `fn` definition line: fall back to the next-item heuristic
    }
    const searchFrom = start + fnToken.length
    const nextFn = code.indexOf('\nfn ', searchFrom)
    const nextCfg = code.indexOf('\n#[cfg', searchFrom)
    const boundaries = [nextFn, nextCfg].filter((i) => i !== -1)
    const end = boundaries.length > 0 ? Math.min(...boundaries) : code.length
    return code.slice(start, end)
  }

  test('fnRegion self-test: absent token returns null', () => {
    expect(fnRegion('fn other() {}\n', 'fn missing(')).toBeNull()
  })

  // ---- create_single_instance_pipe_instance: pipe security flags (T-46-01) ----------------

  test('Region (PIPE_REJECT_REMOTE_CLIENTS, T-46-01): create_single_instance_pipe_instance pins FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_REJECT_REMOTE_CLIENTS, ConvertStringSecurityDescriptorToSecurityDescriptorW, and bInheritHandle: 0', () => {
    const region = fnRegion(
      loadMainRsCode(),
      'fn create_single_instance_pipe_instance('
    )
    expect(region).not.toBeNull()
    expect(region).toContain('PIPE_REJECT_REMOTE_CLIENTS')
    expect(region).toContain('FILE_FLAG_FIRST_PIPE_INSTANCE')
    expect(region).toContain(
      'ConvertStringSecurityDescriptorToSecurityDescriptorW'
    )
    expect(region).toContain('bInheritHandle: 0')
  })

  test('self-test (RED proof, PIPE_REJECT_REMOTE_CLIENTS): a synthetic function lacking it, with the token placed in a DIFFERENT function, fails the region gate', () => {
    const synthetic =
      'fn create_single_instance_pipe_instance(pipe_name: &str, sddl: &str, first: bool) -> std::io::Result<OwnedHandle> {\n' +
      '    let open_mode = PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE;\n' +
      '    ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl_w.as_ptr(), SDDL_REVISION_1, &mut psd, std::ptr::null_mut());\n' +
      '    let sa = SECURITY_ATTRIBUTES { bInheritHandle: 0, lpSecurityDescriptor: psd };\n' +
      '    Ok(handle)\n' +
      '}\n' +
      'fn some_other_pipe_helper() {\n' +
      '    let flags = PIPE_REJECT_REMOTE_CLIENTS;\n' +
      '}\n'
    const region = fnRegion(
      loadMainRsCode(synthetic),
      'fn create_single_instance_pipe_instance('
    )
    expect(region).not.toBeNull()
    expect(region).not.toContain('PIPE_REJECT_REMOTE_CLIENTS')
  })

  // ---- deliver_to_running_instance_windows: SQOS + owner check before write (T-46-01/02) --

  function deliverRegionProperties(code: string): {
    region: string | null
    hasSecurityQos: boolean
    hasGetSecurityInfo: boolean
    hasOwnerCheck: boolean
    ownerCheckBeforeWrite: boolean
  } {
    const region = fnRegion(code, 'fn deliver_to_running_instance_windows(')
    if (region === null) {
      return {
        region: null,
        hasSecurityQos: false,
        hasGetSecurityInfo: false,
        hasOwnerCheck: false,
        ownerCheckBeforeWrite: false
      }
    }
    // `writeln!(file` (not the bare word "write") is the specific token for the PAYLOAD write
    // -- a bare "write" substring would match `.write(true)` on the earlier OpenOptions call,
    // which only requests write ACCESS, not the actual write of the payload.
    const ownerIdx = region.indexOf('windows_pipe_owner_matches(')
    const writeIdx = region.indexOf('writeln!(file')
    return {
      region,
      hasSecurityQos: region.includes('security_qos_flags('),
      hasGetSecurityInfo: region.includes('GetSecurityInfo'),
      hasOwnerCheck: ownerIdx > -1,
      ownerCheckBeforeWrite:
        ownerIdx > -1 && writeIdx > -1 && ownerIdx < writeIdx
    }
  }

  test('Region (T-46-01/02): deliver_to_running_instance_windows pins security_qos_flags(/GetSecurityInfo/windows_pipe_owner_matches(, checked BEFORE the payload write', () => {
    const props = deliverRegionProperties(loadMainRsCode())
    expect(props.hasSecurityQos).toBe(true)
    expect(props.hasGetSecurityInfo).toBe(true)
    expect(props.hasOwnerCheck).toBe(true)
    expect(props.ownerCheckBeforeWrite).toBe(true)
  })

  test('self-test (RED proof): a writer that checks ownership AFTER writing fails the order check', () => {
    const regressed =
      'fn deliver_to_running_instance_windows(pipe_name: &str, user_sid: &str, payload: &str) -> Result<(), String> {\n' +
      '    let mut file = std::fs::OpenOptions::new().write(true).security_qos_flags(SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS).open(pipe_name).unwrap();\n' +
      '    writeln!(file, "{payload}").map_err(|e| format!("write failed: {e}")).unwrap();\n' +
      '    let owner_sid = GetSecurityInfo(handle);\n' +
      '    if !windows_pipe_owner_matches(&owner_sid, user_sid) {\n' +
      '        return Err("no".to_string());\n' +
      '    }\n' +
      '    Ok(())\n' +
      '}\n'
    const props = deliverRegionProperties(regressed)
    expect(props.hasSecurityQos).toBe(true)
    expect(props.hasGetSecurityInfo).toBe(true)
    expect(props.hasOwnerCheck).toBe(true)
    expect(props.ownerCheckBeforeWrite).toBe(false)
  })

  // ---- run_windows_single_instance_accept_loop: bounded read + validate-before-dispatch ----
  // (T-34.5-G6-20/23/25, T-46-09's own choke point)

  function acceptLoopProperties(code: string): {
    region: string | null
    hasAllTokens: boolean
    validatesBeforeDispatch: boolean
  } {
    const region = fnRegion(code, 'fn run_windows_single_instance_accept_loop(')
    if (region === null) {
      return {
        region: null,
        hasAllTokens: false,
        validatesBeforeDispatch: false
      }
    }
    const hasAllTokens =
      region.includes('protocol_url_arg(&[trimmed.to_string()])') &&
      region.includes('.take(4096)') &&
      region.includes('wait_for_pipe_client(') &&
      region.includes('bytes={}')
    const validateIdx = region.indexOf(
      'protocol_url_arg(&[trimmed.to_string()])'
    )
    const dispatchIdx = region.indexOf('"handleProtocolUrl"')
    const validatesBeforeDispatch =
      validateIdx > -1 && dispatchIdx > -1 && validateIdx < dispatchIdx
    return { region, hasAllTokens, validatesBeforeDispatch }
  }

  test('Region (T-34.5-G6-20/23/25): run_windows_single_instance_accept_loop pins protocol_url_arg(&[trimmed.to_string()]), .take(4096), wait_for_pipe_client(, and bytes={}, validating BEFORE dispatch', () => {
    const props = acceptLoopProperties(loadMainRsCode())
    expect(props.hasAllTokens).toBe(true)
    expect(props.validatesBeforeDispatch).toBe(true)
  })

  test('self-test (RED proof): a loop that dispatches before validating fails the order check', () => {
    const regressed =
      'fn run_windows_single_instance_accept_loop(primary: WindowsPrimaryPipe, accept_state: Arc<SidecarState>, accept_app_handle: AppHandle) {\n' +
      '    let mut reader = BufReader::new(file.take(4096));\n' +
      '    match accept_state.invoke("handleProtocolUrl".to_string(), vec![Value::String(trimmed.to_string())]) {\n' +
      '        Ok(_) => {}\n' +
      '        Err(_) => {}\n' +
      '    }\n' +
      '    let _ = protocol_url_arg(&[trimmed.to_string()]);\n' +
      '    eprintln!("bytes={}", trimmed.len());\n' +
      '    let _ = wait_for_pipe_client(&current);\n' +
      '}\n'
    const props = acceptLoopProperties(regressed)
    expect(props.hasAllTokens).toBe(true)
    expect(props.validatesBeforeDispatch).toBe(false)
  })

  // ---- wait_for_pipe_client: a client that wrote and left before the loop listened is accepted ----
  // (quick 261203-7g1) At a simultaneous cold start the winner listens only after run_setup, so the
  // loser has already written and closed: ConnectNamedPipe reports ERROR_NO_DATA (232) while the
  // written line stays readable. Treating 232 as a failure dropped the link and the instance.

  function waitForPipeClientProperties(code: string): {
    region: string | null
    acceptsBothCodes: boolean
  } {
    const region = fnRegion(code, 'fn wait_for_pipe_client(')
    if (region === null) return { region: null, acceptsBothCodes: false }
    return {
      region,
      acceptsBothCodes:
        region.includes('ERROR_PIPE_CONNECTED') &&
        region.includes('ERROR_NO_DATA')
    }
  }

  test('Region (quick 261203-7g1): wait_for_pipe_client accepts both ERROR_PIPE_CONNECTED and ERROR_NO_DATA', () => {
    const props = waitForPipeClientProperties(loadMainRsCode())
    expect(props.region).not.toBeNull()
    expect(props.acceptsBothCodes).toBe(true)
  })

  test('self-test (RED proof): a helper that accepts only ERROR_PIPE_CONNECTED fails the gate', () => {
    const regressed =
      'fn wait_for_pipe_client(pipe: &OwnedHandle) -> std::io::Result<()> {\n' +
      '    let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle() as HANDLE, std::ptr::null_mut()) };\n' +
      '    if connected != 0 { return Ok(()); }\n' +
      '    let last_error = unsafe { GetLastError() };\n' +
      '    if last_error == ERROR_PIPE_CONNECTED { return Ok(()); }\n' +
      '    Err(std::io::Error::from_raw_os_error(last_error as i32))\n' +
      '}\n'
    const props = waitForPipeClientProperties(regressed)
    expect(props.region).not.toBeNull()
    expect(props.acceptsBothCodes).toBe(false)
  })

  // ---- windows_pipe_sddl: DACL trustee is the validated SID, never a well-known alias ------
  // (REQ-46-03 default, decision point (b))

  function sddlRegionProperties(code: string): {
    region: string | null
    hasDaclAce: boolean
    hasForbiddenAlias: boolean
  } {
    const region = fnRegion(code, 'fn windows_pipe_sddl(')
    if (region === null) {
      return { region: null, hasDaclAce: false, hasForbiddenAlias: false }
    }
    const forbiddenTokens = [';;;OW)', ';;;WD)', ';;;AN)']
    return {
      region,
      hasDaclAce: region.includes('D:P(A;;GA;;;'),
      hasForbiddenAlias: forbiddenTokens.some((t) => region.includes(t))
    }
  }

  test('Region (REQ-46-03 default): windows_pipe_sddl emits D:P(A;;GA;;; and never a well-known SDDL alias (OW/WD/AN) as the trustee', () => {
    const props = sddlRegionProperties(loadMainRsCode())
    expect(props.hasDaclAce).toBe(true)
    expect(props.hasForbiddenAlias).toBe(false)
  })

  test('self-test (RED proof): an OW-based SDDL fails the alias gate', () => {
    const owBased =
      'fn windows_pipe_sddl(user_sid: Option<&str>) -> Option<String> {\n' +
      '    windows_single_instance_key(user_sid).map(|key| format!("O:{key}D:P(A;;GA;;;OW)"))\n' +
      '}\n'
    const props = sddlRegionProperties(owBased)
    expect(props.hasDaclAce).toBe(true)
    expect(props.hasForbiddenAlias).toBe(true)
  })

  // ---- Ordering (REQ-46-01): the guard runs before the Tauri builder is constructed --------

  function mainRegion(code: string): string | null {
    const start = code.indexOf('fn main(')
    if (start === -1) return null
    return code.slice(start)
  }

  test('Ordering (REQ-46-01): inside fn main(, acquire_single_instance_windows( precedes tauri::Builder::default()', () => {
    const region = mainRegion(loadMainRsCode())
    expect(region).not.toBeNull()
    const guardIdx = region!.indexOf('acquire_single_instance_windows(')
    const builderIdx = region!.indexOf('tauri::Builder::default()')
    expect(guardIdx).toBeGreaterThan(-1)
    expect(builderIdx).toBeGreaterThan(-1)
    expect(guardIdx).toBeLessThan(builderIdx)
  })

  test('self-test (RED proof, REQ-46-01): a synthetic main calling the guard AFTER Builder::default() fails', () => {
    const regressed =
      'fn main() {\n' +
      '    tauri::Builder::default()\n' +
      '        .setup(move |app| {\n' +
      '            let _ = acquire_single_instance_windows("x", 1);\n' +
      '            Ok(())\n' +
      '        });\n' +
      '}\n'
    const region = mainRegion(regressed)
    expect(region).not.toBeNull()
    const guardIdx = region!.indexOf('acquire_single_instance_windows(')
    const builderIdx = region!.indexOf('tauri::Builder::default()')
    expect(guardIdx).toBeGreaterThan(builderIdx)
  })

  // ---- Ordering (REQ-46-08): Builder::default() < .setup( < on_open_url( ------------------
  // Pins T-46-09 (cold-start double dispatch once Windows schemes become non-empty, plan
  // 46-04): RESEARCH Q6 proves the deep-link plugin's emit precedes listener registration for
  // tauri 2.11.5 / deep-link 2.4.9, so on_open_url must stay registered inside .setup(),
  // strictly after the builder exists.

  function builderSetupOnOpenUrlIndices(code: string): {
    builderIdx: number
    setupIdx: number
    onOpenUrlIdx: number
  } {
    return {
      builderIdx: code.indexOf('tauri::Builder::default()'),
      setupIdx: code.indexOf('.setup(move |app|'),
      onOpenUrlIdx: code.indexOf('on_open_url(')
    }
  }

  test('Ordering (REQ-46-08, on_open_url cold-start double dispatch): tauri::Builder::default() < .setup(move |app| < on_open_url(', () => {
    const idx = builderSetupOnOpenUrlIndices(loadMainRsCode())
    expect(idx.builderIdx).toBeGreaterThan(-1)
    expect(idx.setupIdx).toBeGreaterThan(-1)
    expect(idx.onOpenUrlIdx).toBeGreaterThan(-1)
    expect(idx.builderIdx).toBeLessThan(idx.setupIdx)
    expect(idx.setupIdx).toBeLessThan(idx.onOpenUrlIdx)
  })

  test('self-test (RED proof, REQ-46-08): on_open_url placed BEFORE .setup( fails the ordering gate', () => {
    const regressed =
      'fn main() {\n' +
      '    on_open_url(move |event| {});\n' +
      '    tauri::Builder::default()\n' +
      '        .setup(move |app| { Ok(()) });\n' +
      '}\n'
    const idx = builderSetupOnOpenUrlIndices(regressed)
    const inOrder =
      idx.builderIdx > -1 &&
      idx.setupIdx > -1 &&
      idx.onOpenUrlIdx > -1 &&
      idx.builderIdx < idx.setupIdx &&
      idx.setupIdx < idx.onOpenUrlIdx
    expect(inOrder).toBe(false)
  })

  test('self-test (RED proof, REQ-46-08): on_open_url placed BEFORE tauri::Builder::default( fails the ordering gate', () => {
    const regressed =
      'fn main() {\n' +
      '    on_open_url(move |event| {});\n' +
      '    let _ = 1;\n' +
      '    tauri::Builder::default();\n' +
      '}\n'
    const idx = builderSetupOnOpenUrlIndices(regressed)
    expect(idx.onOpenUrlIdx).toBeGreaterThan(-1)
    expect(idx.builderIdx).toBeGreaterThan(-1)
    expect(idx.onOpenUrlIdx).toBeLessThan(idx.builderIdx)
  })

  // ---- Decision point (b) pin (REQ-46-03): the pipe DACL is per-user, not per-logon-session -

  function decisionPointBProperties(code: string): {
    identityRegion: string | null
    sddlRegion: string | null
    identityHasTokenUser: boolean
    identityHasLogonSid: boolean
    identityHasSeGroupLogonId: boolean
    sddlHasDaclAce: boolean
  } {
    const identityRegion = fnRegion(code, 'fn current_user_identity(')
    const sddlRegion = fnRegion(code, 'fn windows_pipe_sddl(')
    return {
      identityRegion,
      sddlRegion,
      identityHasTokenUser:
        identityRegion !== null && identityRegion.includes('TokenUser'),
      identityHasLogonSid:
        identityRegion !== null && identityRegion.includes('TokenLogonSid'),
      identityHasSeGroupLogonId:
        identityRegion !== null && identityRegion.includes('SE_GROUP_LOGON_ID'),
      sddlHasDaclAce: sddlRegion !== null && sddlRegion.includes('D:P(A;;GA;;;')
    }
  }

  test('REQ-46-03 (decision point b, operator-overridable): pipe DACL is per-user token SID', () => {
    const props = decisionPointBProperties(loadMainRsCode())
    expect(props.identityHasTokenUser).toBe(true)
    expect(props.identityHasLogonSid).toBe(false)
    expect(props.identityHasSeGroupLogonId).toBe(false)
    expect(props.sddlHasDaclAce).toBe(true)
  })

  // To override this decision, see `windows_pipe_sddl`'s own doc comment in main.rs for the
  // full recipe (read the logon SID via `TokenLogonSid` or `TokenGroups`/`SE_GROUP_LOGON_ID`,
  // thread it in as a second parameter, keep `O:` as the user SID) -- then flip this test AND
  // the Rust
  // `windows_pipe_sddl_req_46_03_decision_point_b_operator_overridable_dacl_is_per_user_token_sid`
  // unit test together.
  test('self-test (RED proof, decision point b): a synthetic current_user_identity reading TokenLogonSid fails the pin', () => {
    const regressed =
      'fn current_user_identity() -> Option<(String, u32)> {\n' +
      '    let mut logon_sid: Vec<u8> = Vec::new();\n' +
      '    GetTokenInformation(token, TokenLogonSid, logon_sid.as_mut_ptr() as *mut core::ffi::c_void, 0, &mut 0);\n' +
      '    None\n' +
      '}\n'
    const props = decisionPointBProperties(regressed)
    expect(props.identityHasLogonSid).toBe(true)
  })

  // ---- Secondary exit: delivers, then unconditionally exits (46-RESEARCH.md Q5) ------------

  function secondaryExitRegion(code: string): string | null {
    // `lastIndexOf`, not `indexOf`: `WindowsSingleInstanceRole::Secondary` also appears once
    // earlier in the file, inside `acquire_single_instance_windows`'s own `return` statement
    // (constructing the variant, not exiting the process) -- the match ARM inside `main()` is
    // what this gate targets, and it is the LAST occurrence of the token in the file.
    const start = code.lastIndexOf('WindowsSingleInstanceRole::Secondary')
    if (start === -1) return null
    const end = code.indexOf('WindowsSingleInstanceRole::Primary', start)
    return end === -1 ? code.slice(start) : code.slice(start, end)
  }

  test('Secondary exit: the Secondary match arm delivers over the pipe, then unconditionally exits', () => {
    const region = secondaryExitRegion(loadMainRsCode())
    expect(region).not.toBeNull()
    expect(region).toContain('deliver_to_running_instance_windows(')
    expect(region).toContain('std::process::exit(0)')
    expect(
      region!.indexOf('deliver_to_running_instance_windows(')
    ).toBeLessThan(region!.indexOf('std::process::exit(0)'))
  })

  test('self-test (RED proof): a Secondary arm without exit fails', () => {
    const regressed =
      'match role {\n' +
      '    WindowsSingleInstanceRole::Secondary { pipe_name, user_sid } => {\n' +
      '        let _ = deliver_to_running_instance_windows(&pipe_name, &user_sid, "x");\n' +
      '    }\n' +
      '    WindowsSingleInstanceRole::Primary(pipe) => Some(pipe),\n' +
      '}\n'
    const region = secondaryExitRegion(regressed)
    expect(region).not.toBeNull()
    expect(region).toContain('deliver_to_running_instance_windows(')
    expect(region).not.toContain('std::process::exit(0)')
  })

  // ---- 46-06 gap closure: Windows focus-sentinel raise (46-LIVE-GATE.md Check 3) -----------
  // tao-0.35.3 on Windows: `set_visible(true)` issues no `ShowWindow` call for an
  // already-visible window, and `set_focus()` is gated on `!is_minimized` -- so `show()` +
  // `set_focus()` alone leaves a minimized window minimized. `unminimize()`
  // (`set_minimized(false)`) is the only one of the three that issues
  // `ShowWindow(hwnd, SW_RESTORE)`, and it must run FIRST. The Unix `__GAMELIB_FOCUS__` socket
  // arm is deliberately NOT gated here: it is frozen byte-identical to the pre-phase baseline by
  // the phase-46 Unix-region gate (`46-unix-cfg-regions.awk`), and is out of scope for 46-06.

  /**
   * Slices the Windows sentinel arm out of the accept loop's own `fnRegion`: from
   * `if trimmed == SINGLE_INSTANCE_FOCUS_SENTINEL` to the next `protocol_url_arg(&[trimmed`
   * validation call after it. Ends at the validation call, NOT at `return;` -- the raise
   * closure may itself contain an early return, so anchoring on `return;` would truncate early.
   */
  function sentinelArmRegion(code: string): string | null {
    const loopRegion = fnRegion(
      code,
      'fn run_windows_single_instance_accept_loop('
    )
    if (loopRegion === null) return null
    const start = loopRegion.indexOf(
      'if trimmed == SINGLE_INSTANCE_FOCUS_SENTINEL'
    )
    if (start === -1) return null
    const end = loopRegion.indexOf('protocol_url_arg(&[trimmed', start)
    if (end === -1) return null
    return loopRegion.slice(start, end)
  }

  function sentinelArmProperties(code: string): {
    region: string | null
    unminimizeIdx: number
    showIdx: number
    setFocusIdx: number
    hasReceivedLog: boolean
  } {
    const region = sentinelArmRegion(code)
    if (region === null) {
      return {
        region: null,
        unminimizeIdx: -1,
        showIdx: -1,
        setFocusIdx: -1,
        hasReceivedLog: false
      }
    }
    return {
      region,
      unminimizeIdx: region.indexOf('.unminimize()'),
      showIdx: region.indexOf('.show()'),
      setFocusIdx: region.indexOf('.set_focus()'),
      hasReceivedLog: region.includes('received single-instance focus sentinel')
    }
  }

  test('46-06 Region: the Windows sentinel arm calls unminimize() before show() before set_focus(), and logs receipt', () => {
    const props = sentinelArmProperties(loadMainRsCode())
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBeGreaterThan(-1)
    expect(props.showIdx).toBeGreaterThan(-1)
    expect(props.setFocusIdx).toBeGreaterThan(-1)
    expect(props.unminimizeIdx).toBeLessThan(props.showIdx)
    expect(props.showIdx).toBeLessThan(props.setFocusIdx)
    expect(props.hasReceivedLog).toBe(true)
  })

  test('46-06 self-test (RED proof, unminimize): a sentinel arm with show+set_focus but no unminimize fails', () => {
    const synthetic =
      'fn run_windows_single_instance_accept_loop(primary: WindowsPrimaryPipe, accept_state: Arc<SidecarState>, accept_app_handle: AppHandle) {\n' +
      '    if trimmed == SINGLE_INSTANCE_FOCUS_SENTINEL {\n' +
      '        let _ = window.show();\n' +
      '        let _ = window.set_focus();\n' +
      '        return;\n' +
      '    }\n' +
      '    let _ = protocol_url_arg(&[trimmed.to_string()]);\n' +
      '}\n'
    const props = sentinelArmProperties(synthetic)
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBe(-1)
  })

  test('46-06 self-test (RED proof, unminimize ordering): unminimize AFTER set_focus fails the ordering', () => {
    const synthetic =
      'fn run_windows_single_instance_accept_loop(primary: WindowsPrimaryPipe, accept_state: Arc<SidecarState>, accept_app_handle: AppHandle) {\n' +
      '    if trimmed == SINGLE_INSTANCE_FOCUS_SENTINEL {\n' +
      '        let _ = window.show();\n' +
      '        let _ = window.set_focus();\n' +
      '        let _ = window.unminimize();\n' +
      '        return;\n' +
      '    }\n' +
      '    let _ = protocol_url_arg(&[trimmed.to_string()]);\n' +
      '}\n'
    const props = sentinelArmProperties(synthetic)
    expect(props.unminimizeIdx).toBeGreaterThan(-1)
    expect(props.showIdx).toBeGreaterThan(-1)
    expect(props.setFocusIdx).toBeGreaterThan(-1)
    expect(
      props.unminimizeIdx < props.showIdx && props.showIdx < props.setFocusIdx
    ).toBe(false)
  })

  test('46-06 self-test (RED proof, region discipline): unminimize() OUTSIDE the sentinel arm is not picked up by the region gate', () => {
    const synthetic =
      'fn run_windows_single_instance_accept_loop(primary: WindowsPrimaryPipe, accept_state: Arc<SidecarState>, accept_app_handle: AppHandle) {\n' +
      '    if trimmed == SINGLE_INSTANCE_FOCUS_SENTINEL {\n' +
      '        let _ = window.show();\n' +
      '        let _ = window.set_focus();\n' +
      '        return;\n' +
      '    }\n' +
      '    let _ = protocol_url_arg(&[trimmed.to_string()]);\n' +
      '    let _ = window.unminimize();\n' +
      '}\n'
    const props = sentinelArmProperties(synthetic)
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBe(-1)
  })

  /**
   * Slices `code` from `startToken` to the next `endToken` after it -- used for the two tray
   * raise sites (shared code, outside every `#[cfg(unix)]` region), which have no dedicated
   * `fn` boundary of their own the way `fnRegion` needs.
   */
  function traySliceBetween(
    code: string,
    startToken: string,
    endToken: string
  ): string | null {
    const start = code.indexOf(startToken)
    if (start === -1) return null
    const end = code.indexOf(endToken, start)
    if (end === -1) return null
    return code.slice(start, end)
  }

  function trayShowArmProperties(code: string): {
    region: string | null
    unminimizeIdx: number
    showIdx: number
  } {
    const region = traySliceBetween(code, '"show" =>', '"about" =>')
    if (region === null) return { region: null, unminimizeIdx: -1, showIdx: -1 }
    return {
      region,
      unminimizeIdx: region.indexOf('.unminimize()'),
      showIdx: region.indexOf('.show()')
    }
  }

  test('46-06 Region: the tray "show" menu arm calls unminimize() before show()', () => {
    const props = trayShowArmProperties(loadMainRsCode())
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBeGreaterThan(-1)
    expect(props.showIdx).toBeGreaterThan(-1)
    expect(props.unminimizeIdx).toBeLessThan(props.showIdx)
  })

  test('46-06 self-test (RED proof): a tray "show" arm without unminimize fails', () => {
    const synthetic =
      '"show" => {\n' +
      '    if let Some(window) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {\n' +
      '        let _ = window.show();\n' +
      '        let _ = window.set_focus();\n' +
      '    }\n' +
      '}\n' +
      '"about" => open_about_window_from_tray(app_handle),\n'
    const props = trayShowArmProperties(synthetic)
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBe(-1)
  })

  function trayLeftClickProperties(code: string): {
    region: string | null
    unminimizeIdx: number
    showIdx: number
  } {
    const region = traySliceBetween(code, 'MouseButton::Left', '.build(app)')
    if (region === null) return { region: null, unminimizeIdx: -1, showIdx: -1 }
    return {
      region,
      unminimizeIdx: region.indexOf('.unminimize()'),
      showIdx: region.indexOf('.show()')
    }
  }

  test('46-06 Region: the tray icon left-click handler calls unminimize() before show()', () => {
    const props = trayLeftClickProperties(loadMainRsCode())
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBeGreaterThan(-1)
    expect(props.showIdx).toBeGreaterThan(-1)
    expect(props.unminimizeIdx).toBeLessThan(props.showIdx)
  })

  test('46-06 self-test (RED proof): a tray left-click handler without unminimize fails', () => {
    const synthetic =
      'if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {\n' +
      '    let app_handle = tray.app_handle();\n' +
      '    if let Some(window) = app_handle.get_webview_window(MAIN_WINDOW_LABEL) {\n' +
      '        let _ = window.show();\n' +
      '        let _ = window.set_focus();\n' +
      '    }\n' +
      '}\n' +
      '.build(app);\n'
    const props = trayLeftClickProperties(synthetic)
    expect(props.region).not.toBeNull()
    expect(props.unminimizeIdx).toBe(-1)
  })

  function foregroundGrantProperties(code: string): {
    region: string | null
    hasGetPid: boolean
    hasGrant: boolean
    ownerBeforeGrant: boolean
    grantBeforeWrite: boolean
    hasAsfwAny: boolean
  } {
    const region = fnRegion(code, 'fn deliver_to_running_instance_windows(')
    if (region === null) {
      return {
        region: null,
        hasGetPid: false,
        hasGrant: false,
        ownerBeforeGrant: false,
        grantBeforeWrite: false,
        hasAsfwAny: false
      }
    }
    const ownerIdx = region.indexOf('windows_pipe_owner_matches(')
    const grantIdx = region.indexOf('AllowSetForegroundWindow(')
    const writeIdx = region.indexOf('writeln!(file')
    return {
      region,
      hasGetPid: region.includes('GetNamedPipeServerProcessId('),
      hasGrant: grantIdx > -1,
      ownerBeforeGrant: ownerIdx > -1 && grantIdx > -1 && ownerIdx < grantIdx,
      grantBeforeWrite: grantIdx > -1 && writeIdx > -1 && grantIdx < writeIdx,
      hasAsfwAny: region.includes('ASFW_ANY')
    }
  }

  test('46-06 Region (T-46-16): deliver_to_running_instance_windows pins GetNamedPipeServerProcessId(/AllowSetForegroundWindow(, granted AFTER the owner check and BEFORE the payload write, never ASFW_ANY', () => {
    const props = foregroundGrantProperties(loadMainRsCode())
    expect(props.region).not.toBeNull()
    expect(props.hasGetPid).toBe(true)
    expect(props.hasGrant).toBe(true)
    expect(props.ownerBeforeGrant).toBe(true)
    expect(props.grantBeforeWrite).toBe(true)
    expect(props.hasAsfwAny).toBe(false)
  })

  test('46-06 self-test (RED proof, AllowSetForegroundWindow ordering): a grant issued BEFORE the owner check fails the ordering', () => {
    const regressed =
      'fn deliver_to_running_instance_windows(pipe_name: &str, user_sid: &str, payload: &str) -> Result<(), String> {\n' +
      '    let mut file = std::fs::OpenOptions::new().write(true).open(pipe_name).unwrap();\n' +
      '    unsafe { AllowSetForegroundWindow(server_pid); }\n' +
      '    let owner_sid = GetSecurityInfo(handle);\n' +
      '    if !windows_pipe_owner_matches(&owner_sid, user_sid) {\n' +
      '        return Err("no".to_string());\n' +
      '    }\n' +
      '    unsafe { GetNamedPipeServerProcessId(handle, &mut server_pid); }\n' +
      '    writeln!(file, "{payload}").map_err(|e| format!("write failed: {e}")).unwrap();\n' +
      '    Ok(())\n' +
      '}\n'
    const props = foregroundGrantProperties(regressed)
    expect(props.hasGetPid).toBe(true)
    expect(props.hasGrant).toBe(true)
    expect(props.ownerBeforeGrant).toBe(false)
  })

  test('46-06 self-test (RED proof, AllowSetForegroundWindow least privilege): passing ASFW_ANY fails the least-privilege check', () => {
    const regressed =
      'fn deliver_to_running_instance_windows(pipe_name: &str, user_sid: &str, payload: &str) -> Result<(), String> {\n' +
      '    if !windows_pipe_owner_matches(&owner_sid, user_sid) {\n' +
      '        return Err("no".to_string());\n' +
      '    }\n' +
      '    unsafe { AllowSetForegroundWindow(ASFW_ANY); }\n' +
      '    writeln!(file, "{payload}").map_err(|e| format!("write failed: {e}")).unwrap();\n' +
      '    Ok(())\n' +
      '}\n'
    const props = foregroundGrantProperties(regressed)
    expect(props.hasGrant).toBe(true)
    expect(props.hasAsfwAny).toBe(true)
  })
})

// Debug session `finder-reveal-no-selection` (2026-08-23), closing Phase 34.3 live-gate item 2 /
// gap G1 (REQ-34.3-11 item 2). `showItemInFolder` opened the correct folder but never SELECTED
// the target, because of a systemic macOS/Finder defect: the selection half of a reveal is
// dropped whenever the previously-frontmost app's window is on a different display/Space than
// the one Finder's reveal window opens on. The fix fires a follow-up Finder `select` Apple Event.
//
// WHY THIS GATE EXISTS AT ALL, stated plainly: the FIRST version of that fix was DEAD CODE and
// still passed its own "verified 8/8" check. It used `select POSIX file (item 1 of argv)` with no
// `as alias` coercion, which fails with AppleScript -1728 on EVERY invocation (measured 0/5), and
// `let _ = ...output()` discarded the failure so nothing ever said so. The 8/8 had been measured
// against a hand-typed osascript REPLICA rather than the shipped script. Two properties below --
// the coercion, and the non-discarded failure path -- are therefore each load-bearing, and each
// is invisible to every other kind of test in this repo: Rust unit tests cannot drive Finder, CI
// compiles no Rust at all, and a TS mock cannot observe the contents of a Rust string literal.
//
// WHAT THIS GATE CANNOT DO, so a future reader of a green dot is not misled: it proves the SOURCE
// SHAPE only. It cannot prove the Apple Event actually lands, that Finder selects anything, or
// that the cross-display defect is still worked around on a future macOS. That half is
// `34.3-HUMAN-UAT.md` item 2's live check (verified 3/3 through the real button on 2026-08-23).
describe('REQ-34.3-11 item 2 (debug session finder-reveal-no-selection) macOS Finder re-select workaround', () => {
  /**
   * Slices the workaround fn's own body out of `code`. Takes the source as an argument rather
   * than reading main.rs directly so the RED self-tests below drive this SAME extraction path
   * with synthetic input, per this file's existing `loadMainRsCode(source?)` convention.
   */
  function extractWorkaroundBody(code: string): string {
    const start = code.indexOf('fn macos_finder_reselect_workaround(')
    expect(start).toBeGreaterThan(-1)
    const end = code.indexOf('\n}', start)
    expect(end).toBeGreaterThan(start)
    return code.slice(start, end)
  }

  /**
   * The two properties whose absence made the first version of this fix a silent no-op. Returned
   * as a pair (not asserted inline) so the self-tests can run the identical predicate against a
   * synthetic regressed source and prove this gate goes RED, rather than merely asserting that
   * today's source happens to be green.
   */
  function revealFixProperties(code: string): {
    coercesToAlias: boolean
    discardsFailure: boolean
  } {
    const body = extractWorkaroundBody(code)
    return {
      coercesToAlias: body.includes('as alias)'),
      discardsFailure: /let\s+_\s*=\s*Command::new\("osascript"\)/.test(body)
    }
  }

  test('the workaround fn exists and is macOS-gated', () => {
    const code = loadMainRsCode()
    const fnIdx = code.indexOf('fn macos_finder_reselect_workaround(')
    expect(fnIdx).toBeGreaterThan(-1)
    // The cfg attribute must gate the fn itself -- a non-macOS build must not compile a Finder
    // AppleScript shell-out at all.
    const precedingCfg = code.lastIndexOf('#[cfg(target_os = "macos")]', fnIdx)
    expect(precedingCfg).toBeGreaterThan(-1)
    // Nothing but the attribute between it and the fn it gates (same technique as the tray
    // template test above).
    expect(code.slice(precedingCfg, fnIdx)).not.toContain(';')
  })

  test('the shell_show_item_in_folder arm calls the workaround, macOS-gated, AFTER reveal_item_in_dir', () => {
    const code = loadMainRsCode()
    const armStart = code.indexOf('RustInvokeChannel::ShellShowItemInFolder =>')
    expect(armStart).toBeGreaterThan(-1)
    const armEnd = code.indexOf('RustInvokeChannel::ShellOpenPath =>', armStart)
    expect(armEnd).toBeGreaterThan(armStart)
    // Phase 72-04 (D-15) moved the arm's body into shell_open.rs; the arm now only delegates,
    // so the reveal + workaround ordering is pinned on the delegate's own body.
    expect(code.slice(armStart, armEnd)).toContain(
      'shell_open::shell_show_item_in_folder('
    )
    // Phase 84 (84-05): the reveal + workaround body is `reveal_item`, shared with the native
    // `showLogFileInFolder` channel; `shell_show_item_in_folder` validates its args and calls it.
    const fnStart = code.indexOf('pub(crate) fn reveal_item(')
    expect(fnStart).toBeGreaterThan(-1)
    const fnEnd = code.indexOf('pub(crate) fn shell_open_path(', fnStart)
    expect(fnEnd).toBeGreaterThan(fnStart)
    const armBody = code.slice(fnStart, fnEnd)
    expect(armBody).toContain('reveal_item(app, a.path.as_str())')

    const revealIdx = armBody.indexOf('.reveal_item_in_dir(')
    const callIdx = armBody.indexOf('macos_finder_reselect_workaround(')
    expect(revealIdx).toBeGreaterThan(-1)
    expect(callIdx).toBeGreaterThan(revealIdx)
    // The call site is itself cfg-gated, not merely the fn definition.
    const cfgIdx = armBody.lastIndexOf('#[cfg(target_os = "macos")]', callIdx)
    expect(cfgIdx).toBeGreaterThan(revealIdx)
    expect(armBody.slice(cfgIdx, callIdx)).not.toContain(';')
  })

  test('LOAD-BEARING: the AppleScript coerces the POSIX file specifier with `as alias`', () => {
    // Without this, Finder's `select` gets an unresolved specifier and errors -1728 every time.
    // Measured during the debug session: uncoerced 0/5 success, coerced 5/5.
    expect(revealFixProperties(loadMainRsCode()).coercesToAlias).toBe(true)
  })

  test('LOAD-BEARING: the osascript result is NOT discarded into `let _ =`', () => {
    // The dead-code version above survived precisely because its failure was thrown away. The
    // failure path must remain observable.
    const code = loadMainRsCode()
    expect(revealFixProperties(code).discardsFailure).toBe(false)
    expect(extractWorkaroundBody(code)).toContain('eprintln!')
  })

  test('the path is passed as an osascript argv ARGUMENT, never interpolated into script text', () => {
    // Interpolating a path into AppleScript source would be an injection surface and would need
    // quote/backslash escaping. `on run argv` + a separate .arg() avoids both.
    const body = extractWorkaroundBody(loadMainRsCode())
    expect(body).toContain('on run argv')
    expect(body).toContain('item 1 of argv')
    expect(body).not.toMatch(/format!\s*\(\s*"[^"]*tell application/)
  })

  test('SELF-TEST (RED direction): this gate rejects the exact dead-code form that shipped and passed an 8/8 replica check', () => {
    // Verbatim shape of the original committed fix, which never once succeeded at runtime.
    const regressed = [
      '#[cfg(target_os = "macos")]',
      'fn macos_finder_reselect_workaround(path: &str) {',
      '    let path = path.to_string();',
      '    thread::spawn(move || {',
      '        let _ = Command::new("osascript")',
      '            .arg("-e")',
      '            .arg("on run argv\\n  tell application \\"Finder\\" to select POSIX file (item 1 of argv)\\nend run")',
      '            .arg(&path)',
      '            .output();',
      '    });',
      '}'
    ].join('\n')
    const props = revealFixProperties(regressed)
    // Both load-bearing properties must read as VIOLATED against the known-bad source -- if
    // either came back "fine" here, the corresponding test above would be incapable of ever
    // failing and would be a green dot guarding nothing.
    expect(props.coercesToAlias).toBe(false)
    expect(props.discardsFailure).toBe(true)
  })

  test('SELF-TEST (RED direction): a comment merely NAMING `as alias` does not satisfy the coercion gate', () => {
    // main.rs's own comments discuss `as alias` and `POSIX file` at length (that is why the
    // coercion is explained in situ), so an unstripped gate could pass on prose alone even if the
    // real script reverted. Proves the comment-stripping, not the file's current contents.
    const commentOnly = [
      '#[cfg(target_os = "macos")]',
      'fn macos_finder_reselect_workaround(path: &str) {',
      '    // the `as alias)` coercion is required here',
      '    let out = Command::new("osascript").arg("-e").arg("select POSIX file x").output();',
      '    eprintln!("{:?}", out);',
      '}'
    ].join('\n')
    expect(
      revealFixProperties(loadMainRsCode(commentOnly)).coercesToAlias
    ).toBe(false)
  })
})

// Quick 260907-9co -- tray About must RAISE the main window before mounting the modal. The
// tray's "About GameLib" item was found to mount the About modal inside a `main` window it never
// raised: a hidden (`startInTray`), minimized, or backgrounded `main` swallowed the whole
// interaction. Since quick `260905-d33` there is no separate About `WebviewWindow` -- the modal
// mounts app-level inside `main` (`AboutDialogHost`), so a `main` that is not up and frontmost
// shows the user nothing at all.
//
// CI runs no cargo step, and `open_about_window_from_tray` takes `&AppHandle`, so it is not
// unit-testable without a running Tauri app anyway. This gate mirrors the
// `macos_finder_reselect_workaround` block above: a body slicer, a properties predicate returned
// (not asserted inline) so RED self-tests can drive it with synthetic source, and a prose-only
// self-test proving the comment-stripping is load-bearing (the corrected doc comment names
// `set_focus`, `show` and `unminimize`, so an unstripped gate could pass on prose alone).
describe('quick 260907-9co -- tray About must RAISE the main window before mounting the modal', () => {
  /**
   * Slices `open_about_window_from_tray`'s own body out of `code`. Takes the source as an
   * argument (not reading main.rs directly) so the RED self-tests below drive this SAME
   * extraction path with synthetic input, per this file's `loadMainRsCode(source?)` convention.
   * The function's only column-0 `}` is its terminator, so `indexOf('\n}', start)` is safe here.
   */
  function extractAboutTrayBody(code: string): string {
    const start = code.indexOf('fn open_about_window_from_tray(')
    expect(start).toBeGreaterThan(-1)
    const end = code.indexOf('\n}', start)
    expect(end).toBeGreaterThan(start)
    return code.slice(start, end)
  }

  /**
   * The four call-site indices whose relative order determines whether the window is fully
   * raised before the modal-mounting eval runs. Returned as a plain object (not asserted
   * inline) so the self-tests can drive the identical predicate against synthetic regressed
   * source and prove this gate goes RED, rather than merely asserting today's source is green.
   */
  function aboutTrayRaiseProperties(code: string): {
    unminimizeIdx: number
    showIdx: number
    focusIdx: number
    evalIdx: number
  } {
    const body = extractAboutTrayBody(code)
    return {
      unminimizeIdx: body.indexOf('.unminimize()'),
      showIdx: body.indexOf('.show()'),
      focusIdx: body.indexOf('.set_focus()'),
      evalIdx: body.indexOf('.eval(')
    }
  }

  test('all four raise/eval calls exist in the real (comment-stripped) source', () => {
    const props = aboutTrayRaiseProperties(loadMainRsCode())
    expect(props.unminimizeIdx).toBeGreaterThan(-1)
    expect(props.showIdx).toBeGreaterThan(-1)
    expect(props.focusIdx).toBeGreaterThan(-1)
    expect(props.evalIdx).toBeGreaterThan(-1)
  })

  test('LOAD-BEARING ORDERING: unminimize, then show, then set_focus, then the eval LAST -- the window must already be up when the modal mounts', () => {
    const props = aboutTrayRaiseProperties(loadMainRsCode())
    expect(props.unminimizeIdx).toBeLessThan(props.showIdx)
    expect(props.showIdx).toBeLessThan(props.focusIdx)
    expect(props.focusIdx).toBeLessThan(props.evalIdx)
  })

  test('SELF-TEST (RED direction): the exact HEAD form (get_webview_window + eval only) has no raise calls at all', () => {
    const headForm = [
      'fn open_about_window_from_tray(app: &AppHandle) {',
      '    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {',
      '        eprintln!("[shell] WARN: tray About: no window -- skipping");',
      '        return;',
      '    };',
      '    if let Err(e) = window.eval("window.api?.showAboutWindow?.()") {',
      '        eprintln!("[shell] WARN: tray About: eval failed ({e})");',
      '    }',
      '}'
    ].join('\n')
    const props = aboutTrayRaiseProperties(headForm)
    expect(props.unminimizeIdx).toBe(-1)
    expect(props.showIdx).toBe(-1)
    expect(props.focusIdx).toBe(-1)
    // The eval itself is unchanged by this fix and must still be found.
    expect(props.evalIdx).toBeGreaterThan(-1)
  })

  test('SELF-TEST (RED direction): raise calls placed AFTER the eval fail the ordering chain', () => {
    const regressedOrder = [
      'fn open_about_window_from_tray(app: &AppHandle) {',
      '    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else { return; };',
      '    if let Err(e) = window.eval("window.api?.showAboutWindow?.()") {',
      '        eprintln!("[shell] WARN: tray About: eval failed ({e})");',
      '    }',
      '    let _ = window.unminimize();',
      '    let _ = window.show();',
      '    let _ = window.set_focus();',
      '}'
    ].join('\n')
    const props = aboutTrayRaiseProperties(regressedOrder)
    // All four calls exist, but the eval is FIRST -- the ordering chain must not hold.
    expect(props.evalIdx).toBeGreaterThan(-1)
    expect(
      props.unminimizeIdx < props.showIdx &&
        props.showIdx < props.focusIdx &&
        props.focusIdx < props.evalIdx
    ).toBe(false)
  })

  test('SELF-TEST (RED direction, comment-stripping is load-bearing): a doc comment merely NAMING unminimize/show/set_focus does not satisfy the gate', () => {
    // The corrected doc comment (Task 2) will name all three calls in prose above the fn. This
    // proves the stripping does work, rather than the gate passing on the comment the next task
    // is about to write.
    const proseOnly = [
      '/// This raises the window by calling unminimize(), then show(), then set_focus(),',
      '/// before the eval below runs, per fix 260907-9co.',
      'fn open_about_window_from_tray(app: &AppHandle) {',
      '    let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else { return; };',
      '    if let Err(e) = window.eval("window.api?.showAboutWindow?.()") {',
      '        eprintln!("[shell] WARN: tray About: eval failed ({e})");',
      '    }',
      '}'
    ].join('\n')
    const props = aboutTrayRaiseProperties(loadMainRsCode(proseOnly))
    expect(props.unminimizeIdx).toBe(-1)
    expect(props.showIdx).toBe(-1)
    expect(props.focusIdx).toBe(-1)
  })
})

describe('quick 260930-lyk: tray Auto reads the TASKBAR theme, never the app theme', () => {
  test('main.rs reads SystemUsesLightTheme from the Personalize key', () => {
    const code = loadMainRsCode()
    expect(code).toContain('SystemUsesLightTheme')
    expect(code).toContain('Themes\\Personalize')
  })

  test('the watcher is triggered by RegNotifyChangeKeyValue on value changes', () => {
    const code = loadMainRsCode()
    expect(code).toContain('RegNotifyChangeKeyValue')
    expect(code).toContain('REG_NOTIFY_CHANGE_LAST_SET')
  })

  test('main.rs never reads the app-theme value or the window theme', () => {
    const code = loadMainRsCode()
    expect(code).not.toContain('AppsUseLightTheme')
    // The no-argument window-theme getter. The `.theme(Some(...))` builder calls take an
    // argument and do not match.
    expect(code).not.toMatch(/\.theme\(\)/)
  })

  test('NON-VACUITY: the RAW main.rs does carry AppsUseLightTheme (the rationale comment), so the negative gate above is comment-scoped rather than trivially true', () => {
    const raw = readTauriShellProductionSource()
    expect(raw).toContain('AppsUseLightTheme')
    expect(loadMainRsCode(raw)).not.toContain('AppsUseLightTheme')
  })
})

// Quick task 260930-q11 (closes `34.4.2-REVIEW.md`'s WR-02 at the desk; the live gate is the
// operator's). Both login-sheet paths used to resolve two raw `NSWindow` addresses on the calling
// WORKER thread, wrap them in a local Send-pointer shim, and dereference them inside a closure
// that ran later -- 250ms later on the present path, measured at `deferred_elapsed=260.3ms` in
// the debug session's round-3 live log. The addresses are now resolved INSIDE the main-thread
// closure that uses them, via `login_window_ns_window_retained`, which retains immediately.
//
// The justification these gates protect is stronger than "the window might close mid-flight":
// `tauri::Window::ns_window()` hands back an AUTORELEASED pointer
// (`tauri-2.11.5/src/window/mod.rs:1642`), so its guaranteed validity is bounded by the
// autorelease pool of the thread that resolved it, not by the window's lifetime -- the old shape
// was out of contract UNCONDITIONALLY. Verification here is deliberately STRUCTURAL: a timing
// test would pass on the defective code most of the time, which is exactly the property that let
// this shape survive nine live-gate attempts.
describe('quick 260930-q11: both login-sheet paths resolve their NSWindow handles inside the main-thread closure that uses them', () => {
  /**
   * Slices one of the two login-sheet fn bodies out of `code`, from `fn NAME(` (inclusive) to the
   * next `#[cfg(target_os = "macos")]` attribute (exclusive). This is `extractPristineLoginFnBody`'s
   * idiom (above) parameterized by name -- deliberately REUSED rather than a second extraction
   * convention invented alongside it. Both bounds are `expect()`ed so an `indexOf` miss fails
   * loudly instead of silently slicing from the file start.
   *
   * Re-confirmed against the POST-fix source (2026-09-30, after this quick task rewrote both
   * bodies): neither body contains an inner `#[cfg(...)]` attribute, and the next top-level one
   * after each is the attribute on the following item -- `register_presented_login_sheet` after
   * present, `clear_default_data_store_cookies_for_domain` after dismiss.
   */
  function extractLoginSheetFnBody(code: string, fnName: string): string {
    const start = code.indexOf(`fn ${fnName}(`)
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    return code.slice(start, end)
  }

  /**
   * Local copy of the Plan 02 block's brace matcher, duplicated per this file's own stated
   * convention there ("kept as a local copy rather than a shared export since neither block
   * currently imports from the other"). Used to bound the DEFERRED GCD closure so the positive
   * test can prove the resolution sits INSIDE it rather than merely after its marker. Safe over
   * these bodies: every `{`/`}` in their `eprintln!` format strings is balanced, so depth
   * counting is not confused by the string literals.
   */
  function extractBracedBlock(code: string, openMarker: string): string {
    const markerIdx = code.indexOf(openMarker)
    expect(markerIdx).toBeGreaterThan(-1)
    const braceStart = code.indexOf('{', markerIdx)
    expect(braceStart).toBeGreaterThan(-1)
    let depth = 0
    let i = braceStart
    for (; i < code.length; i++) {
      if (code[i] === '{') depth++
      else if (code[i] === '}') {
        depth--
        if (depth === 0) break
      }
    }
    expect(depth).toBe(0)
    return code.slice(markerIdx, i + 1)
  }

  const LOGIN_SHEET_FNS = [
    'present_login_window_as_sheet',
    'dismiss_login_window_sheet'
  ]

  // The two literals this quick task deleted from BOTH bodies, taken from the pre-fix HEAD text
  // (`git show c66d9a242:src-tauri/src/main.rs`, and unchanged at the 9f7cd017a this task ran
  // against). Both are still legitimately present ELSEWHERE in the file, which is precisely why
  // the negatives below are scoped to the two sliced bodies and never applied file-wide:
  //   - the Send-pointer shim survives in `open_pristine_epic_login_window`, where it carries the
  //     webview content-view pointer and the `NSEvent` monitor token;
  //   - `as *const objc2_app_kit::NSWindow` survives in the Esc local monitor, where it runs the
  //     OPPOSITE direction -- a reference cast TO a `usize` for an identity comparison that never
  //     dereferences anything.
  // A file-wide negative would false-fire on both.
  const SEND_PTR_SHIM_IMPL = 'unsafe impl Send for SendPtr'
  const RAW_NSWINDOW_CAST = 'as *const objc2_app_kit::NSWindow'

  /**
   * The predicate both negatives reduce to. Takes the comment-stripped source as an ARGUMENT (not
   * reading main.rs itself) so the RED-direction self-tests below drive this exact code path with
   * injected pre-fix source -- this file's `loadMainRsCode(source?)` convention -- rather than
   * stashing or checking out `src-tauri/src/main.rs`. A working-tree swap would leave the pre-fix
   * file in place if interrupted, and silently becomes a no-op once the fix is committed.
   */
  function loginSheetHandleHopProperties(
    code: string,
    fnName: string
  ): {
    hasSendPtrShim: boolean
    hasRawNsWindowCast: boolean
    hasRetainedResolver: boolean
  } {
    const body = extractLoginSheetFnBody(code, fnName)
    return {
      hasSendPtrShim: body.includes(SEND_PTR_SHIM_IMPL),
      hasRawNsWindowCast: body.includes(RAW_NSWINDOW_CAST),
      hasRetainedResolver: body.includes('login_window_ns_window_retained(')
    }
  }

  // Faithful reproductions of the PRE-FIX HEAD shape for each function: resolution at the fn top,
  // the local Send-pointer shim with its `unsafe impl`, the disjoint-capture rebindings, and the
  // raw-address-to-`&NSWindow` reconstructions inside the closure. Each span ends with a trailing
  // `#[cfg(target_os = "macos")]` so the slicer above finds a real end bound, exactly as it does
  // in main.rs. Synthetic rather than a literal `git show` capture -- the convention the file's
  // other `SELF-TEST (RED direction)` tests already follow -- but structurally identical on every
  // property these gates assert.
  const PRE_FIX_PRESENT_SPAN = [
    '#[cfg(target_os = "macos")]',
    'fn present_login_window_as_sheet(app: &AppHandle, label: &str) -> bool {',
    '    let started = std::time::Instant::now();',
    '    let Some(parent_addr) = login_window_ns_window(app, MAIN_WINDOW_LABEL) else {',
    '        return false;',
    '    };',
    '    let Some(child_addr) = login_window_ns_window(app, label) else {',
    '        return false;',
    '    };',
    '    struct SendPtr(*mut std::ffi::c_void);',
    '    unsafe impl Send for SendPtr {}',
    '    let parent_ptr = SendPtr(parent_addr as *mut std::ffi::c_void);',
    '    let child_ptr = SendPtr(child_addr as *mut std::ffi::c_void);',
    '    let (tx, rx) = mpsc_channel::<bool>();',
    '    if let Err(e) = app.run_on_main_thread(move || {',
    '        let parent_ptr = parent_ptr;',
    '        let child_ptr = child_ptr;',
    '        let _ = dispatch2::DispatchQueue::main().after(when, move || {',
    '            let parent_ptr = parent_ptr;',
    '            let child_ptr = child_ptr;',
    '            let parent: &objc2_app_kit::NSWindow =',
    '                unsafe { &*(parent_ptr.0 as *const objc2_app_kit::NSWindow) };',
    '            let child: &objc2_app_kit::NSWindow =',
    '                unsafe { &*(child_ptr.0 as *const objc2_app_kit::NSWindow) };',
    '            parent.beginSheet_completionHandler(child, None);',
    '            let _ = tx.send(child.isSheet());',
    '        });',
    '    }) {',
    '        return false;',
    '    }',
    '    true',
    '}',
    '',
    '#[cfg(target_os = "macos")]',
    'fn register_presented_login_sheet(label: &str) {}'
  ].join('\n')

  const PRE_FIX_DISMISS_SPAN = [
    '#[cfg(target_os = "macos")]',
    'fn dismiss_login_window_sheet(app: &AppHandle, label: &str) {',
    '    let Some(parent_addr) = login_window_ns_window(app, MAIN_WINDOW_LABEL) else {',
    '        return;',
    '    };',
    '    let Some(child_addr) = login_window_ns_window(app, label) else {',
    '        return;',
    '    };',
    '    struct SendPtr(*mut std::ffi::c_void);',
    '    unsafe impl Send for SendPtr {}',
    '    let parent_ptr = SendPtr(parent_addr as *mut std::ffi::c_void);',
    '    let child_ptr = SendPtr(child_addr as *mut std::ffi::c_void);',
    '    let (tx, rx) = mpsc_channel::<()>();',
    '    if let Err(e) = app.run_on_main_thread(move || {',
    '        let parent_ptr = parent_ptr;',
    '        let child_ptr = child_ptr;',
    '        let parent: &objc2_app_kit::NSWindow =',
    '            unsafe { &*(parent_ptr.0 as *const objc2_app_kit::NSWindow) };',
    '        let child: &objc2_app_kit::NSWindow =',
    '            unsafe { &*(child_ptr.0 as *const objc2_app_kit::NSWindow) };',
    '        parent.endSheet(child);',
    '        let _ = tx.send(());',
    '    }) {',
    '        return;',
    '    }',
    '}',
    '',
    '#[cfg(target_os = "macos")]',
    'fn clear_default_data_store_cookies_for_domain(app: &AppHandle) {}'
  ].join('\n')

  test('NEGATIVE (D-01/D-03): neither login-sheet fn body carries a Send-pointer shim or a raw-address-to-&NSWindow reconstruction', () => {
    const code = loadMainRsCode()
    for (const fnName of LOGIN_SHEET_FNS) {
      const props = loginSheetHandleHopProperties(code, fnName)
      expect(props.hasSendPtrShim).toBe(false)
      expect(props.hasRawNsWindowCast).toBe(false)
    }
  })

  test('POSITIVE (D-05): each login-sheet fn body CALLS login_window_ns_window_retained -- deleting the resolution outright would otherwise satisfy the negatives above', () => {
    const code = loadMainRsCode()
    for (const fnName of LOGIN_SHEET_FNS) {
      expect(
        loginSheetHandleHopProperties(code, fnName).hasRetainedResolver
      ).toBe(true)
    }
  })

  test("POSITIVE (D-01, NESTING): the present path's resolutions sit INSIDE the deferred GCD closure, not at the function top -- hoisting them back out is what this quick task exists to prevent", () => {
    const body = extractLoginSheetFnBody(
      loadMainRsCode(),
      'present_login_window_as_sheet'
    )
    // Brace-matched form (not a bare index ordering): proves containment in the deferred
    // closure's own block rather than mere position after its marker, so a resolution reinstated
    // AFTER the `.after(...)` call returns would still fail.
    const deferredBlock = extractBracedBlock(
      body,
      'dispatch2::DispatchQueue::main().after('
    )
    const deferredResolutions =
      deferredBlock.match(/login_window_ns_window_retained\(/g) ?? []
    expect(deferredResolutions).toHaveLength(2)
    // ...and NOTHING resolves outside that block, which is where the pre-fix code did it.
    const bodyResolutions =
      body.match(/login_window_ns_window_retained\(/g) ?? []
    expect(bodyResolutions).toHaveLength(2)
  })

  test("POSITIVE (D-06, T-q11-03): the present path's two unresolvable-window arms SEND false rather than bare-returning -- a bare return strands the caller on rx.recv_timeout for the full 10s before the visible fallback can run", () => {
    const body = extractLoginSheetFnBody(
      loadMainRsCode(),
      'present_login_window_as_sheet'
    )
    expect(body.match(/tx\.send\(false\)/g) ?? []).toHaveLength(2)
  })

  test('POSITIVE (D-06, WR-01 preserved): every arm of the dismiss closure signals on tx -- three sends, so the healthy "window already gone" path reports a CONFIRMED hop and is never re-registered', () => {
    const body = extractLoginSheetFnBody(
      loadMainRsCode(),
      'dismiss_login_window_sheet'
    )
    expect(body.match(/tx\.send\(\(\)\)/g) ?? []).toHaveLength(3)
  })

  test('POSITIVE: exactly ONE unsafe impl Send for SendPtr survives in the comment-stripped source, and it is inside open_pristine_epic_login_window (3 at HEAD: pristine plus one per login-sheet path)', () => {
    const code = loadMainRsCode()
    expect(code.match(/unsafe impl Send for SendPtr/g) ?? []).toHaveLength(1)
    const start = code.indexOf('fn open_pristine_epic_login_window(')
    expect(start).toBeGreaterThan(-1)
    const end = fnEndAfter(code, start)
    expect(end).toBeGreaterThan(start)
    expect(code.slice(start, end)).toContain(SEND_PTR_SHIM_IMPL)
  })

  test("NON-VACUITY arm 1: both forbidden literals ARE still present in the comment-stripped source outside the two bodies -- a typo'd literal matching nothing anywhere would pass the negatives everywhere", () => {
    const code = loadMainRsCode()
    expect(code).toContain(SEND_PTR_SHIM_IMPL)
    expect(code).toContain(RAW_NSWINDOW_CAST)
    // And they are where this block claims: the shim in the pristine Epic arm, the cast in the
    // Esc monitor's identity comparison (`(&*event_window) as *const ... as usize`), which casts
    // a reference TO a usize -- the opposite direction from the deleted reconstructions.
    expect(code).toContain('(&*event_window) as *const objc2_app_kit::NSWindow')
  })

  test('NON-VACUITY arm 2: the RAW main.rs names the deleted `SendPtr` wrapper in the replacement prose, and stripping removes it -- so the negatives above are genuinely comment-scoped, not accidentally true because the phrase left the file', () => {
    const raw = readTauriShellProductionSource()
    // This exact phrase occurs ONLY in the doc-comment prose this quick task wrote on both
    // login-sheet paths ("The `SendPtr` wrapper and the two raw-address ... casts this function
    // used to carry are gone"), never in code. NOTE for a future reader: because
    // `loadMainRsCode()` strips comments, a replacement comment that NAMES the deleted shim does
    // not break the negatives above. Do not "fix" that prose -- it is fine, and this test is what
    // proves it is fine.
    expect(raw).toContain('`SendPtr` wrapper')
    expect(loadMainRsCode(raw)).not.toContain('`SendPtr` wrapper')
  })

  test('SELF-TEST (RED direction): the pre-fix HEAD shape of BOTH paths -- resolution at the fn top, the SendPtr shim, the raw casts inside the closure -- is REJECTED by the q11 negatives and fails the positive, proven with injected source that mutates nothing', () => {
    for (const [fnName, span] of [
      ['present_login_window_as_sheet', PRE_FIX_PRESENT_SPAN],
      ['dismiss_login_window_sheet', PRE_FIX_DISMISS_SPAN]
    ] as const) {
      const props = loginSheetHandleHopProperties(loadMainRsCode(span), fnName)
      // Both negatives FIRE on the pre-fix shape -- this is the gate seeing the defect it exists
      // for, which is the whole reason this arm is here rather than a green-only assertion.
      expect(props.hasSendPtrShim).toBe(true)
      expect(props.hasRawNsWindowCast).toBe(true)
      // ...and the positive gate also fails, since the pre-fix code has no retaining resolver.
      expect(props.hasRetainedResolver).toBe(false)
    }
  })

  test('SELF-TEST (RED direction): a q11 body that passes both negatives by HOISTING the resolution back to the function top still fails the nesting assertion', () => {
    const hoisted = [
      '#[cfg(target_os = "macos")]',
      'fn present_login_window_as_sheet(app: &AppHandle, label: &str) -> bool {',
      '    let Some(parent) = login_window_ns_window_retained(app, MAIN_WINDOW_LABEL) else {',
      '        return false;',
      '    };',
      '    let Some(child) = login_window_ns_window_retained(app, label) else {',
      '        return false;',
      '    };',
      '    let (tx, rx) = mpsc_channel::<bool>();',
      '    if let Err(e) = app.run_on_main_thread(move || {',
      '        let _ = dispatch2::DispatchQueue::main().after(when, move || {',
      '            parent.beginSheet_completionHandler(&child, None);',
      '            let _ = tx.send(child.isSheet());',
      '        });',
      '    }) {',
      '        return false;',
      '    }',
      '    true',
      '}',
      '',
      '#[cfg(target_os = "macos")]',
      'fn register_presented_login_sheet(label: &str) {}'
    ].join('\n')
    const code = loadMainRsCode(hoisted)
    const props = loginSheetHandleHopProperties(
      code,
      'present_login_window_as_sheet'
    )
    // No shim, no raw cast, and it DOES call the retaining resolver -- so the negatives and the
    // plain positive are both satisfied. Only the nesting assertion catches it.
    expect(props.hasSendPtrShim).toBe(false)
    expect(props.hasRawNsWindowCast).toBe(false)
    expect(props.hasRetainedResolver).toBe(true)
    const body = extractLoginSheetFnBody(code, 'present_login_window_as_sheet')
    const deferredBlock = extractBracedBlock(
      body,
      'dispatch2::DispatchQueue::main().after('
    )
    expect(
      deferredBlock.match(/login_window_ns_window_retained\(/g) ?? []
    ).toHaveLength(0)
  })

  test('SELF-TEST (RED direction, comment-stripping is load-bearing): a doc comment merely naming the SendPtr shim and the raw NSWindow cast does not make the q11 negatives fire', () => {
    const proseOnly = [
      '#[cfg(target_os = "macos")]',
      '/// The `SendPtr` wrapper and its `unsafe impl Send for SendPtr` are gone, along with the',
      '/// `unsafe { &*(ptr as *const objc2_app_kit::NSWindow) }` reconstructions.',
      'fn present_login_window_as_sheet(app: &AppHandle, label: &str) -> bool {',
      '    let _ = dispatch2::DispatchQueue::main().after(when, move || {',
      '        let Some(parent) = login_window_ns_window_retained(&app2, MAIN_WINDOW_LABEL) else {',
      '            let _ = tx.send(false);',
      '            return;',
      '        };',
      '        let Some(child) = login_window_ns_window_retained(&app2, &label2) else {',
      '            let _ = tx.send(false);',
      '            return;',
      '        };',
      '        parent.beginSheet_completionHandler(&child, None);',
      '    });',
      '    true',
      '}',
      '',
      '#[cfg(target_os = "macos")]',
      'fn register_presented_login_sheet(label: &str) {}'
    ].join('\n')
    const props = loginSheetHandleHopProperties(
      loadMainRsCode(proseOnly),
      'present_login_window_as_sheet'
    )
    expect(props.hasSendPtrShim).toBe(false)
    expect(props.hasRawNsWindowCast).toBe(false)
    expect(props.hasRetainedResolver).toBe(true)
  })
})

describe('main.rs sidecar_send does not write the pipe on the main thread (todo 2026-10-05 tauri-rpc-transport-minor-defects, defect 2)', () => {
  // A non-async `#[tauri::command]` runs on the main thread in Tauri v2. `sidecar_send` used to
  // take the stdin mutex and do a blocking `write_all`/`flush` there, so a busy sidecar with a
  // full pipe froze the UI. It now only enqueues onto a single FIFO writer thread (order across
  // sends is preserved, which an `async` + `spawn_blocking` pool would not guarantee). The
  // queue's behaviour is covered by main.rs's own `send_writer_*` tests.
  test('the sidecar_send body enqueues and never calls write_frame itself', () => {
    const code = loadMainRsCode()
    const fnIdx = code.indexOf('fn sidecar_send(')
    expect(fnIdx).toBeGreaterThan(-1)
    const body = code.slice(fnIdx, code.indexOf('\n}', fnIdx))
    expect(body).not.toContain('write_frame(')
    expect(body).toContain('SidecarSendQueue')
  })
})

/**
 * Guard for the shared shell-source helper (quick task 261106-ab1): `main.rs` was split into
 * module files, and every source-text test reads through `readTauriShellSource()`. These pins keep
 * a new module, or a new direct `main.rs` reader, from dropping out of scope silently.
 */
describe('tauriShellSource helper scope', () => {
  const REPO_ROOT = join(__dirname, '..', '..', '..')
  const SHELL_SRC = join(REPO_ROOT, 'src-tauri', 'src')

  it('lists main.rs LAST (its mod tests is the final item) and none of the pre-split sibling modules', () => {
    const files = listTauriShellSourceFiles()
    expect(files[files.length - 1]).toBe('main.rs')
    expect(files.filter((f) => f === 'main.rs')).toHaveLength(1)
    for (const sibling of PRE_SPLIT_SIBLING_MODULES) {
      expect(files).not.toContain(sibling)
    }
  })

  it('every pre-split sibling exclusion names a file that exists on disk', () => {
    for (const sibling of PRE_SPLIT_SIBLING_MODULES) {
      expect(existsSync(join(SHELL_SRC, sibling))).toBe(true)
    }
  })

  it('listTauriShellSourceFiles() contains no path the exclusion predicate rejects', () => {
    for (const f of listTauriShellSourceFiles()) {
      expect(isExcludedShellFile(f)).toBe(false)
    }
  })

  it('every `mod x;` declared in main.rs resolves to a listed file (or a pre-split sibling)', () => {
    const code = stripSourceComments(readTauriShellProductionFile('main.rs'))
    const listed = listTauriShellSourceFiles()
    const decl =
      /(?:#\[path\s*=\s*"([^"]+)"\]\s*)?^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/gm
    const unresolved: string[] = []
    let seen = 0
    for (const m of code.matchAll(decl)) {
      seen++
      const rel = m[1] ?? `${m[2]}.rs`
      if (PRE_SPLIT_SIBLING_MODULES.includes(rel)) continue
      if (GENERATED_MODULES.includes(rel)) continue
      if (!listed.includes(rel)) unresolved.push(`${m[2]} -> ${rel}`)
    }
    expect(seen).toBeGreaterThanOrEqual(PRE_SPLIT_SIBLING_MODULES.length)
    expect(unresolved).toEqual([])
  })

  it('no test or meta script reads main.rs directly (only the helper and two allowlisted files)', () => {
    const ALLOWED: Record<string, string> = {
      'src/backend/testUtils/tauriShellSource.ts': 'the helper itself',
      'src/backend/__tests__/tauriShellSource.test.ts':
        'this guard (names main.rs as the last listed file)',
      'src/backend/__tests__/longRunningChannels.test.ts':
        "reads main.rs's OWN test module (71-19 D-10/WR-03), not the combined source",
      'meta/captureShellScrollback.ts':
        'assertRepoRoot only checks main.rs EXISTS, it never reads it',
      'meta/__tests__/captureShellScrollback.test.ts':
        'an exists() mock for assertRepoRoot, not a read',
      'src/backend/__tests__/shellLogCategoryOnly.test.ts':
        "names main.rs only to assert shell_log_at's definition there is not counted as a call (87-61), never reads it",
      'meta/__tests__/gamelibSteamcmCli.test.ts':
        "reads the gamelib-steamcm-cli crate's own src/main.rs, not the Tauri shell's"
    }
    const offenders: string[] = []
    const visit = (dir: string): void => {
      for (const e of readdirSync(join(REPO_ROOT, dir), {
        withFileTypes: true
      })) {
        const rel = `${dir}/${e.name}`
        if (e.isDirectory()) {
          if (e.name !== 'node_modules') visit(rel)
        } else if (/\.(ts|tsx)$/.test(e.name) && !(rel in ALLOWED)) {
          const code = stripSourceComments(
            readFileSync(join(REPO_ROOT, rel), 'utf-8')
          )
          if (
            /(['"\x60])main\.rs\1/.test(code) ||
            /src-tauri\/src\/main\.rs['"\x60]/.test(code)
          ) {
            offenders.push(rel)
          }
        }
      }
    }
    visit('src')
    visit('meta')
    expect(offenders).toEqual([])
  })
})

describe('production-source reader (Phase 71 D-10)', () => {
  const rust = (...lines: string[]): string => lines.join('\n')

  test('a trailing test mod is cut', () => {
    const src = rust(
      'fn a() {}',
      '#[cfg(test)]',
      'mod tests {',
      '    fn t() {}',
      '}',
      ''
    )
    expect(stripRustTestModules(src)).toBe(rust('fn a() {}', ''))
  })

  test('a mid-file topic-named test mod is cut while the fn after it is kept', () => {
    const src = rust(
      'fn a() {}',
      '#[cfg(test)]',
      'mod shell_open_tests {',
      '    fn t() {}',
      '}',
      'fn after() {}',
      ''
    )
    const out = stripRustTestModules(src)
    expect(out).toContain('fn after() {}')
    expect(out).not.toContain('shell_open_tests')
    expect(listRustTestModuleBlocks(src).map((b) => b.name)).toEqual([
      'shell_open_tests'
    ])
  })

  test('commented, indented and non-mod cfg(test) lines are not cut', () => {
    const commented = rust('// #[cfg(test)]', '// mod tests {', 'fn a() {}')
    expect(stripRustTestModules(commented)).toBe(commented)
    const indented = rust(
      '    #[cfg(test)]',
      '    mod tests {',
      '    }',
      'fn a() {}'
    )
    expect(stripRustTestModules(indented)).toBe(indented)
    const onFn = rust('#[cfg(test)]', 'fn helper() {}', 'fn a() {}')
    expect(stripRustTestModules(onFn)).toBe(onFn)
  })

  test('a cfg(all(test, ..)) test mod is cut', () => {
    const src = rust(
      'fn a() {}',
      '#[cfg(all(test, target_os = "macos"))]',
      'mod terminate_reply_tests {',
      '    fn t() {}',
      '}',
      'fn after() {}',
      ''
    )
    expect(stripRustTestModules(src)).toBe(
      rust('fn a() {}', 'fn after() {}', '')
    )
    expect(listRustTestModuleBlocks(src).map((b) => b.name)).toEqual([
      'terminate_reply_tests'
    ])
  })

  test('stacked column-0 attributes: the cut starts at the first attribute of the run, any order', () => {
    const a = rust(
      'fn a() {}',
      '#[cfg(test)]',
      '#[cfg(windows)]',
      'mod w_tests {',
      '}',
      'fn b() {}',
      ''
    )
    expect(stripRustTestModules(a)).toBe(rust('fn a() {}', 'fn b() {}', ''))
    expect(listRustTestModuleBlocks(a)[0]?.startLine).toBe(1)
    const b = rust(
      'fn a() {}',
      '#[cfg(windows)]',
      '#[allow(dead_code)]',
      '#[cfg(test)]',
      'mod w_tests {',
      '}',
      'fn b() {}',
      ''
    )
    expect(stripRustTestModules(b)).toBe(rust('fn a() {}', 'fn b() {}', ''))
    expect(listRustTestModuleBlocks(b)[0]?.startLine).toBe(1)
  })

  test('a non-test cfg mod is kept', () => {
    const src = rust('#[cfg(windows)]', 'mod win {', '}', 'fn a() {}')
    expect(stripRustTestModules(src)).toBe(src)
  })

  test('ambiguous test cfg shapes throw (fail closed)', () => {
    for (const attr of [
      '#[cfg(any(test, feature = "x"))]',
      '#[cfg(not(test))]'
    ]) {
      const src = rust('fn a() {}', attr, 'mod m {', '}')
      expect(() => listRustTestModuleBlocks(src)).toThrow(/ambiguous test cfg/)
    }
    expect(classifyCfgTestAttr('#[cfg(all(unix, test))]')).toBe('test')
    expect(classifyCfgTestAttr('#[cfg(windows)]')).toBe('other')
  })

  test('readTopLevelFnBody returns the body for pub(crate) and plain fns', () => {
    const src = rust(
      'pub(crate) fn rpc_x(a: u8) {',
      '    one();',
      '    two();',
      '    three();',
      '}',
      'fn rpc_y() {',
      '    a();',
      '    b();',
      '    c();',
      '}'
    )
    expect(readTopLevelFnBody(src, 'rpc_x')).toContain('two();')
    expect(readHandlerBody(src, 'y')).toContain('b();')
  })

  test('readTopLevelFnBody throws on missing, duplicate and short bodies', () => {
    const dup = rust(
      'fn rpc_x() {',
      '    a();',
      '    b();',
      '    c();',
      '}',
      'fn rpc_x() {',
      '    a();',
      '    b();',
      '    c();',
      '}'
    )
    expect(() => readTopLevelFnBody(dup, 'rpc_x')).toThrow(/rpc_x/)
    expect(() => readTopLevelFnBody('fn other() {}', 'rpc_x')).toThrow(/rpc_x/)
    const short = rust('fn rpc_x() {', '    only();', '}')
    expect(() => readTopLevelFnBody(short, 'rpc_x')).toThrow(/rpc_x/)
    expect(readTopLevelFnBody(short, 'rpc_x', 1)).toContain('only();')
  })

  test('isExcludedShellFile is prefix-aware and parents sort before their directory', () => {
    expect(isExcludedShellFile('macos_epic_embed/surface.rs')).toBe(true)
    expect(isExcludedShellFile('macos_epic_embed.rs')).toBe(true)
    expect(isExcludedShellFile('login_window/sheet.rs')).toBe(false)
    expect(['login_window/a.rs', 'login_window.rs'].sort()).toEqual([
      'login_window.rs',
      'login_window/a.rs'
    ])
  })
})

// Wave-0 baseline: .planning/phases/71-rust-shell-module-decomposition/baselines/wave-0-start.
// Counts measured over the OLD slice (`readTauriShellSource()` cut at the first `mod tests {`) and
// over the new production reader on the unmoved tree: identical for every needle.
describe('D-10 production reader proof (Phase 71 wave 0)', () => {
  const SHELL_SRC = join(__dirname, '..', '..', '..', 'src-tauri', 'src')

  // Topic-named test mods living in the combined (non-main) files today. main.rs's own `mod tests`
  // is handled separately below.
  const EXPECTED_TEST_MOD_NAMES = [
    // 97.3-07 added `mod head_install_tests` to steambridge_dispatch.rs (the bridge head's shared graph and its install).
    'head_install_tests',
    'relay_allow_list_tests',
    // 96.2-10 added `mod session_tests` to steambridge_dispatch.rs (the production session ports' tests) and did not list it;
    // 96.2-11 found the gate red and adds it.
    'session_tests',
    'shell_open_tests',
    'terminate_reply_tests'
  ]

  test('per file: strip removes exactly the enumerated test-mod line ranges and nothing else', () => {
    const names: string[] = []
    const colocatedTestsModsPerFile: number[] = []
    for (const f of listTauriShellSourceFiles().filter(
      (p) => p !== 'main.rs'
    )) {
      // D-10 raw: targets Rust test text (the per-file strip proof must see the test modules)
      const src = readTauriShellFile(f)
      const blocks = listRustTestModuleBlocks(src)
      const lines = src.split('\n')
      const expected = lines
        .filter(
          (_, i) => !blocks.some((b) => i >= b.startLine && i <= b.endLine)
        )
        .join('\n')
      expect(stripRustTestModules(src)).toBe(expected)
      names.push(...blocks.map((b) => b.name))
      colocatedTestsModsPerFile.push(
        blocks.filter((b) => b.name === 'tests').length
      )
    }
    // Phase 71 wave 5 co-locates main.rs's tests into a trailing `mod tests` in the module they
    // test (D-08): any number of files may carry one, never two in the same file.
    expect(names.filter((n) => n !== 'tests').sort()).toEqual(
      EXPECTED_TEST_MOD_NAMES
    )
    expect(Math.max(...colocatedTestsModsPerFile)).toBeLessThanOrEqual(1)
  })

  test('terminate_reply_tests is cut from production text; the production fn survives (WR-02)', () => {
    expect(readTauriShellProductionSource()).not.toContain(
      'mod terminate_reply_tests'
    )
    expect(readTauriShellProductionSource()).not.toContain(
      'terminate_reply(false, false)'
    )
    // D-10 raw: targets Rust test text (proves the production fn survives the strip)
    const raw = readTauriShellFile('terminate_veto.rs')
    expect(
      listRustTestModuleBlocks(raw)
        .map((b) => b.name)
        .sort()
    ).toEqual(['terminate_reply_tests', 'tests'])
    expect(stripRustTestModules(raw)).toContain('fn terminate_reply(')
  })

  test('every test-cfg-gated column-0 mod in every shell file falls inside a cut block', () => {
    const files: string[] = listTauriShellSourceFiles().map((f) => f)
    const embedDir = join(SHELL_SRC, 'macos_epic_embed')
    for (const f of readdirSync(embedDir).sort())
      if (f.endsWith('.rs')) files.push(`macos_epic_embed/${f}`)
    files.push('macos_epic_embed.rs')
    let visited = 0
    for (const f of files) {
      // D-10 raw: targets Rust test text (cross-check scans for test-gated mods)
      const text = readFileSync(join(SHELL_SRC, f), 'utf-8')
      const lines = text.split('\n')
      const blocks = listRustTestModuleBlocks(text)
      lines.forEach((line, i) => {
        if (!/^mod [A-Za-z_][A-Za-z0-9_]* \{$/.test(line)) return
        let start = i
        while (start > 0 && (lines[start - 1] ?? '').startsWith('#[')) start--
        const gated = lines
          .slice(start, i)
          .some((l) => l.startsWith('#[cfg(') && /\btest\b/.test(l))
        if (!gated) return
        visited++
        expect({
          f,
          line: i,
          cut: blocks.some((b) => i >= b.startLine && i <= b.endLine)
        }).toEqual({ f, line: i, cut: true })
      })
    }
    expect(visited).toBeGreaterThanOrEqual(20)
  })

  test('main.rs: stripped text equals the old slice before `#[cfg(test)]` + its mod tests, modulo trailing newline', () => {
    // D-10 raw: targets Rust test text (main.rs strip proof must see its `mod tests`)
    const main = readTauriShellFile('main.rs')
    const oldSlice = main.slice(0, main.indexOf('#[cfg(test)]\nmod tests {'))
    expect(main).toContain('#[cfg(test)]\nmod tests {')
    expect(stripRustTestModules(main).trimEnd()).toBe(oldSlice.trimEnd())
  })

  test('pinned needle counts over the production source equal the wave-0 baseline', () => {
    const code = loadMainRsCode(readTauriShellProductionSource())
    const count = (re: RegExp): number => (code.match(re) ?? []).length
    expect(count(/fn login_chrome_css_script\(/g)).toBe(1)
    expect(count(/(?<!fn )login_chrome_css_script\(/g)).toBe(1)
    // The plan quoted 1; the whole-source count is 2 (the arm body, which the pin scopes to, has 1).
    expect(count(/(?<!fn )install_native_login_bar\(/g)).toBe(2)
    expect(count(/\.makeKeyAndOrderFront\(None\)/g)).toBe(0)
    expect(count(/(?<!fn )register_presented_login_sheet\(/g)).toBe(3)
    expect(count(/(?<!fn )request_login_sheet_cancel\(/g)).toBe(2)
  })

  test('readMacosEpicEmbedSource() is the parent plus its macos_epic_embed/ children in sorted order', () => {
    const rd = (f: string): string => readFileSync(join(SHELL_SRC, f), 'utf-8')
    expect(readMacosEpicEmbedSource()).toBe(
      [
        rd('macos_epic_embed.rs'),
        rd('macos_epic_embed/nav_delegate.rs'),
        rd('macos_epic_embed/surface.rs')
      ].join('\n')
    )
  })

  test('listTauriShellSourceFiles() never lists a macos_epic_embed/ path (D-11)', () => {
    expect(
      listTauriShellSourceFiles().filter((f) =>
        f.startsWith('macos_epic_embed/')
      )
    ).toEqual([])
  })
})

describe('no reader slices the combined shell source on mod tests (D-10)', () => {
  const REPO_ROOT = join(__dirname, '..', '..', '..')

  it('no test or meta script slices on `mod tests {` via indexOf/split', () => {
    const ALLOWED: Record<string, string> = {
      'src/backend/testUtils/tauriShellSource.ts':
        'the helper itself (documents the old idiom)',
      'src/backend/__tests__/tauriShellSource.test.ts':
        'this guard (its regex and fixtures name the idiom)'
    }
    const offenders: string[] = []
    const visit = (dir: string): void => {
      for (const e of readdirSync(join(REPO_ROOT, dir), {
        withFileTypes: true
      })) {
        const rel = `${dir}/${e.name}`
        if (e.isDirectory()) {
          if (e.name !== 'node_modules') visit(rel)
        } else if (/\.(ts|tsx)$/.test(e.name) && !(rel in ALLOWED)) {
          const code = stripSourceComments(
            readFileSync(join(REPO_ROOT, rel), 'utf-8')
          )
          if (
            /indexOf\((['"\x60])mod tests \{\1\)|split\((['"\x60])mod tests \{\2\)/.test(
              code
            )
          ) {
            offenders.push(rel)
          }
        }
      }
    }
    visit('src')
    visit('meta')
    expect(offenders).toEqual([])
  })
})

describe('raw shell-source readers are allow-listed (D-10, 71-19 WR-01)', () => {
  const REPO_ROOT = join(__dirname, '..', '..', '..')
  const DEFINITIONS = 'src/backend/testUtils/tauriShellSource.ts'

  /** Raw (unstripped) readTauriShellSource/readTauriShellFile calls, minus imports and wrapped ones. */
  const countRawShellReads = (code: string): number => {
    let n = 0
    for (const line of stripSourceComments(code).split('\n')) {
      if (/^\s*import\b/.test(line)) continue
      const re = /\breadTauriShellSource\(|\breadTauriShellFile\(/g
      for (const m of line.matchAll(re)) {
        const before = line.slice(0, m.index)
        if (/stripRustTestModules\(\s*$/.test(before)) continue
        n++
      }
    }
    return n
  }

  const RAW_SHELL_READ_ALLOWLIST: Record<
    string,
    { count: number; reason: string }
  > = {
    'src/backend/__tests__/tauriShellSource.test.ts': {
      count: 4,
      reason:
        'strip proofs and cutter cross-check must see the Rust test text they cut'
    },
    'src/backend/__tests__/sidecarShutdownFlagSource.test.ts': {
      count: 1,
      reason: 'the mutation self-test needs the raw file as a vacuity witness'
    },
    'src/backend/__tests__/loginChromeCssInjection.test.ts': {
      count: 1,
      reason: 'pins the survival of cargo test fns, which are test text'
    },
    'src/backend/__tests__/longRunningChannels.test.ts': {
      count: 1,
      reason: "reads main.rs's own test module"
    }
  }

  const scan = (): { counts: Record<string, number>; visited: number } => {
    const counts: Record<string, number> = {}
    let visited = 0
    const visit = (dir: string): void => {
      for (const e of readdirSync(join(REPO_ROOT, dir), {
        withFileTypes: true
      })) {
        const rel = `${dir}/${e.name}`
        if (e.isDirectory()) {
          if (e.name !== 'node_modules') visit(rel)
        } else if (/\.(c|m)?[jt]sx?$/.test(e.name) && rel !== DEFINITIONS) {
          visited++
          const n = countRawShellReads(
            readFileSync(join(REPO_ROOT, rel), 'utf-8')
          )
          if (n > 0) counts[rel] = n
        }
      }
    }
    visit('src')
    visit('meta')
    return { counts, visited }
  }

  test('the raw readers in src/ and meta/ equal the allow-list exactly', () => {
    const expected: Record<string, number> = {}
    for (const [k, v] of Object.entries(RAW_SHELL_READ_ALLOWLIST))
      expected[k] = v.count
    // A new raw reader sees Rust test text as production. Use readTauriShellProductionSource() /
    // readTauriShellProductionFile(), or add an entry to RAW_SHELL_READ_ALLOWLIST with a reason.
    expect(scan().counts).toEqual(expected)
  })

  test('the scanner is not vacuous', () => {
    const a = 'readTauri' + 'ShellSource()'
    const b = 'readTauri' + 'ShellFile'
    expect(countRawShellReads(`const x = ${a}`)).toBe(1)
    expect(countRawShellReads(`${b}('sidecar.rs')`)).toBe(1)
    expect(countRawShellReads(`stripRustTestModules(${b}('a.rs'))`)).toBe(0)
    expect(countRawShellReads("readTauriShellProductionFile('a.rs')")).toBe(0)
    expect(countRawShellReads(`// ${a}`)).toBe(0)
    expect(scan().visited).toBeGreaterThanOrEqual(100)
  })

  test('every allow-listed file exists and labels each raw site `D-10 raw`', () => {
    for (const [rel, { count }] of Object.entries(RAW_SHELL_READ_ALLOWLIST)) {
      const full = join(REPO_ROOT, rel)
      expect(existsSync(full)).toBe(true)
      const labels = readFileSync(full, 'utf-8').split('D-10 raw').length - 1
      expect({ rel, ok: labels >= count }).toEqual({ rel, ok: true })
    }
  })
})

// Phase 80 plan 21 (D-07, D-08): the poll lifecycle hooks and their order.
describe('Phase 80 plan 21: steampoll lifecycle wiring', () => {
  test('the polls apply their state events in process: no ack, outbox, retry loop or READY/EOF poll hook is left (Phase 89, D-08, T-89-22)', () => {
    const all = readTauriShellProductionSource()
    for (const gone of [
      'steamPollStateEvent',
      'STATE_EVENT_INVOKE_BOUND',
      'STATE_EVENT_MIN_WRITE_LEFT',
      'SIDECAR_READY',
      'mark_sidecar_ready',
      'run_outbox_retry_loop',
      'start_outbox_retry',
      'RETRY_STOP',
      'STEAMPOLL_SIDECAR',
      'set_steampoll_sidecar_state',
      'ack_from_invoke',
      'on_sidecar_ready_steampoll',
      'on_sidecar_eof_steampoll',
      'invoke_until',
      'AckReply',
      'ACK_TIMEOUT_MS'
    ]) {
      // `READY_SENTINEL` and `__GAMELIB_SIDECAR_READY__` are the sidecar's own line, not the old flag.
      const hits = all
        .split('\n')
        .filter(
          (l) => !/^\s*\/\//.test(l) && new RegExp(`\\b${gone}\\b`).test(l)
        )
      expect({ gone, hits }).toEqual({ gone, hits: [] })
    }
  })

  test('the polls get the library owner as their sink, and no owner means no poll facade (Phase 89, D-08, D-16, T-89-39)', () => {
    const code = loadMainRsCode(readTauriShellProductionSource())
    // One install site, over the owner the steamlib facade holds.
    expect(code.split('install_polls_over(').length - 1).toBe(2) // the fn and its one call
    expect(code).toContain(
      'install_polls_over(host, profile, steamlib_facade::current());'
    )
    // The facade install is only reached once an owner is in hand.
    const body = readTopLevelFnBody(code, 'install_polls_over', 4)
    const noOwner = body.indexOf('let Some(owner) = owner else')
    const install = body.indexOf('facade::install(')
    expect(noOwner).toBeGreaterThan(-1)
    expect(install).toBeGreaterThan(noOwner)
    expect(body).toContain('Arc::new(owner)')
  })

  test('handle_exit drains depot, steamcm, steampoll, steamlib and store before the children stage signals the sidecar (Phase 83, D-12; Phase 85 adds store; Phase 89 adds steamlib)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const depot = body.indexOf('"depot"')
    const steamcm = body.indexOf('"steamcm"')
    const steampoll = body.indexOf('"steampoll"')
    const steamlib = body.indexOf('"steamlib"')
    const store = body.indexOf('"store"')
    for (const at of [depot, steamcm, steampoll, steamlib, store])
      expect(at).toBeGreaterThan(-1)
    // Each named drain runs its own subsystem's exit call with the drain bound it is handed.
    const cancel = body.indexOf('cancel_all_and_wait(bound)')
    const cm = body.indexOf('steamcm_exit_shutdown(bound)')
    const poll = body.indexOf('steampoll_exit_shutdown(bound)')
    const libDrain = body.indexOf('steamlib_exit_flush(bound)')
    const storeDrain = body.indexOf('store_boot::drain(bound)')
    expect(cancel).toBeGreaterThan(depot)
    expect(cm).toBeGreaterThan(steamcm)
    expect(poll).toBeGreaterThan(steampoll)
    expect(libDrain).toBeGreaterThan(steamlib)
    expect(storeDrain).toBeGreaterThan(store)
    // The owner's last write overruns the drain only when it did not land inside the bound, and then
    // holds the drain open so the deadline line names `steamlib` (T-89-23); it takes the bound it is
    // handed and does not lean on the `store` drain that runs beside it.
    expect(body.slice(libDrain, body.indexOf('}),', libDrain))).toContain(
      'hold_exit_drain_open()'
    )
    // An in-flight store write that overruns the drain holds it open, like every other drain, so
    // the one deadline line names `store` (T-85-21).
    expect(body.slice(storeDrain, body.indexOf('}),', storeDrain))).toContain(
      'hold_exit_drain_open()'
    )
    // The children closure is declared after every drain, holds the one shutdown_child call
    // (and the ChildSet kill), and is the argument run_exit receives after the drains.
    const children = body.indexOf('let children = |grace')
    const sidecar = body.indexOf('shutdown_child(grace)')
    const helpers = body.indexOf('children::global().terminate_all(grace)')
    const run = body.search(
      /run_exit\(global\(\),\s*ExitBudget::DEFAULT,\s*drains,\s*children,\s*finish\s*\)/
    )
    expect(children).toBeGreaterThan(
      Math.max(cancel, cm, poll, libDrain, storeDrain)
    )
    expect(sidecar).toBeGreaterThan(children)
    expect(helpers).toBeGreaterThan(sidecar)
    expect(run).toBeGreaterThan(helpers)
    // The one deadline is the shared default budget, never a hand-rolled one.
    expect(body).toContain('ExitBudget::DEFAULT')
  })

  test('handle_exit drains gog-presence within the bound it is handed and holds the drain open on an overrun (Phase 92.1, D-17, T-92.1-27)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const gog = body.indexOf('"gog-presence"')
    expect(gog).toBeGreaterThan(-1)
    const drain = body.indexOf('gog_dispatch::presence_exit_drain(bound)')
    expect(drain).toBeGreaterThan(gog)
    // The drain takes the bound handed to it (one budget) and holds itself open when it overran, so the one
    // deadline line names `gog-presence`.
    expect(body.slice(drain, body.indexOf('}),', drain))).toContain(
      'hold_exit_drain_open()'
    )
    expect(drain).toBeLessThan(body.indexOf('let children = |grace'))
    // A drain of its own, not a wait added to the exit path or to another drain.
    expect(body.match(/"gog-presence"/g)).toHaveLength(1)
  })

  test('handle_exit marks the Steam services shutting down before the steamcm drain, adding no wait (Phase 90, D-19)', () => {
    const code = loadMainRsCode()
    const body = readTopLevelFnBody(code, 'handle_exit', 5)
    const mark = body.indexOf('steamsvc_mark_shutting_down()')
    const drains = body.indexOf('let drains')
    const steamcm = body.indexOf('"steamcm"')
    const cm = body.indexOf('steamcm_exit_shutdown(bound)')
    expect(mark).toBeGreaterThan(-1)
    // A flag set before any drain is built, so before the steamcm drain's closure and the call inside it.
    expect(mark).toBeLessThan(drains)
    expect(mark).toBeLessThan(steamcm)
    expect(mark).toBeLessThan(cm)
    // Exactly one call, no new drain named for it and no wait beside it.
    expect(body.match(/steamsvc_mark_shutting_down\(\)/g)).toHaveLength(1)
    expect(body).not.toContain('"steamsvc"')
    expect(body.slice(mark, drains)).not.toMatch(
      /sleep|recv_timeout|join\(|wait/
    )
  })

  test('handle_exit marks the download queue as quitting after the Steam services and before any drain, adding no wait (Phase 93, 93-17, D-02)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const steam = body.indexOf('steamsvc_mark_shutting_down()')
    const mark = body.indexOf('downloads_dispatch::mark_quitting()')
    const drains = body.indexOf('let drains')
    expect(steam).toBeGreaterThan(-1)
    expect(mark).toBeGreaterThan(steam)
    expect(drains).toBeGreaterThan(mark)
    expect(body.match(/downloads_dispatch::mark_quitting\(\)/g)).toHaveLength(1)
    expect(body.slice(steam, drains)).not.toMatch(
      /sleep|recv_timeout|join\(|wait/
    )
  })

  test('run_setup boots the download queue once, after the launch context and the runners it is built over (Phase 93, 93-17, D-10)', () => {
    const code = loadMainRsCode()
    const setup = readTopLevelFnBody(code, 'run_setup', 5)
    const install = setup.indexOf('downloads_dispatch::install(')
    expect(install).toBeGreaterThan(-1)
    expect(code.match(/downloads_dispatch::install\(/g)).toHaveLength(1)
    for (const earlier of [
      'launch_dispatch::install(',
      'legendary_dispatch::install(',
      'gog_dispatch::install(',
      'nile_dispatch::install(',
      'steaminstall_dispatch::install_steaminstall(',
      'steamlaunch_dispatch::install_steamlaunch('
    ]) {
      const at = setup.indexOf(earlier)
      expect(at).toBeGreaterThan(-1)
      expect(at).toBeLessThan(install)
    }
  })

  test('the sidecar EOF marks the download queue as quitting before any hook cancels a run (Phase 93, 93-17, D-02)', () => {
    const src = readTauriShellProductionFile('sidecar.rs')
    const mark = src.indexOf('downloads_dispatch::on_sidecar_eof();')
    expect(mark).toBeGreaterThan(-1)
    expect(mark).toBeLessThan(src.indexOf('on_sidecar_eof_cancel_jobs();'))
    expect(mark).toBeLessThan(src.indexOf('on_sidecar_eof_cancel_installs();'))
    expect(mark).toBeLessThan(
      src.indexOf('steamlaunch_dispatch::on_sidecar_eof_steamlaunch();')
    )
  })

  test('the sidecar EOF hook cancels every Steam install run beside the depot jobs (Phase 90.1, 90.1-19, D-19)', () => {
    const src = readTauriShellProductionFile('sidecar.rs')
    const jobs = src.indexOf('on_sidecar_eof_cancel_jobs();')
    const installs = src.indexOf('on_sidecar_eof_cancel_installs();')
    const teardown = src.indexOf('sidecar_eof_teardown(\n')
    expect(jobs).toBeGreaterThan(-1)
    // Right after the depot cancel and before the slow teardown, exactly once.
    expect(installs).toBeGreaterThan(jobs)
    expect(installs).toBeLessThan(teardown)
    expect(src.match(/on_sidecar_eof_cancel_installs\(\)/g)).toHaveLength(1)
    // The hook cancels the install runs and the cancellable ops, logs the count only and waits for nothing.
    const dispatch = readTauriShellProductionFile('steaminstall_dispatch.rs')
    const hook = readTopLevelFnBody(
      dispatch,
      'on_sidecar_eof_cancel_installs',
      3
    )
    const cancel = readTopLevelFnBody(dispatch, 'cancel_install_runs', 1)
    expect(hook).toContain('cancel_install_runs()')
    expect(cancel).toContain('gamelib_steaminstall::install::cancel_all()')
    expect(cancel).toContain('gamelib_steaminstall::ops::cancel_all_tracked()')
    for (const body of [hook, cancel]) {
      expect(body).not.toMatch(/sleep|recv_timeout|join\(|wait/)
    }
  })

  test('handle_exit cancels the Steam install runs inside the depot drain, before its wait, adding no drain and no wait (Phase 90.1, 90.1-19, D-19)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const depot = body.indexOf('"depot"')
    const runs = body.indexOf('cancel_install_runs()')
    const wait = body.indexOf('cancel_all_and_wait(bound)')
    const steamcm = body.indexOf('"steamcm"')
    expect(depot).toBeGreaterThan(-1)
    // Inside the depot drain's closure, before its one wait.
    expect(runs).toBeGreaterThan(depot)
    expect(runs).toBeLessThan(wait)
    expect(wait).toBeLessThan(steamcm)
    expect(body.match(/cancel_install_runs\(\)/g)).toHaveLength(1)
    // No drain of its own and no wait of its own between the drain's start and the depot wait.
    expect(body).not.toContain('"steaminstall"')
    expect(body.slice(depot, wait)).not.toMatch(
      /sleep|recv_timeout|join\(|wait/
    )
  })

  test('the sidecar EOF hook cancels the Steam launch session beside the install runs, waiting for nothing (Phase 90.2, 90.2-20, D-19)', () => {
    const src = readTauriShellProductionFile('sidecar.rs')
    const installs = src.indexOf('on_sidecar_eof_cancel_installs();')
    const launch = src.indexOf(
      'steamlaunch_dispatch::on_sidecar_eof_steamlaunch();'
    )
    const teardown = src.indexOf('sidecar_eof_teardown(\n')
    expect(launch).toBeGreaterThan(installs)
    expect(launch).toBeLessThan(teardown)
    expect(src.match(/on_sidecar_eof_steamlaunch\(\)/g)).toHaveLength(1)
    const dispatch = readTauriShellProductionFile('steamlaunch_dispatch.rs')
    const hook = readTopLevelFnBody(dispatch, 'on_sidecar_eof_steamlaunch', 3)
    expect(hook).toContain('registry().cancel_all()')
    expect(hook).not.toMatch(/sleep|recv_timeout|join\(|wait/)
  })

  test('handle_exit drains the Steam launch ops inside the bound it is handed and names them when they overrun (Phase 90.2, 90.2-20, D-19)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const drain = body.indexOf('"steamlaunch"')
    const call = body.indexOf('steamlaunch_exit_drain(bound)')
    const children = body.indexOf('let children = |grace')
    expect(drain).toBeGreaterThan(-1)
    expect(call).toBeGreaterThan(drain)
    expect(children).toBeGreaterThan(call)
    expect(body.slice(call, body.indexOf('}),', call))).toContain(
      'hold_exit_drain_open()'
    )
    // The boot pass is started only once the launch path installed, on a thread of its own.
    const code = loadMainRsCode()
    const install = code.indexOf('steamlaunch_dispatch::install_steamlaunch(')
    const boot = code.indexOf(
      'steamlaunch_dispatch::start_steamlaunch_boot_pass();'
    )
    expect(boot).toBeGreaterThan(install)
    expect(
      code.match(/steamlaunch_dispatch::start_steamlaunch_boot_pass\(\)/g)
    ).toHaveLength(1)
  })

  test('handle_exit drains the bridged sessions inside the bound it is handed, spawns only through the quit port, and names them when they overrun (Phase 96.2, 96.2-13, D-07; 96.4 D-964-07)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const drain = body.indexOf('"steambridge"')
    const call = body.indexOf('steambridge_exit_drain(bound)')
    const children = body.indexOf('let children = |grace')
    expect(drain).toBeGreaterThan(-1)
    expect(call).toBeGreaterThan(drain)
    expect(children).toBeGreaterThan(call)
    expect(body.match(/steambridge_exit_drain\(bound\)/g)).toHaveLength(1)
    // An overrun holds the drain open, so the deadline line names `steambridge`.
    expect(body.slice(call, body.indexOf('}),', call))).toContain(
      'hold_exit_drain_open()'
    )
    // The drain runs after the app-wide token is cancelled, so nothing in its own body may start anything: a `ProcSpec`
    // spawn would never run (RESEARCH Pitfall 1), and a wait of its own would spend the budget the other drains share.
    // The quit's `wineserver -k` is run by the session context's quit port, not by this body (D-964-07).
    const dispatch = readTauriShellProductionFile('steambridge_dispatch.rs')
    const exit = readTopLevelFnBody(dispatch, 'steambridge_exit_drain', 3)
    expect(exit).toContain('session::stop::exit_stop(')
    expect(exit).not.toMatch(
      /spawn|Command|sleep|recv_timeout|join\(|wait|engine|\bop\(|stop_session|ctx\.(bottle|helper)/
    )
    // The one place the quit spawns is that port, and only through the exit run: `ProcSpec` is refused once the token
    // is cancelled, and a bare child spawn would be neither registered nor bounded (T-96.4-46).
    const implStart = dispatch.indexOf(
      'impl gamelib_steambridge::session::ports::QuitWineserver for ShellQuitWineserver'
    )
    expect(implStart).toBeGreaterThan(-1)
    const implEnd = dispatch.indexOf('\n}\n', implStart)
    expect(implEnd).toBeGreaterThan(implStart)
    const port = dispatch.slice(implStart, implEnd)
    expect(port).toContain('run_exit_helpers(')
    expect(port).not.toMatch(
      /ProcSpec|spawn_helper\(|\.spawn\(\)|engine_dispatch/
    )
    expect(dispatch).toContain('.with_quit_wineserver(')
  })

  test('handle_exit ends the wineservers of bridge bottles whose wine work the quit cut short, in a drain of their own (Phase 97.3, gate G2)', () => {
    const body = readTopLevelFnBody(loadMainRsCode(), 'handle_exit', 5)
    const drain = body.indexOf('"bridge-wineserver"')
    const call = body.indexOf('bridge_wineserver_exit_drain(bound)')
    expect(drain).toBeGreaterThan(body.indexOf('steambridge_exit_drain(bound)'))
    expect(call).toBeGreaterThan(drain)
    expect(body.indexOf('let children = |grace')).toBeGreaterThan(call)
    expect(body.match(/bridge_wineserver_exit_drain\(bound\)/g)).toHaveLength(1)
    expect(body.slice(call, body.indexOf('}),', call))).toContain(
      'hold_exit_drain_open()'
    )
    // The drain's kill is the session sweep's port, so it spawns only through the exit run.
    const dispatch = readTauriShellProductionFile('steambridge_dispatch.rs')
    const work = readTopLevelFnBody(dispatch, 'end_cut_short_wineservers', 3)
    expect(work).toContain('ShellQuitWineserver.kill_all(')
    expect(work).not.toMatch(/ProcSpec|Command::|\.spawn\(\)/)
  })

  test('the sidecar EOF hook stops the bridge helpers only and never ends a running bridged session (Phase 96.2, 96.2-13, Q5)', () => {
    const src = readTauriShellProductionFile('sidecar.rs')
    expect(src.match(/on_sidecar_eof_stop_helpers\(\)/g)).toHaveLength(1)
    // A dead sidecar is no reason to end the player's game: no session stop, no exit stop, no record taken from EOF.
    expect(src).not.toMatch(
      /session_stop|stop_session|exit_stop|steambridge_exit_drain|registry\.take/
    )
    const dispatch = readTauriShellProductionFile('steambridge_dispatch.rs')
    const hook = readTopLevelFnBody(dispatch, 'on_sidecar_eof_stop_helpers', 3)
    expect(hook).toContain('helper::current()')
    expect(hook).toContain('registry.stop_all()')
    expect(hook).not.toMatch(
      /session|exit_stop|stop_session|sleep|recv_timeout|join\(|wait/
    )
    // The decision is written where it lives.
    expect(dispatch).toContain('Q5')
  })

  test('the sidecar EOF hook marks the Steam services shutting down before the steamcm close (Phase 90, D-19)', () => {
    const src = readTauriShellProductionFile('sidecar.rs')
    const teardown = src.indexOf('sidecar_eof_teardown(\n')
    const mark = src.indexOf('steamsvc_mark_shutting_down()', teardown)
    const drop = src.indexOf('on_sidecar_eof_drop_steamcm()', teardown)
    expect(teardown).toBeGreaterThan(-1)
    expect(mark).toBeGreaterThan(teardown)
    expect(drop).toBeGreaterThan(mark)
  })

  test('handle_exit finishes with reaper disarm, wake-lock release, socket removal, the two exit lines and the writer flush last (D-13 as amended, D-21)', () => {
    const code = loadMainRsCode()
    const body = readTopLevelFnBody(code, 'handle_exit', 5)
    const finish = body.indexOf('let finish = |ctx: &FinishContext|')
    const disarm = body.indexOf('reaper::disarm()')
    const wake = body.indexOf('wake_lock_release_all()')
    const socket = body.indexOf('remove_file(path)')
    const finished = body.search(
      /shell_log\(&format!\(\s*"exit finished in \{\} ms",\s*ctx\.elapsed\.as_millis\(\)/
    )
    const overrun = body.search(
      /shell_log\(&format!\(\s*"still running at exit deadline: \{\} \(\{\}\)"/
    )
    const flush = body.indexOf('gamelib_log::flush(ctx.remaining_now())')
    expect(finish).toBeGreaterThan(-1)
    expect(disarm).toBeGreaterThan(finish)
    expect(wake).toBeGreaterThan(disarm)
    expect(socket).toBeGreaterThan(wake)
    // Both lines are written inside finish, after the cleanup and before the flush.
    expect(finished).toBeGreaterThan(socket)
    expect(overrun).toBeGreaterThan(socket)
    expect(flush).toBeGreaterThan(Math.max(finished, overrun))
    // The flush is the last statement of the closure and the only flush in the function.
    expect(body.split('gamelib_log::flush(').length - 1).toBe(1)
    expect(body.slice(flush)).toMatch(
      /^gamelib_log::flush\(ctx\.remaining_now\(\)\);\s*\};\s*run_exit\(global\(\),\s*ExitBudget::DEFAULT,\s*drains,\s*children,\s*finish\);\s*$/
    )
    // The overrun line reads the context, not a report measured after run_exit returned.
    expect(body).toContain('ctx.still_running.join(", ")')
    // Nothing is logged after run_exit: the old post-run_exit lines are gone.
    expect(body.slice(body.indexOf('run_exit(global()'))).not.toContain(
      'shell_log('
    )
    // The old per-subsystem lines carried the same phrase and would muddy the overrun scoring.
    expect(code).not.toContain('jobs still running at exit deadline')
    expect(code).not.toContain('polls still running at exit deadline')
  })

  test('the Steam library owner is installed before the poll host, and READY resends its mirror (Phase 89, D-21)', () => {
    const code = loadMainRsCode(readTauriShellProductionSource())
    const owner = code.indexOf('install_steamlib_owner(app.handle());')
    const pollHost = code.indexOf('install_steampoll_host(app.handle());')
    const spawn = code.indexOf('spawn_sidecar_state(app, store_boot_env')
    expect(owner).toBeGreaterThan(-1)
    expect(pollHost).toBeGreaterThan(owner)
    expect(spawn).toBeGreaterThan(pollHost)
    // One call each: a second install site would be a second owner.
    expect(code.split('install_steamlib_owner(app.handle());').length - 1).toBe(
      1
    )
    // The READY branch resends one full frame; the poll hook it once stood beside is gone (89-14).
    expect(code).toContain('on_sidecar_ready_steamlib();')
    expect(code).not.toContain('on_sidecar_ready_steampoll();')
  })

  test('steampoll_boot runs after the host install and before spawn_sidecar_state', () => {
    const code = loadMainRsCode()
    const install = code.indexOf('install_steampoll_host(app.handle());')
    const boot = code.indexOf('steampoll_boot();')
    const spawn = code.indexOf('spawn_sidecar_state(app, store_boot_env')
    expect(install).toBeGreaterThan(-1)
    expect(boot).toBeGreaterThan(install)
    expect(boot).toBeLessThan(spawn)
  })
})

// Phase 85 plan 09 (FND-06, D-01, D-21): the store boot open, the GAMELIB_STORE_BOOT hand-off and
// the single-instance ordering that keeps a second GameLib from opening or migrating store files.
describe('Phase 85 plan 09: store boot wiring', () => {
  test('run_setup opens the stores before the sidecar is spawned, and only run_setup does', () => {
    const code = loadMainRsCode()
    const setup = readTopLevelFnBody(code, 'run_setup', 5)
    const open = setup.indexOf('store_boot::open_all(')
    const spawn = setup.indexOf('spawn_sidecar_state(app, store_boot_env')
    expect(open).toBeGreaterThan(-1)
    expect(spawn).toBeGreaterThan(open)
    // The host the boot opened is the host the native handlers write through.
    expect(setup).toContain('store_host: Arc::clone(store_boot::host())')
    // One call site in the whole shell: nothing else opens the profile's stores at boot.
    expect(
      loadMainRsCode(readTauriShellProductionSource()).split(
        'store_boot::open_all('
      ).length - 1
    ).toBe(1)
  })

  test('FND-06 second-instance edge: run_setup is reached only through .setup(, after the single-instance guard has decided', () => {
    const code = loadMainRsCode()
    expect(code.split('run_setup(').length - 1).toBe(2) // the fn and its one call
    const main = code.slice(code.indexOf('fn main('))
    const setupCall = main.indexOf('.setup(move |app| run_setup(')
    expect(setupCall).toBeGreaterThan(-1)
    // The guard that makes this process the primary (or hands off and exits) comes first, on
    // every platform.
    const unixGuard = main.indexOf('acquire_single_instance(')
    const windowsGuard = main.indexOf('acquire_single_instance_windows(')
    expect(unixGuard).toBeGreaterThan(-1)
    expect(windowsGuard).toBeGreaterThan(-1)
    expect(unixGuard).toBeLessThan(setupCall)
    expect(windowsGuard).toBeLessThan(setupCall)
  })

  test('both sidecar spawn paths set GAMELIB_STORE_BOOT, only when there is something to say', () => {
    const code = loadMainRsCode(readTauriShellProductionFile('sidecar.rs'))
    for (const fn of ['fn spawn_sidecar_dev(', 'fn spawn_sidecar_packaged(']) {
      const body = code.slice(code.indexOf(fn))
      const end = body.indexOf('\n}\n')
      const own = body.slice(0, end)
      expect(own).toMatch(
        /if let Some\(boot\) = store_boot_env \{\s*\w+\.env\("GAMELIB_STORE_BOOT", boot\);/
      )
    }
  })

  test("85-21 (D-03): no ownership file and no store mode reach the shell; every openable row is Rust's", () => {
    expect(
      existsSync(
        join(
          __dirname,
          '..',
          '..',
          'common',
          'types',
          'ipc',
          'storeOwnership.json'
        )
      )
    ).toBe(false)
    const boot = loadMainRsCode(readTauriShellProductionFile('store_boot.rs'))
    expect(boot).not.toContain('Ownership')
    expect(boot).not.toContain('StoreMode')
    expect(boot).toContain('row.family != Family::Excluded')
    const setup = readTopLevelFnBody(loadMainRsCode(), 'run_setup', 5)
    expect(setup).toContain(
      'store_dispatch::configure(std::path::PathBuf::from(&paths.user_data))'
    )
  })
})

describe('the tray recent-games feed is Rust-only (Phase 86 plan 09, D-08)', () => {
  // The sidecar reader thread used to sniff `recentGamesChanged` frames to rebuild the tray,
  // because the TS recent-games writer pushed them. That writer is deleted: recent games lives in
  // `gamelib-info` and Rust's `TrayRecentSink` feeds the tray, so the sniff is dead code.
  test('sidecar.rs no longer observes recentGamesChanged or rebuilds the tray from a sidecar frame', () => {
    const code = loadMainRsCode(readTauriShellProductionFile('sidecar.rs'))
    expect(code).not.toContain('RECENT_GAMES_CHANGED_CHANNEL')
    expect(code).not.toContain('recentGamesChanged')
    expect(code).not.toContain('update_tray_recent_games')
    expect(code).not.toContain('tray_recent_games_from_value')
    // The renderer relay of every frontend message is untouched.
    expect(code).toContain('FRONTEND_MESSAGE_EVENT')
  })

  test('the tray module no longer defines the sniffed channel constant', () => {
    const code = loadMainRsCode(readTauriShellProductionFile('tray/recent.rs'))
    expect(code).not.toContain('RECENT_GAMES_CHANGED_CHANNEL')
  })

  test("TrayRecentSink is the tray's only recent-games feed: it hops update_tray_recent_games onto the main thread", () => {
    const code = loadMainRsCode(
      readTauriShellProductionFile('info_dispatch.rs')
    )
    expect(code).toContain('struct TrayRecentSink')
    expect(code).toMatch(
      /run_on_main_thread\(move \|\| update_tray_recent_games\(/
    )
  })
})

describe('dialog_message: a custom-label box on macOS is an in-process NSAlert, never rfd (88-HUMAN-UAT item 2, R88F1)', () => {
  // rfd's parentless macOS message box is an out-of-process CFUserNotification. It binds Esc to a
  // button titled "Cancel" only, so a box with custom labels (the quit confirm's No/Yes) beeps on Esc
  // and stays open. 74-26 moved the THREE-button launch prompt to an in-process NSAlert with an Esc
  // monitor but gated that on the third label, which left the TWO-button quit confirm on rfd. This
  // pins the shape that closed it: rfd's custom-label constructors are reachable only off macOS, and
  // the macOS branch takes every label set, with no label-count condition. The live half (Esc closes
  // the real quit dialog, no beep) cannot run in CI; it is 88-HUMAN-UAT item 2.
  const MACOS = '#[cfg(target_os = "macos")]'
  const NOT_MACOS = '#[cfg(not(target_os = "macos"))]'

  /** What is wrong with a `rpc_dialog_message` body, as plain sentences; empty means the shape holds. */
  function customLabelBoxProblems(body: string): string[] {
    const problems: string[] = []
    const macos = body.indexOf(MACOS)
    const notMacos = body.indexOf(NOT_MACOS)
    if (macos < 0) problems.push('no macOS-gated branch')
    if (notMacos < 0) problems.push('no non-macOS-gated branch')
    if (macos < 0 || notMacos < 0) return problems
    // The macOS branch is the text from its gate to the non-macOS gate (it is written first).
    const macosBranch = body.slice(macos, notMacos)
    if (macos > notMacos)
      problems.push('the macOS branch is not written before the non-macOS one')
    if (!macosBranch.includes('show_button_alert_macos('))
      problems.push('the macOS branch does not show an in-process NSAlert')
    if (
      /\bif let Some\(|\bif labels\.len\(\)|\bmatch label2\b/.test(macosBranch)
    )
      problems.push(
        'the macOS branch is conditional on the label count, so one count falls through to rfd'
      )
    // rfd's custom-label constructors may only follow the non-macOS gate.
    const ctor = /MessageButtons::(?:OkCancelCustom|YesNoCancelCustom)/g
    for (const m of body.matchAll(ctor)) {
      if (m.index < notMacos)
        problems.push(
          `${m[0]} is reachable on macOS (before the non-macOS gate)`
        )
    }
    return problems
  }

  const realBody = (): string =>
    readTopLevelFnBody(
      loadMainRsCode(readTauriShellProductionFile('dialogs.rs')),
      'rpc_dialog_message',
      10
    )

  test('the shipped rpc_dialog_message sends every macOS custom-label box to the NSAlert', () => {
    expect(customLabelBoxProblems(realBody())).toEqual([])
  })

  test('the guard bites: the pre-fix shape (NSAlert only for three labels, rfd for two) is reported', () => {
    const preFix = [
      `    ${MACOS}`,
      '    if let Some(l2) = &label2 {',
      '        let labels = [label0.clone(), label1.clone(), l2.clone()];',
      '        show_three_button_alert_macos(mtm, &title, &message, level, &labels);',
      '        return Ok(Value::Null);',
      '    }',
      '    let buttons = match &label2 {',
      '        Some(l2) => rfd::MessageButtons::YesNoCancelCustom(a, b, l2.clone()),',
      '        None => rfd::MessageButtons::OkCancelCustom(a, b),',
      '    };',
      `    ${NOT_MACOS}`,
      '    let choice = { three_button_choice(&r, &l) };'
    ].join('\n')
    const problems = customLabelBoxProblems(preFix)
    expect(problems.length).toBeGreaterThan(0)
    expect(problems.join('\n')).toContain('conditional on the label count')
    expect(problems.join('\n')).toContain('reachable on macOS')
    expect(problems.join('\n')).toContain('does not show an in-process NSAlert')
  })

  test('the guard bites: a macOS branch that drops the NSAlert, or an rfd constructor before the gate, is reported', () => {
    const noAlert = [
      `    ${MACOS}`,
      '    let choice = { 0u8 };',
      `    ${NOT_MACOS}`,
      '    let choice = { rfd::MessageButtons::OkCancelCustom(a, b) };'
    ].join('\n')
    expect(customLabelBoxProblems(noAlert)).toContain(
      'the macOS branch does not show an in-process NSAlert'
    )
    const rfdFirst = [
      '    let b = rfd::MessageButtons::OkCancelCustom(a, b);',
      `    ${MACOS}`,
      '    let choice = { show_button_alert_macos(mtm, &t, &m, l, &labels) };',
      `    ${NOT_MACOS}`,
      '    let choice = { 0u8 };'
    ].join('\n')
    expect(customLabelBoxProblems(rfdFirst).join('\n')).toContain(
      'reachable on macOS'
    )
  })
})
