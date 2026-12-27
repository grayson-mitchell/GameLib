/**
 * Quick task 260902-8wc. Pins the three fixes that close the residue of the folded todo
 * `2026-08-24-opendialog-is-missing-from-long-running-channels-...`:
 *
 *  1. `dialogs.rs`'s `rpc_dialog_open` (its rustInvoke arm retired in 98-13; the native router still calls it) honours the caller's `title` / `defaultPath` / `filters`
 *     rather than reading `properties` and discarding the rest.
 *  2. (retired 98.5-11, 2026-12-22: `sidecarRpc.ts` and its unbounded-channel list are deleted with the sidecar.)
 *  3. No frontend file calls `window.api.openDialog` directly — every call site goes through
 *     the total `useOpenDialog` hook, so a rejected picker can never be an unhandled rejection.
 *
 * G-100-20 (plan 100-17) adds a fourth: `rpc_dialog_open` parents its picker to the main window,
 * brought back if hidden or minimised, and logs when it is presented and how it returned.
 *
 * Item 1 of that todo (`openDialog` on `LONG_RUNNING_CHANNELS`) is NOT pinned here — it shipped
 * in Phase 35 plan 07 and is already covered by `longRunningChannels.test.ts`.
 *
 * Every source-shape assertion below carries a SELF-TEST that feeds the matcher the pre-fix text
 * and requires it to fail. A gate whose vocabulary was never measured against a known-bad input
 * is not evidence, and this repo has repeatedly shipped ones that convict correct code or
 * acquit broken code.
 */
import {
  readHandlerBody,
  readTauriShellProductionSource,
  readTopLevelFnBody
} from '../testUtils/tauriShellSource'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { stripSourceComments } from '../../src/common/testUtils/stripSourceComments'

const REPO_ROOT = join(__dirname, '..', '..')
const FRONTEND_ROOT = join(REPO_ROOT, 'src', 'frontend')

/**
 * Returns the body of the `rpc_<channel>` handler. 98-13: the `dialog_open` and `dialog_save` rustInvoke channels are retired, so
 * the dispatcher has no arm for either and the router line is not checked; `dialog_open`'s handler stays because the app-shell
 * native router calls it in process. `readHandlerBody` throws on a missing, duplicated or empty handler, so this cannot pass on an
 * empty body.
 */
function extractHandler(source: string, channel: string): string {
  return readHandlerBody(source, channel)
}

describe('the dialog_open handler forwards the caller options (quick task 260902-8wc; 98-13: in process only)', () => {
  const arm = extractHandler(
    stripSourceComments(readTauriShellProductionSource()),
    'dialog_open'
  )

  test('reads the `title` key and applies it via set_title', () => {
    expect(arm).toContain('options.title')
    expect(arm).toContain('set_title')
  })

  test('reads the `defaultPath` key and applies it via set_directory', () => {
    expect(arm).toContain('options.default_path')
    expect(arm).toContain('set_directory')
  })

  test('reads the `filters` key and applies them via add_filter', () => {
    expect(arm).toContain('options.filters')
    expect(arm).toContain('add_filter')
  })

  test('still honours `properties` — the pre-existing WR-01 behaviour is not regressed', () => {
    expect(arm).toContain('options')
    expect(arm).toContain('.properties')
    expect(arm).toContain('openDirectory')
    expect(arm).toContain('openFile')
  })

  // Phase 67 (D-13): the wire keys are read by the generated `DialogOpenArgs`, so the key names
  // live there (serde renames) and the arm must go through it.
  test('the arm reads its options through DialogOpenArgs (inprocess_args.rs since 98-13), whose wire keys are title/defaultPath/properties/filters', () => {
    expect(arm).toContain('DialogOpenArgs::from_args(args)')
    const contract = readFileSync(
      join(REPO_ROOT, 'src-tauri', 'src', 'inprocess_args.rs'),
      'utf-8'
    )
    const struct = contract.slice(
      contract.indexOf('pub(crate) struct DialogOpenArgs {'),
      contract.indexOf('impl DialogOpenArgs')
    )
    expect(struct).toContain('#[serde(rename = "defaultPath")]')
    for (const field of ['title', 'properties', 'filters']) {
      expect(struct).toContain(`pub(crate) ${field}:`)
    }
  })

  // The extractor must read the WHOLE arm. `defaultPath` handling sits inside a nested
  // `if let` + `if`/`else`, so a brace-naive extractor would stop short and these assertions
  // would fail for the wrong reason -- or, worse, a future regression inside a nested block
  // would go unseen.
  test('the extractor reads past nested blocks, not just to the first inner brace', () => {
    expect(arm).toContain('blocking_pick_folder')
    expect(arm).toContain('blocking_pick_file')
  })

  // SELF-TEST: the exact pre-fix arm body. Every assertion above must fail against it,
  // otherwise this gate would pass on the very code it exists to outlaw.
  const PRE_FIX_ARM = [
    '            let wants_file = args',
    '                .first()',
    '                .and_then(|v| v.get("properties"))',
    '                .and_then(|v| v.as_array())',
    '                .map(|props| {',
    '                    let has_dir = props.iter().any(|p| p.as_str() == Some("openDirectory"));',
    '                    let has_file = props.iter().any(|p| p.as_str() == Some("openFile"));',
    '                    has_file && !has_dir',
    '                })',
    '                .unwrap_or(false);',
    '            let picked = if wants_file {',
    '                app.dialog().file().blocking_pick_file()',
    '            } else {',
    '                app.dialog().file().blocking_pick_folder()',
    '            };',
    '            match picked {',
    '                Some(path) => Ok(Value::String(path.to_string())),',
    '                None => Ok(Value::Null),',
    '            }'
  ].join('\n')

  test('self-test: the pre-fix arm satisfies NONE of the three option assertions', () => {
    expect(PRE_FIX_ARM).not.toContain('options.title')
    expect(PRE_FIX_ARM).not.toContain('set_title')
    expect(PRE_FIX_ARM).not.toContain('options.default_path')
    expect(PRE_FIX_ARM).not.toContain('set_directory')
    expect(PRE_FIX_ARM).not.toContain('options.filters')
    expect(PRE_FIX_ARM).not.toContain('add_filter')
  })

  test('self-test: the pre-fix arm DOES satisfy the properties assertion, so the gate discriminates rather than rejecting everything', () => {
    expect(PRE_FIX_ARM).toContain('"properties"')
    expect(PRE_FIX_ARM).toContain('openDirectory')
  })

  // `buttonLabel` is deliberately NOT forwarded: tauri-plugin-dialog 2.7.2's FileDialogBuilder
  // has no confirm-button-label setter. Pinning its ABSENCE would be pinning a limitation of a
  // third-party crate, which is not this gate's business -- but the arm must keep SAYING why,
  // so the next reader does not re-derive it or "fix" it with a method that does not exist.
  test('the arm documents why buttonLabel is not forwarded', () => {
    const raw = readTauriShellProductionSource()
    expect(raw).toContain('buttonLabel')
    expect(raw).toMatch(/tauri-plugin-dialog 2\.7\.2/)
  })
})

