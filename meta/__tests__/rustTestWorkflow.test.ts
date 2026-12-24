/**
 * Text gate: CI tests the whole Cargo workspace with one command, so a new crate cannot be forgotten.
 * Default workspace members hide the other crates from a bare `cargo test`, so the `--workspace` test
 * step and the `--workspace` clippy run are load-bearing. The clippy toolchain and ratchet steps are
 * unconditional on the macOS and Windows legs (per-platform baseline); the Linux leg (Phase 72
 * D-14) skips them via exactly `if: runner.os != 'Linux'`, since no Linux baseline exists.
 */

import { readFileSync } from 'fs'
import { join } from 'path'

const workflow = readFileSync(
  join(__dirname, '..', '..', '.github', 'workflows', 'rust-test.yml'),
  'utf-8'
)

const WORKSPACE_RUN = 'run: cargo test --workspace --no-fail-fast'
// The whole run line, with no folded continuation line under it: any further flag or filter
// (`--exclude`, `--lib`, `--bin`, `-- --skip`) narrows what the step tests.
const WORKSPACE_RUN_LINE =
  /^ {8}run: cargo test --workspace --no-fail-fast\r?$(?!\n {9,}\S)/m
// Phase 82 D-18: the safety crates run as their own step BEFORE the workspace step.
const SAFETY_TEST_RUN = 'run: cargo test -p gamelib-safety -p gamelib-testutil'
// Phase 83 D-13: the process-lifetime harness runs as its own step, before the workspace step.
const PROC_TEST_RUN = 'run: cargo test -p gamelib-proc'

function steps(text: string): string[] {
  return text.split(/^ {6}- /m)
}

// Phase 99 (99-14): a red step skips every later step that has no `if:`, so each test step carries exactly
// `!cancelled()`. That guard is required, and any other or further `if:` fails.
const NOT_CANCELLED = /^\s*if: \$\{\{ !cancelled\(\) \}\}\s*$/m

function runsAfterARedStep(block: string): boolean {
  return (
    NOT_CANCELLED.test(block) &&
    !/^\s*if:/m.test(block.replace(NOT_CANCELLED, ''))
  )
}

function workspaceStep(text: string): string {
  return steps(text).find((s) => s.includes(WORKSPACE_RUN)) ?? ''
}

// The rule: the workspace step runs exactly `cargo test --workspace --no-fail-fast`, so every member
// is tested by construction, and no `if:` but the not-cancelled guard can switch it off.
function hasWorkspaceTestStep(text: string): boolean {
  const block = workspaceStep(text)
  return (
    block.includes('working-directory: src-tauri') &&
    WORKSPACE_RUN_LINE.test(block) &&
    runsAfterARedStep(block)
  )
}

function hasSafetyCrateStep(text: string): boolean {
  const block = steps(text).find((s) => s.includes(SAFETY_TEST_RUN))
  if (!block) return false
  return (
    block.includes('working-directory: src-tauri') && runsAfterARedStep(block)
  )
}

function safetyStepComesFirst(text: string): boolean {
  const all = steps(text)
  const safety = all.findIndex((s) => s.includes(SAFETY_TEST_RUN))
  const workspaceAt = all.findIndex((s) => s.includes(WORKSPACE_RUN))
  return safety !== -1 && workspaceAt !== -1 && safety < workspaceAt
}

function hasProcCrateStep(text: string): boolean {
  const block = steps(text).find((s) => s.includes(PROC_TEST_RUN))
  if (!block) return false
  return (
    block.includes('working-directory: src-tauri') && runsAfterARedStep(block)
  )
}

function procStepComesBeforeWorkspace(text: string): boolean {
  const all = steps(text)
  const proc = all.findIndex((s) => s.includes(PROC_TEST_RUN))
  const workspaceAt = all.findIndex((s) => s.includes(WORKSPACE_RUN))
  return proc !== -1 && workspaceAt !== -1 && proc < workspaceAt
}

