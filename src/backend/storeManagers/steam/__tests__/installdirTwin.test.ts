/**
 * The installdir twin (90.1-23, 87 D-24, T-90.1-69): `sanitizeInstalldir` and `fallbackInstalldirFor` stay a sync pure TS
 * twin in installdirShape.ts for the bridge's synchronous callers, while `gamelib-steaminstall::location` is the Rust
 * port. Both are held to one table: this spec replays every golden/install_location step whose op is
 * `sanitizeInstalldir` or `fallbackInstalldirFor` against the twin and asserts the recorded result, or the recorded
 * thrown class and message, exactly; the Rust replay holds the port to the same recordings (90.1-09).
 *
 * Anti-vacuity: the replay counts what it compared and must reach the recorded case counts measured when the twin was
 * relocated (29 sanitize steps, 5 fallback steps), so an emptied or renamed family cannot pass silently.
 */
import { REPO_ROOT } from 'backend/testUtils/infoPortGate'
import { initHeadless } from 'backend/logger'
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import {
  fallbackInstalldirFor,
  sanitizeInstalldir,
  UnsafeInstalldirError
} from '../installdirShape'

// The real logger needs a writer (the blank-candidate branch logs); jest.setupContainment keeps it under a fake HOME.
beforeAll(() => initHeadless())

const FAMILY_DIR = join(
  REPO_ROOT,
  'src-tauri/crates/gamelib-steaminstall/tests/fixtures/golden/install_location'
)
/** Measured at relocation (90.1-23): the recorded step counts this replay must reach. */
const SANITIZE_FLOOR = 29
const FALLBACK_FLOOR = 5
/** The recordings' home placeholder; the containment check is relative, so any absolute root reproduces it. */
const HOME = '/Users/fake'

interface Step {
  op: string
  input: Record<string, unknown>
  result: unknown
}

/** Every sanitize and fallback step of the family, with the case it came from. */
function twinSteps(): { kase: string; step: Step }[] {
  const out: { kase: string; step: Step }[] = []
  for (const name of readdirSync(FAMILY_DIR).sort()) {
    if (!name.startsWith('install_location--') || !name.endsWith('.json'))
      continue
    const doc = JSON.parse(readFileSync(join(FAMILY_DIR, name), 'utf8')) as {
      case: string
      steps: Step[]
    }
    for (const step of doc.steps) {
      if (
        step.op === 'sanitizeInstalldir' ||
        step.op === 'fallbackInstalldirFor'
      )
        out.push({ kase: doc.case, step })
    }
  }
  return out
}

/** What the twin does with one step's input: its result, or the class and message it threw. */
function runTwin(step: Step): unknown {
  if (step.op === 'fallbackInstalldirFor') {
    return fallbackInstalldirFor(step.input.appId as string)
  }
  const candidate = step.input.candidate as string | null
  const steamappsDir = (step.input.steamappsDir as string).replace(
    '<HOME>',
    HOME
  )
  try {
    return sanitizeInstalldir(
      candidate ?? undefined,
      step.input.appId as string,
      steamappsDir
    )
  } catch (err) {
    if (!(err instanceof UnsafeInstalldirError)) throw err
    return { threw: 'UnsafeInstalldirError', message: err.message }
  }
}

describe('installdir twin (sanitizeInstalldir, fallbackInstalldirFor) against golden/install_location', () => {
  const steps = twinSteps()

  it('anti-vacuity: the replay reaches the recorded sanitize and fallback counts', () => {
    expect(
      steps.filter((s) => s.step.op === 'sanitizeInstalldir').length
    ).toBeGreaterThanOrEqual(SANITIZE_FLOOR)
    expect(
      steps.filter((s) => s.step.op === 'fallbackInstalldirFor').length
    ).toBeGreaterThanOrEqual(FALLBACK_FLOOR)
  })

  it('every recorded case: the twin returns the recorded result or throws the recorded message', () => {
    let compared = 0
    for (const { kase, step } of steps) {
      expect({ kase, input: step.input, got: runTwin(step) }).toEqual({
        kase,
        input: step.input,
        got: step.result
      })
      compared += 1
    }
    expect(compared).toBeGreaterThanOrEqual(SANITIZE_FLOOR + FALLBACK_FLOOR)
  })

  it('the thrown class is the one installLocation.ts re-exports (one class, so instanceof holds across both imports)', async () => {
    const viaLocation = (await import('../installLocation'))
      .UnsafeInstalldirError
    expect(viaLocation).toBe(UnsafeInstalldirError)
  })
})
