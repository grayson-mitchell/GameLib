/**
 * Text gate: the Tauri-free scanner crates stay tested and linted in CI. Default workspace
 * members hide them from `cargo test --bin gamelib-shell`, so the explicit `-p` step and the
 * `--workspace` clippy run are load-bearing. The clippy toolchain and ratchet steps are
 * unconditional on the macOS and Windows legs (per-platform baseline); the Linux leg (Phase 72
 * D-14) skips them via exactly `if: runner.os != 'Linux'`, since no Linux baseline exists.
 */

import { readFileSync } from 'fs'
import { join } from 'path'

const workflow = readFileSync(
  join(__dirname, '..', '..', '.github', 'workflows', 'rust-test.yml'),
  'utf-8'
)

const TEST_RUN = 'run: cargo test -p gamelib-scan -p gamelib-scan-cli'
// Phase 82 D-18: the safety crates run as their own step BEFORE the multi-crate step.
const SAFETY_TEST_RUN = 'run: cargo test -p gamelib-safety -p gamelib-testutil'
// Phase 83 D-13: the process-lifetime harness runs as its own step, before the multi-crate step.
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

function hasScanCrateStep(text: string): boolean {
  const block = steps(text).find((s) => s.includes(TEST_RUN))
  if (!block) return false
  return (
    block.includes('working-directory: src-tauri') && runsAfterARedStep(block)
  )
}

function multiCrateRunLine(text: string): string {
  const block = steps(text).find((s) => s.includes(TEST_RUN))
  return block?.split(/\r?\n/).find((l) => l.includes(TEST_RUN)) ?? ''
}

// Phase 83 (FND-04): gamelib-core is the trait crate every later slice depends on.
function testsCoreCrate(text: string): boolean {
  return /(^|\s)-p gamelib-core(\s|$)/.test(multiCrateRunLine(text))
}

// Phase 84 (FND-05): the native log writer is a Tauri-free crate and runs in the multi-crate step.
function testsLogCrate(text: string): boolean {
  return /(^|\s)-p gamelib-log(\s|$)/.test(multiCrateRunLine(text))
}

// Phase 85 (FND-06): the native store is a Tauri-free crate and runs in the multi-crate step.
function testsStoreCrate(text: string): boolean {
  return /(^|\s)-p gamelib-store(\s|$)/.test(multiCrateRunLine(text))
}

// Phase 86 (SVC-01): the leaf information and cache services are a Tauri-free crate with a CLI and
// run in the multi-crate step.
function testsInfoCrate(text: string): boolean {
  return /(^|\s)-p gamelib-info(\s|$)/.test(multiCrateRunLine(text))
}

