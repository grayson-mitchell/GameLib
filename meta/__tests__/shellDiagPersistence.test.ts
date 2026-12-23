/**
 * Quick task `260907-j8n`: the shell's diagnostics go through `shell_log()`, which adds the
 * `[shell]` prefix itself, so no call may pass a literal that already starts with it.
 *
 * This file also pinned the four RPC transport-failure diagnostics of the sidecar pipe (the
 * late-response lines and `invoke_abandoned_message`) and their non-collision with the scrollback
 * capture harness. Phase 98.5 deleted the pipe, so those pins went with it.
 *
 * COMMENT-STRIPPED, so a doc comment quoting the doubled form cannot convict.
 */
import { readTauriShellProductionSource } from '../testUtils/tauriShellSource'
import { stripSourceComments } from '../../src/common/testUtils/stripSourceComments'

describe('double-prefix guard: no shell_log call anywhere in the shell passes a literal beginning with [shell] ', () => {
  const DOUBLE_PREFIX_RE = /shell_log\(\s*(?:&format!\(\s*)?"\[shell\]/

  test('the guard passes against the real shell source', () => {
    const code = stripSourceComments(readTauriShellProductionSource())

    // Non-vacuity: there are shell_log calls to judge.
    expect(code).toMatch(/shell_log\(/)
    expect(code).not.toMatch(DOUBLE_PREFIX_RE)
  })

  test('the guard is non-vacuous: a synthetic positive control DOES match', () => {
    // A guard whose vocabulary is wrong convicts nothing and reports green forever — measure the
    // vocabulary first, against a case it must catch.
    expect('shell_log(&format!("[shell] doubled"))').toMatch(DOUBLE_PREFIX_RE)
  })
})