describe('dialog_open parents the picker to the main window (G-100-20)', () => {
  const source = stripSourceComments(readTauriShellProductionSource())
  // Read inside each test: a missing helper then fails these tests, not the whole file.
  const handler = () => extractHandler(source, 'dialog_open')
  const helper = () => readTopLevelFnBody(source, 'parent_to_main_window')

  /** True when `first` and `then` are both present and `first` comes first. */
  const inOrder = (body: string, first: string, then: string) => {
    const a = body.indexOf(first)
    const b = body.indexOf(then)
    return a >= 0 && b >= 0 && a < b
  }
  const parentsBeforePick = (body: string) =>
    inOrder(body, 'parent_to_main_window(', 'blocking_pick_')
  const logsBothOutcomes = (body: string) =>
    inOrder(
      body,
      'blocking_pick_',
      'shell_log("dialog_open: picker returned a path")'
    ) &&
    inOrder(
      body,
      'blocking_pick_',
      'shell_log("dialog_open: picker cancelled")'
    )

  test('the handler parents the picker before it blocks on the pick', () => {
    expect(parentsBeforePick(handler())).toBe(true)
  })

  test('the parent is the main window, looked up by label', () => {
    expect(helper()).toContain('get_window(MAIN_WINDOW_LABEL)')
    expect(helper()).toContain('.set_parent(&window)')
  })

  // tauri 2.11.5 answers None from `get_webview_window` while the window holds a second webview
  // (the store embed), which would leave the picker parentless again.
  test('the lookup still finds a main window that holds a child webview', () => {
    expect(helper()).not.toContain('get_webview_window')
  })

  test('a minimised or hidden main window is brought back before it is used as the parent', () => {
    const body = helper()
    expect(inOrder(body, 'is_minimized()', 'unminimize()')).toBe(true)
    expect(inOrder(body, 'is_visible()', 'show()')).toBe(true)
    expect(inOrder(body, 'show()', 'set_focus()')).toBe(true)
    expect(inOrder(body, 'set_focus()', '.set_parent(')).toBe(true)
  })

  // Whole literals, so no line can carry the picked path (T-100-45).
  test('gamelib.log hears when the picker is presented and how it returned', () => {
    expect(helper()).toContain(
      'shell_log("dialog_open: presenting the picker on the main window")'
    )
    expect(helper()).toContain(
      'shell_log("WARN: dialog_open: no main window, presenting the picker without a parent")'
    )
    expect(logsBothOutcomes(handler())).toBe(true)
  })

  // SELF-TEST: rpc_dialog_open's body as it stood before the fix, comment-stripped.
  const PRE_FIX_PARENTLESS_ARM = [
    '    let mut builder = app.dialog().file();',
    '    if let Some(title) = options.title.as_deref().filter(|s| !s.is_empty()) {',
    '        builder = builder.set_title(title);',
    '    }',
    '    let picked = if wants_file {',
    '        builder.blocking_pick_file()',
    '    } else {',
    '        builder.blocking_pick_folder()',
    '    };',
    '    match picked {',
    '        Some(path) => Ok(Value::String(path.to_string())),',
    '        None => Ok(Value::Null),',
    '    }'
  ].join('\n')

  test('self-test: the pre-fix arm has no parent and no log lines', () => {
    expect(PRE_FIX_PARENTLESS_ARM).toContain('blocking_pick_folder')
    expect(parentsBeforePick(PRE_FIX_PARENTLESS_ARM)).toBe(false)
    expect(logsBothOutcomes(PRE_FIX_PARENTLESS_ARM)).toBe(false)
    expect(PRE_FIX_PARENTLESS_ARM).not.toContain('.set_parent(')
  })

  test('self-test: a parent set after the pick does not count', () => {
    const late =
      'builder.blocking_pick_folder();\nparent_to_main_window(b, app);'
    expect(parentsBeforePick(late)).toBe(false)
  })
})

