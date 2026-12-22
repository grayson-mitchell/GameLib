/**
 * Phase 98.5 WR-02 / RET-04: the release workflow runs `meta/releaseNeedles.cjs` on the built Linux
 * release shell, with a debug build of the same shell as the control, so a release binary that carries
 * the plaintext dev secret vault fails the job instead of shipping.
 *
 * A workflow cannot be run from jest, so this is wiring: the workflow is parsed to a steps array and
 * compared by INDEX (a raw-text order check is unsound against step comments, which can satisfy it).
 */
import { load } from 'js-yaml'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const REPO_ROOT = join(__dirname, '..', '..')

interface Step {
  name?: string
  uses?: string
  if?: string
  run?: string
  shell?: string
  'timeout-minutes'?: number
  'continue-on-error'?: unknown
}

interface Workflow {
  jobs: Record<string, { steps?: Step[] }>
}

const STEP_NAME = 'Prove the dev secret vault is not in the release binary'

const steps = (): Step[] => {
  const doc = load(
    readFileSync(
      join(REPO_ROOT, '.github', 'workflows', 'release-tauri.yml'),
      'utf8'
    )
  ) as Workflow
  const found = doc.jobs.release?.steps
  if (!found) throw new Error('jobs.release.steps not found')
  return found
}

const needleSteps = (all: Step[]): Step[] =>
  all.filter((s) => s.name === STEP_NAME)

describe('release-tauri.yml dev-vault needle step (WR-02)', () => {
  test('exactly one step carries the needle check name', () => {
    expect(needleSteps(steps())).toHaveLength(1)
  })

  test('it runs after the tauri-action step', () => {
    const all = steps()
    const tauri = all.findIndex((s) =>
      (s.uses ?? '').startsWith('tauri-apps/tauri-action@v1')
    )
    const needle = all.findIndex((s) => s.name === STEP_NAME)
    expect(tauri).toBeGreaterThanOrEqual(0)
    expect(needle).toBeGreaterThan(tauri)
  })

  test('it is limited to the ubuntu leg', () => {
    const [step] = needleSteps(steps())
    if (!step) throw new Error('the needle step is missing')
    expect(step.if).toBe("matrix.platform == 'ubuntu-22.04'")
  })

  test('it builds the control first, then calls the script with --release and --control', () => {
    const [step] = needleSteps(steps())
    if (!step) throw new Error('the needle step is missing')
    const run = step.run ?? ''
    const build = run.indexOf('cargo build --bin gamelib-shell')
    const call = run.indexOf('node meta/releaseNeedles.cjs')
    expect(build).toBeGreaterThanOrEqual(0)
    expect(call).toBeGreaterThan(build)
    const callLine = run.slice(call)
    expect(callLine).toMatch(
      /--release\s+src-tauri\/target\/release\/gamelib-shell/
    )
    expect(callLine).toMatch(
      /--control\s+src-tauri\/target\/debug\/gamelib-shell/
    )
  })

  test('it cannot be waved through: no continue-on-error, and its own timeout', () => {
    const [step] = needleSteps(steps())
    if (!step) throw new Error('the needle step is missing')
    expect(step['continue-on-error']).toBeUndefined()
    expect(typeof step['timeout-minutes']).toBe('number')
  })
})