function hasUngatedClippy(text: string): boolean {
  const ratchet = steps(text).find((s) =>
    s.includes('node ../meta/clippyRatchet.cjs')
  )
  const toolchain = steps(text).find((s) => s.includes('toolchain: 1.99.1'))
  if (!ratchet || !toolchain) return false
  // Phase 72 Plan 01 (D-14): the Linux leg is compile+test only -- clippyRatchet.cjs holds no
  // Linux baseline -- so exactly this one guard is allowed. Any other `if:` still fails.
  // Phase 91.2 D-50: the same guard may be prefixed `!cancelled() &&` (91.2 WR-32: `always()` also ran on a cancelled run), so a red test step
  // does not skip the ratchet. `!cancelled()` alone (no OS guard) still fails: Linux has no baseline.
  const strip = (s: string) => s.replace(LINUX_SKIP, '')
  return !/^\s*if:/m.test(strip(ratchet)) && !/^\s*if:/m.test(strip(toolchain))
}

const LINUX_SKIP =
  /^\s*if: (?:runner\.os != 'Linux'|\$\{\{ !cancelled\(\) && runner\.os != 'Linux' \}\})\s*$/m

function hasWorkspaceClippy(text: string): boolean {
  return text.includes('clippy --workspace --all-targets')
}

describe('rust-test.yml tests the whole workspace', () => {
  test('is the Rust test workflow', () => {
    expect(workflow).toContain('name: Rust test')
  })

  test('has an always-run cargo test --workspace step in src-tauri', () => {
    expect(hasWorkspaceTestStep(workflow)).toBe(true)
  })

  test('has an always-run gamelib-safety/gamelib-testutil step in src-tauri (Phase 82 D-18)', () => {
    expect(hasSafetyCrateStep(workflow)).toBe(true)
  })

  test('the safety step runs before the workspace step so a red crate cannot mask it', () => {
    expect(safetyStepComesFirst(workflow)).toBe(true)
  })

  test('has an always-run gamelib-proc step in src-tauri (Phase 83 D-13)', () => {
    expect(hasProcCrateStep(workflow)).toBe(true)
  })

  test('the gamelib-proc step runs before the workspace step so a red crate cannot mask it', () => {
    expect(procStepComesBeforeWorkspace(workflow)).toBe(true)
  })

  test('clippy ratchet lints the whole workspace', () => {
    expect(hasWorkspaceClippy(workflow)).toBe(true)
  })

  test('clippy toolchain and ratchet run on every matrix leg (no if:)', () => {
    expect(hasUngatedClippy(workflow)).toBe(true)
  })

  test('does not exclude the shell crate from the workspace step', () => {
    expect(workspaceStep(workflow)).not.toBe('')
    expect(workspaceStep(workflow)).not.toContain('--exclude gamelib-shell')
  })

  // IN-05: a hung test must not hold a runner for the 6 h platform default. 92-36 (762b7bc14f) raised
  // the job from 45 to 90 after the Windows multi-crate step outlived 45 minutes (a killed job uploads
  // no log); the test step carries its own 60-minute limit so a hang fails that step with its
  // log kept.
  test('the cargo-test job itself carries timeout-minutes: 90', () => {
    const job = workflow.match(/^ {2}cargo-test:\r?\n((?: {4}.*\r?\n|\r?\n)+)/m)
    expect(job).not.toBeNull()
    const header = (job?.[1] ?? '').split(/^ {4}steps:/m)[0] ?? ''
    expect(header).toMatch(/^ {4}timeout-minutes: 90\s*$/m)
  })

  test('the workspace cargo test step carries timeout-minutes: 60 (92-36)', () => {
    expect(workspaceStep(workflow)).toMatch(/^ {8}timeout-minutes: 60\s*$/m)
  })
})