describe('every frontend openDialog call site goes through the total useOpenDialog hook', () => {
  const HOOK_RELATIVE = join('hooks', 'useOpenDialog.ts')

  function collectSourceFiles(dir: string, acc: string[] = []): string[] {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry)
      if (statSync(full).isDirectory()) {
        if (entry === '__tests__' || entry === 'node_modules') continue
        collectSourceFiles(full, acc)
      } else if (/\.tsx?$/.test(entry) && !/\.test\.tsx?$/.test(entry)) {
        acc.push(full)
      }
    }
    return acc
  }

  // Enumerated by scanning the tree, never from a hardcoded list: a NEW unguarded call site is
  // precisely the regression this gate exists to catch, and a fixed list would be blind to it.
  const files = collectSourceFiles(FRONTEND_ROOT)

  test('the scan actually found the frontend tree (guards against a silently empty census)', () => {
    expect(files.length).toBeGreaterThan(100)
    expect(files.some((f) => f.endsWith(HOOK_RELATIVE))).toBe(true)
  })

  test('no frontend file outside the hook calls window.api.openDialog directly', () => {
    const offenders = files
      .filter((file) => !file.endsWith(HOOK_RELATIVE))
      .filter((file) =>
        stripSourceComments(readFileSync(file, 'utf-8')).includes(
          'window.api.openDialog'
        )
      )
      .map((file) => file.slice(REPO_ROOT.length + 1))

    expect(offenders).toEqual([])
  })

  test('every file that calls openDialog(...) imports the hook', () => {
    const unguarded = files
      .filter((file) => !file.endsWith(HOOK_RELATIVE))
      .filter((file) => {
        const code = stripSourceComments(readFileSync(file, 'utf-8'))
        return /\bopenDialog\(/.test(code) && !code.includes('useOpenDialog')
      })
      .map((file) => file.slice(REPO_ROOT.length + 1))

    expect(unguarded).toEqual([])
  })

  test('the census is non-vacuous: the known call sites are actually seen', () => {
    const callers = files
      .filter((file) => !file.endsWith(HOOK_RELATIVE))
      .filter((file) =>
        /\bopenDialog\(/.test(stripSourceComments(readFileSync(file, 'utf-8')))
      )
      .map((file) => file.slice(REPO_ROOT.length + 1))

    // Five files, seven calls: useInstallLocationActions (moveInstall +
    // changeInstallPath) and SideloadDialog (local image + run-exe) carry two
    // each, the other three one apiece.
    expect(callers).toHaveLength(5)
    expect(callers).toEqual(
      expect.arrayContaining([
        join(
          'src',
          'frontend',
          'components',
          'UI',
          'PathSelectionBox',
          'index.tsx'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Game',
          'GamePage',
          'actions',
          'useInstallLocationActions.ts'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Settings',
          'components',
          'CustomWineProton.tsx'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Settings',
          'components',
          'Tools',
          'index.tsx'
        ),
        join(
          'src',
          'frontend',
          'screens',
          'Library',
          'components',
          'InstallModal',
          'SideloadDialog',
          'index.tsx'
        )
      ])
    )
  })

  test('the hook is total: it catches, logs, surfaces a dialog, and resolves false', () => {
    const hook = readFileSync(join(FRONTEND_ROOT, HOOK_RELATIVE), 'utf-8')
    const code = stripSourceComments(hook)
    expect(code).toContain('catch')
    expect(code).toContain('window.api.logError')
    expect(code).toContain('showDialogModal')
    expect(code).toContain('return false')
    // It must not re-throw: a rethrow would reinstate the unhandled rejection this whole
    // change exists to remove, while leaving every assertion above green.
    expect(code).not.toMatch(/\bthrow\b/)
  })
})
