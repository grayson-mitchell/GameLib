/**
 * Pins the wiring of `pnpm jest-mock-ceiling` (phase 66 D-16, renamed by 99-02):
 * the package.json script, the lint.yml CI step (after Find dead code, and
 * un-masked: it runs even when an earlier Lint step failed, as long as
 * dependencies installed) and the pre-push hook. Nothing here executes the gate.
 */

import { load } from 'js-yaml'
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'

const REPO_ROOT = join(__dirname, '..', '..')

interface Step {
  id?: string
  name?: string
  uses?: string
  if?: string
  run?: string
}
interface ParsedWorkflow {
  jobs?: { lint?: { steps?: Step[] } }
}

function read(...parts: string[]): string {
  return readFileSync(join(REPO_ROOT, ...parts), 'utf-8')
}

function stepIndex(steps: Step[], run: string): number {
  return steps.findIndex((s) => s.run === run)
}

const lintYml = read('.github', 'workflows', 'lint.yml')
const prePush = read('.husky', 'pre-push')
const pkg = JSON.parse(read('package.json')) as {
  scripts: Record<string, string>
}

function lintSteps(): Step[] {
  return (load(lintYml) as ParsedWorkflow).jobs?.lint?.steps ?? []
}

const GATE_RUN = 'pnpm jest-mock-ceiling'

const GUARDED_RUNS = [
  'pnpm prettier',
  'pnpm find-deadcode',
  'pnpm jest-mock-ceiling',
  'pnpm gameinfo-narrowing-ceiling'
]

/** True when the install-deps step is `id: deps` and the gate step carries
 *  an `if` that survives an earlier failing step but not a failed install. */
function gateUnmasked(steps: Step[], run: string = GATE_RUN): boolean {
  const install = steps.find((s) => s.uses === './.github/actions/install-deps')
  const gate = steps.find((s) => s.run === run)
  const cond = gate?.if ?? ''
  return (
    install?.id === 'deps' &&
    cond.includes('!cancelled()') &&
    cond.includes("steps.deps.outcome == 'success'")
  )
}

describe('jest-mock-ceiling gate wiring', () => {
  it('self-test: the files were really read', () => {
    expect(lintYml.length).toBeGreaterThan(0)
    expect(prePush.length).toBeGreaterThan(0)
    expect(Object.keys(pkg.scripts).length).toBeGreaterThan(0)
  })

  it('package.json script runs the gate', () => {
    expect(pkg.scripts['jest-mock-ceiling']).toBe(
      'node meta/jestMockCeiling.cjs'
    )
  })

  it('lint.yml runs the gate after Find dead code', () => {
    const steps = lintSteps()
    const gate = stepIndex(steps, GATE_RUN)
    const knip = stepIndex(steps, 'pnpm find-deadcode')
    expect(knip).toBeGreaterThanOrEqual(0)
    expect(gate).toBeGreaterThan(knip)
  })

  it('near-miss: with the step filtered out the check would fail', () => {
    const steps = lintSteps().filter((s) => s.run !== GATE_RUN)
    expect(stepIndex(steps, GATE_RUN)).toBe(-1)
  })

  it('quick 261114-2gg: the gate step runs even when an earlier Lint step is red (from a58e3e3e8 a red `Lint code.` hid drift in the ceilings)', () => {
    expect(gateUnmasked(lintSteps())).toBe(true)
  })

  it('near-miss: with the gate step if removed it is masked again', () => {
    const steps = lintSteps().map((s) => {
      if (s.run !== GATE_RUN) return s
      const { if: _dropped, ...rest } = s
      return rest
    })
    expect(gateUnmasked(steps)).toBe(false)
  })

  it('Phase 78: every step after `Lint code.` is guarded; `Lint code.` itself is not', () => {
    const steps = lintSteps()
    const lint = stepIndex(steps, 'pnpm lint')
    expect(lint).toBeGreaterThanOrEqual(0)
    const lintStep = steps[lint]
    expect(lintStep).toBeDefined()
    expect(lintStep?.if).toBeUndefined()
    for (const run of GUARDED_RUNS) {
      expect(stepIndex(steps, run)).toBeGreaterThan(lint)
    }
  })

  it.each(GUARDED_RUNS)(
    'Phase 78: %s runs even when an earlier step is red',
    (run) => {
      expect(gateUnmasked(lintSteps(), run)).toBe(true)
    }
  )

  it.each(GUARDED_RUNS)(
    'near-miss: with the if removed from %s it is masked again',
    (run) => {
      const steps = lintSteps().map((s) => {
        if (s.run !== run) return s
        const { if: _dropped, ...rest } = s
        return rest
      })
      expect(gateUnmasked(steps, run)).toBe(false)
    }
  )

  it('pre-push line 1 is the shebang, line 2 runs codecheck, the gate has its own line after find-deadcode', () => {
    const lines = prePush.split('\n')
    expect(lines[0]).toMatch(/^#!/)
    expect(lines[1]).toContain('pnpm codecheck')
    expect(lines).toContain('pnpm jest-mock-ceiling || checks_status=1')
    expect(lines.some((l) => l.includes('&& pnpm'))).toBe(false)
    expect(
      lines.findIndex((l) => l.startsWith('pnpm jest-mock-ceiling'))
    ).toBeGreaterThan(
      lines.findIndex((l) => l.startsWith('pnpm find-deadcode'))
    )
  })

  it('the shard directory is not empty', () => {
    const shards = readdirSync(join(REPO_ROOT, 'meta', 'jestMockCeilings'))
    expect(
      shards.filter((f) => f.endsWith('.json')).length
    ).toBeGreaterThanOrEqual(10)
  })
})