describe('anti-vacuity: the predicates reject mutated workflows', () => {
  test.each([
    ['is gone', 'run: true'],
    ['lost --workspace', 'run: cargo test --no-fail-fast'],
    ['excludes the shell crate', `${WORKSPACE_RUN} --exclude gamelib-shell`],
    ['selects one target', `${WORKSPACE_RUN} --bin gamelib-shell`],
    ['filters by name', `${WORKSPACE_RUN} -- --skip store`],
    ['folds a flag', `${WORKSPACE_RUN}\n          --exclude gamelib-shell`]
  ])('rejects a workflow whose workspace command %s', (_label, run) => {
    const mutated = workflow.replace(WORKSPACE_RUN, run)
    expect(mutated).not.toBe(workflow)
    expect(hasWorkspaceTestStep(mutated)).toBe(false)
  })

  const WORKSPACE_GUARD =
    '- name: cargo test (whole workspace)\n        if: ${{ !cancelled() }}\n'

  test.each([
    ['has no guard', '- name: cargo test (whole workspace)\n'],
    [
      'has a different if:',
      "- name: cargo test (whole workspace)\n        if: runner.os == 'macOS'\n"
    ],
    ['has a second if:', `${WORKSPACE_GUARD}        if: runner.os == 'macOS'\n`]
  ])('rejects a workflow whose workspace step %s', (_label, header) => {
    expect(workflow).toContain(WORKSPACE_GUARD)
    const mutated = workflow.replace(WORKSPACE_GUARD, header)
    expect(hasWorkspaceTestStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose test steps are skipped after a red step', () => {
    const mutated = workflow.replaceAll('        if: ${{ !cancelled() }}\n', '')
    expect(mutated).not.toBe(workflow)
    expect(hasSafetyCrateStep(mutated)).toBe(false)
    expect(hasProcCrateStep(mutated)).toBe(false)
    expect(hasWorkspaceTestStep(mutated)).toBe(false)
  })

  test('rejects a workflow without the safety step', () => {
    const mutated = workflow.replace(SAFETY_TEST_RUN, 'run: true')
    expect(mutated).not.toBe(workflow)
    expect(hasSafetyCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose safety step is conditional', () => {
    const anchor =
      '- name: cargo test (gamelib-safety and gamelib-testutil, run first so an earlier red crate cannot mask them; Phase 82 D-18)\n'
    const mutated = workflow.replace(
      anchor,
      `${anchor}        if: runner.os == 'macOS'\n`
    )
    expect(mutated).not.toBe(workflow)
    expect(hasSafetyCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose safety step runs after the workspace step', () => {
    // Swap the two commands, so the safety command sits in the later step.
    const mutated = workflow
      .replace(SAFETY_TEST_RUN, '__SAFETY__')
      .replace(WORKSPACE_RUN, SAFETY_TEST_RUN)
      .replace('__SAFETY__', WORKSPACE_RUN)
    expect(mutated).not.toBe(workflow)
    expect(safetyStepComesFirst(mutated)).toBe(false)
  })

  test('rejects a workflow without the gamelib-proc step', () => {
    const mutated = workflow.replace(PROC_TEST_RUN, 'run: true')
    expect(mutated).not.toBe(workflow)
    expect(hasProcCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose gamelib-proc step is conditional', () => {
    const anchor =
      '- name: cargo test (gamelib-proc process-lifetime harness, run before the workspace step so an earlier red crate cannot mask it; Phase 83 D-13)\n'
    const mutated = workflow.replace(
      anchor,
      `${anchor}        if: runner.os == 'macOS'\n`
    )
    expect(mutated).not.toBe(workflow)
    expect(hasProcCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose gamelib-proc step runs after the workspace step', () => {
    // Swap the two commands, so the proc command sits in the later step.
    const mutated = workflow
      .replace(PROC_TEST_RUN, '__PROC__')
      .replace(WORKSPACE_RUN, PROC_TEST_RUN)
      .replace('__PROC__', WORKSPACE_RUN)
    expect(mutated).not.toBe(workflow)
    expect(procStepComesBeforeWorkspace(mutated)).toBe(false)
  })

  test('rejects clippy without --workspace', () => {
    expect(
      hasWorkspaceClippy(workflow.replace('clippy --workspace', 'clippy'))
    ).toBe(false)
  })

  test.each([
    '- name: Install pinned clippy toolchain\n',
    '- name: cargo clippy ratchet (shrink-only, per-platform baseline)\n'
  ])('rejects a workflow whose clippy step is conditional: %s', (anchor) => {
    const mutated = workflow.replace(
      anchor,
      `${anchor}        if: runner.os == 'macOS'\n`
    )
    expect(mutated).not.toBe(workflow)
    expect(hasUngatedClippy(mutated)).toBe(false)
  })

  test('rejects a clippy step whose !cancelled() lost the Linux guard (D-50)', () => {
    const anchor =
      "- name: cargo clippy ratchet (shrink-only, per-platform baseline)\n        if: ${{ !cancelled() && runner.os != 'Linux' }}\n"
    expect(workflow).toContain(anchor)
    const mutated = workflow.replace(
      anchor,
      '- name: cargo clippy ratchet (shrink-only, per-platform baseline)\n        if: ${{ !cancelled() }}\n'
    )
    expect(hasUngatedClippy(mutated)).toBe(false)
  })
})
