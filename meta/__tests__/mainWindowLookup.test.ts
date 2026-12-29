/**
 * `get_webview_window(label)` answers `None` as soon as the window holds a webview with another label (tauri 2.11.5,
 * `Window::is_webview_window`), and the store embed is such a webview: it stays in the main window once a store page has been
 * opened. A main-window lookup made after boot must be `get_window(MAIN_WINDOW_LABEL)`, or `get_webview(MAIN_WINDOW_LABEL)`
 * for the page itself.
 */
import {
  listTauriShellSourceFiles,
  readTauriShellProductionFile
} from '../testUtils/tauriShellSource'
import { stripSourceComments } from '../../src/common/testUtils/stripSourceComments'

/** They run inside `.setup()`, before a store page can be opened. */
const BOOT_FUNCTIONS = [
  'apply_start_in_tray',
  'attach_main_window_close_handler',
  'attach_main_window_focus_refresh',
  'hide_for_no_gui_or_open_devtools'
]

/** The function around each main-window lookup that the store embed breaks. */
function brittleLookups(source: string): string[] {
  const code = stripSourceComments(source)
  const lookup =
    /get_webview_window\(\s*(?:crate::)?MAIN_WINDOW_LABEL\s*,?\s*\)/g
  return Array.from(code.matchAll(lookup), (found) => {
    const before = code.slice(0, found.index)
    const functions = Array.from(before.matchAll(/\bfn (\w+)/g))
    return functions.at(-1)?.[1] ?? '(no function)'
  })
}

const lookupsInShell = () =>
  listTauriShellSourceFiles().flatMap((file) =>
    brittleLookups(readTauriShellProductionFile(file))
  )

describe('main-window lookups', () => {
  test('only boot code uses the lookup that a store page breaks', () => {
    const atRunTime = lookupsInShell().filter(
      (name) => !BOOT_FUNCTIONS.includes(name)
    )

    expect(atRunTime).toEqual([])
  })

  test('every boot function in the list still has one', () => {
    expect(new Set(lookupsInShell())).toEqual(new Set(BOOT_FUNCTIONS))
  })

  test('SELF-TEST: a run-time lookup is found, also when it is wrapped', () => {
    const source = [
      'fn raise(app: &AppHandle) {',
      '    // app.get_webview_window(MAIN_WINDOW_LABEL)',
      '    let a = app.get_window(MAIN_WINDOW_LABEL);',
      '    let b = app',
      '        .get_webview_window(',
      '            MAIN_WINDOW_LABEL,',
      '        );',
      '}'
    ].join('\n')

    expect(brittleLookups(source)).toEqual(['raise'])
  })
})