// Phase 87 (SVC-02): the engine and wine services are two Tauri-free crate pairs and run in the
// multi-crate step.
function testsEngineAndWineCrates(text: string): boolean {
  const line = multiCrateRunLine(text)
  return (
    /(^|\s)-p gamelib-engine(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-engine-cli(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-wine(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-wine-cli(\s|$)/.test(line)
  )
}

// Phase 88 (SVC-03): the known-fix and launch services are two Tauri-free crate pairs and run in the
// multi-crate step.
function testsKnownfixAndLaunchCrates(text: string): boolean {
  const line = multiCrateRunLine(text)
  return (
    /(^|\s)-p gamelib-knownfix(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-knownfix-cli(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-launch(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-launch-cli(\s|$)/.test(line)
  )
}

// Phase 94 (SVC-04, SVC-05): the Humble Bundle and shortcut services are two Tauri-free library
// crates and run in the multi-crate step.
function testsHumbleAndShortcutsCrates(text: string): boolean {
  const line = multiCrateRunLine(text)
  return (
    /(^|\s)-p gamelib-humble(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-shortcuts(\s|$)/.test(line)
  )
}

// Phase 92 (STO-02): the GOG services are a Tauri-free library crate with a headless CLI, and both run in the
// multi-crate step.
function multiCrateStepTestsGog(text: string): boolean {
  const line = multiCrateRunLine(text)
  return (
    /(^|\s)-p gamelib-gog(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-gog-cli(\s|$)/.test(line)
  )
}

// Phase 92.2 (STO-03): the Amazon services are a Tauri-free library crate with a headless CLI, and both run in the
// multi-crate step.
function multiCrateStepTestsNile(text: string): boolean {
  const line = multiCrateRunLine(text)
  return (
    /(^|\s)-p gamelib-nile(\s|$)/.test(line) &&
    /(^|\s)-p gamelib-nile-cli(\s|$)/.test(line)
  )
}

// Phase 92.2 (STO-03): the sign-in probe's state is a Tauri-free leaf crate and runs in the multi-crate step.
function multiCrateStepTestsSignin(text: string): boolean {
  const line = multiCrateRunLine(text)
  return /(^|\s)-p gamelib-signin(\s|$)/.test(line)
}

// Phase 92.2 (STO-03): the sideload services are a Tauri-free crate with no binary and no CLI and run in the multi-crate step.
function multiCrateStepTestsSideload(text: string): boolean {
  const line = multiCrateRunLine(text)
  return /(^|\s)-p gamelib-sideload(\s|$)/.test(line)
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
  const multi = all.findIndex((s) => s.includes(TEST_RUN))
  return safety !== -1 && multi !== -1 && safety < multi
}

function hasProcCrateStep(text: string): boolean {
  const block = steps(text).find((s) => s.includes(PROC_TEST_RUN))
  if (!block) return false
  return (
    block.includes('working-directory: src-tauri') && runsAfterARedStep(block)
  )
}

function procStepComesBeforeMulti(text: string): boolean {
  const all = steps(text)
  const proc = all.findIndex((s) => s.includes(PROC_TEST_RUN))
  const multi = all.findIndex((s) => s.includes(TEST_RUN))
  return proc !== -1 && multi !== -1 && proc < multi
}

function hasUngatedClippy(text: string): boolean {
  const ratchet = steps(text).find((s) =>
    s.includes('node ../meta/clippyRatchet.cjs')
  )
  const toolchain = steps(text).find((s) => s.includes('toolchain: 1.99.1'))
  if (!ratchet || !toolchain) return false
  // Phase 72 Plan 01 (D-14): the Linux leg is compile+test only -- clippyRatchet.cjs holds no
  // Linux baseline -- so exactly this one guard is allowed. Any other `if:` still fails.
  // Phase 91.2 D-50: the same guard may be prefixed `!cancelled() &&` (91.2 WR-32: `always()` also ran on a cancelled run), so a red multi-crate test step
  // does not skip the ratchet. `!cancelled()` alone (no OS guard) still fails: Linux has no baseline.
  const strip = (s: string) => s.replace(LINUX_SKIP, '')
  return !/^\s*if:/m.test(strip(ratchet)) && !/^\s*if:/m.test(strip(toolchain))
}

const LINUX_SKIP =
  /^\s*if: (?:runner\.os != 'Linux'|\$\{\{ !cancelled\(\) && runner\.os != 'Linux' \}\})\s*$/m

function hasWorkspaceClippy(text: string): boolean {
  return text.includes('clippy --workspace --all-targets')
}

describe('rust-test.yml covers the gamelib-scan crates', () => {
  test('is the Rust test workflow', () => {
    expect(workflow).toContain('name: Rust test')
  })

  test('has an always-run explicit -p test step in src-tauri', () => {
    expect(hasScanCrateStep(workflow)).toBe(true)
  })

  test('has an always-run gamelib-safety/gamelib-testutil step in src-tauri (Phase 82 D-18)', () => {
    expect(hasSafetyCrateStep(workflow)).toBe(true)
  })

  test('the safety step runs before the multi-crate step so a red crate cannot mask it', () => {
    expect(safetyStepComesFirst(workflow)).toBe(true)
  })

  test('has an always-run gamelib-proc step in src-tauri (Phase 83 D-13)', () => {
    expect(hasProcCrateStep(workflow)).toBe(true)
  })

  test('the gamelib-proc step runs before the multi-crate step so a red crate cannot mask it', () => {
    expect(procStepComesBeforeMulti(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-core (Phase 83)', () => {
    expect(testsCoreCrate(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-log (Phase 84)', () => {
    expect(testsLogCrate(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-store (Phase 85)', () => {
    expect(testsStoreCrate(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-info (Phase 86)', () => {
    expect(testsInfoCrate(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-engine and gamelib-wine (Phase 87)', () => {
    expect(testsEngineAndWineCrates(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-knownfix and gamelib-launch (Phase 88)', () => {
    expect(testsKnownfixAndLaunchCrates(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-humble and gamelib-shortcuts (Phase 94)', () => {
    expect(testsHumbleAndShortcutsCrates(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-gog and gamelib-gog-cli (Phase 92)', () => {
    expect(multiCrateStepTestsGog(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-nile and gamelib-nile-cli (Phase 92.2)', () => {
    expect(multiCrateStepTestsNile(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-signin (Phase 92.2)', () => {
    expect(multiCrateStepTestsSignin(workflow)).toBe(true)
  })

  test('the multi-crate step tests gamelib-sideload (Phase 92.2)', () => {
    expect(multiCrateStepTestsSideload(workflow)).toBe(true)
  })

  test('clippy ratchet lints the whole workspace', () => {
    expect(hasWorkspaceClippy(workflow)).toBe(true)
  })

  test('clippy toolchain and ratchet run on every matrix leg (no if:)', () => {
    expect(hasUngatedClippy(workflow)).toBe(true)
  })

  test('still tests the shell crate', () => {
    expect(workflow).toContain('cargo test --bin gamelib-shell')
  })

  // IN-05: a hung test must not hold a runner for the 6 h platform default. 92-36 (762b7bc14f) raised
  // the job from 45 to 90 after the Windows multi-crate step outlived 45 minutes (a killed job uploads
  // no log); the multi-crate step carries its own 60-minute limit so a hang fails that step with its
  // log kept.
  test('the cargo-test job itself carries timeout-minutes: 90', () => {
    const job = workflow.match(/^ {2}cargo-test:\r?\n((?: {4}.*\r?\n|\r?\n)+)/m)
    expect(job).not.toBeNull()
    const header = (job?.[1] ?? '').split(/^ {4}steps:/m)[0] ?? ''
    expect(header).toMatch(/^ {4}timeout-minutes: 90\s*$/m)
  })

  test('the multi-crate cargo test step carries timeout-minutes: 60 (92-36)', () => {
    const step = workflow.match(
      /- name: cargo test \(gamelib-core,[^\n]*\n((?: {8}.*\r?\n)+)/
    )
    expect(step).not.toBeNull()
    expect(step?.[1] ?? '').toMatch(/^ {8}timeout-minutes: 60\s*$/m)
  })
})

describe('anti-vacuity: the predicates reject mutated workflows', () => {
  test('rejects a workflow without the -p step', () => {
    expect(hasScanCrateStep(workflow.replace(TEST_RUN, 'run: true'))).toBe(
      false
    )
  })

  test('rejects a workflow whose step is conditional', () => {
    const mutated = workflow.replace(
      '- name: cargo test (gamelib-core, gamelib-scan, gamelib-depot, gamelib-steamfiles, gamelib-steamcm, gamelib-steampoll, gamelib-steamlib, gamelib-steamsvc, gamelib-steaminstall, gamelib-steambridge, gamelib-steamlaunch, gamelib-i18n, gamelib-log, gamelib-store, gamelib-info, gamelib-engine, gamelib-wine, gamelib-knownfix, gamelib-launch, gamelib-humble, gamelib-shortcuts, gamelib-legendary, gamelib-gog, gamelib-nile, gamelib-signin, gamelib-sideload, gamelib-downloads and gamelib-app crates)\n',
      "- name: cargo test (gamelib-core, gamelib-scan, gamelib-depot, gamelib-steamfiles, gamelib-steamcm, gamelib-steampoll, gamelib-steamlib, gamelib-steamsvc, gamelib-steaminstall, gamelib-steambridge, gamelib-steamlaunch, gamelib-i18n, gamelib-log, gamelib-store, gamelib-info, gamelib-engine, gamelib-wine, gamelib-knownfix, gamelib-launch, gamelib-humble, gamelib-shortcuts, gamelib-legendary, gamelib-gog, gamelib-nile, gamelib-signin, gamelib-sideload, gamelib-downloads and gamelib-app crates)\n        if: runner.os == 'macOS'\n"
    )
    expect(mutated).not.toBe(workflow)
    expect(hasScanCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose test steps are skipped after a red step', () => {
    const mutated = workflow.replaceAll('        if: ${{ !cancelled() }}\n', '')
    expect(mutated).not.toBe(workflow)
    expect(hasSafetyCrateStep(mutated)).toBe(false)
    expect(hasProcCrateStep(mutated)).toBe(false)
    expect(hasScanCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-core', () => {
    const mutated = workflow.replace(' -p gamelib-core', '')
    expect(mutated).not.toBe(workflow)
    expect(testsCoreCrate(mutated)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-log', () => {
    const mutated = workflow.replace(' -p gamelib-log', '')
    expect(mutated).not.toBe(workflow)
    expect(testsLogCrate(mutated)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-store', () => {
    const mutated = workflow.replace(
      ' -p gamelib-store -p gamelib-store-cli',
      ''
    )
    expect(mutated).not.toBe(workflow)
    expect(testsStoreCrate(mutated)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-info', () => {
    const mutated = workflow.replace(' -p gamelib-info -p gamelib-info-cli', '')
    expect(mutated).not.toBe(workflow)
    expect(testsInfoCrate(mutated)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-engine or gamelib-wine', () => {
    const noEngine = workflow.replace(
      ' -p gamelib-engine -p gamelib-engine-cli',
      ''
    )
    expect(noEngine).not.toBe(workflow)
    expect(testsEngineAndWineCrates(noEngine)).toBe(false)
    const noWine = workflow.replace(' -p gamelib-wine -p gamelib-wine-cli', '')
    expect(noWine).not.toBe(workflow)
    expect(testsEngineAndWineCrates(noWine)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-knownfix or gamelib-launch', () => {
    const noKnownfix = workflow.replace(
      ' -p gamelib-knownfix -p gamelib-knownfix-cli',
      ''
    )
    expect(noKnownfix).not.toBe(workflow)
    expect(testsKnownfixAndLaunchCrates(noKnownfix)).toBe(false)
    const noLaunch = workflow.replace(
      ' -p gamelib-launch -p gamelib-launch-cli',
      ''
    )
    expect(noLaunch).not.toBe(workflow)
    expect(testsKnownfixAndLaunchCrates(noLaunch)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-humble or gamelib-shortcuts', () => {
    const noHumble = workflow.replace(' -p gamelib-humble', '')
    expect(noHumble).not.toBe(workflow)
    expect(testsHumbleAndShortcutsCrates(noHumble)).toBe(false)
    const noShortcuts = workflow.replace(' -p gamelib-shortcuts', '')
    expect(noShortcuts).not.toBe(workflow)
    expect(testsHumbleAndShortcutsCrates(noShortcuts)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-gog or gamelib-gog-cli', () => {
    const noGog = workflow.replace(' -p gamelib-gog -p', ' -p')
    expect(noGog).not.toBe(workflow)
    expect(multiCrateStepTestsGog(noGog)).toBe(false)
    const noGogCli = workflow.replace(' -p gamelib-gog-cli', '')
    expect(noGogCli).not.toBe(workflow)
    expect(multiCrateStepTestsGog(noGogCli)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-nile or gamelib-nile-cli', () => {
    const noNile = workflow.replace(' -p gamelib-nile -p', ' -p')
    expect(noNile).not.toBe(workflow)
    expect(multiCrateStepTestsNile(noNile)).toBe(false)
    const noNileCli = workflow.replace(' -p gamelib-nile-cli', '')
    expect(noNileCli).not.toBe(workflow)
    expect(multiCrateStepTestsNile(noNileCli)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-signin', () => {
    const noSignin = workflow.replace(' -p gamelib-signin', '')
    expect(noSignin).not.toBe(workflow)
    expect(multiCrateStepTestsSignin(noSignin)).toBe(false)
  })

  test('rejects a workflow whose multi-crate step omits gamelib-sideload', () => {
    const noSideload = workflow.replace(' -p gamelib-sideload', '')
    expect(noSideload).not.toBe(workflow)
    expect(multiCrateStepTestsSideload(noSideload)).toBe(false)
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

  test('rejects a workflow whose safety step runs after the multi-crate step', () => {
    // Swap the two commands, so the safety command sits in the later step.
    const mutated = workflow
      .replace(SAFETY_TEST_RUN, '__SAFETY__')
      .replace(TEST_RUN, SAFETY_TEST_RUN)
      .replace('__SAFETY__', TEST_RUN)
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
      '- name: cargo test (gamelib-proc process-lifetime harness, run before the multi-crate step so an earlier red crate cannot mask it; Phase 83 D-13)\n'
    const mutated = workflow.replace(
      anchor,
      `${anchor}        if: runner.os == 'macOS'\n`
    )
    expect(mutated).not.toBe(workflow)
    expect(hasProcCrateStep(mutated)).toBe(false)
  })

  test('rejects a workflow whose gamelib-proc step runs after the multi-crate step', () => {
    // Swap the two commands, so the proc command sits in the later step.
    const mutated = workflow
      .replace(PROC_TEST_RUN, '__PROC__')
      .replace(TEST_RUN, PROC_TEST_RUN)
      .replace('__PROC__', TEST_RUN)
    expect(mutated).not.toBe(workflow)
    expect(procStepComesBeforeMulti(mutated)).toBe(false)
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
