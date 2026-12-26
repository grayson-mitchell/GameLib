/**
 * 99 review WR-06: tauri-action uploads into the draft release in the same step that builds, so the
 * package inspections and the signature check can only run after the upload. What keeps a rejected
 * package from the updater feed is a positive mark: each leg leaves a `checks-passed-<platform>.txt`
 * asset on the draft only after every check passed, and the promotion workflow refuses a release
 * that does not carry all three. The draft of a failed leg is also renamed.
 *
 * A workflow cannot be run from jest. The release workflow is checked as parsed wiring, and the
 * promotion step's script is executed against a written asset list.
 */
import { load } from 'js-yaml'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createFakeHomeProfile } from '../testUtils/fakeHomeProfile'

const REPO_ROOT = join(__dirname, '..', '..')

interface Step {
  name?: string
  uses?: string
  if?: string
  run?: string
  env?: Record<string, string>
  'continue-on-error'?: unknown
}

interface Job {
  strategy?: { matrix?: { include?: { platform: string }[] } }
  steps: Step[]
}

function job(file: string, name: string): Job {
  const doc = load(
    readFileSync(join(REPO_ROOT, '.github', 'workflows', file), 'utf8')
  ) as { jobs: Record<string, Job | undefined> }
  const found = doc.jobs[name]
  if (!found) throw new Error(`${file}: jobs.${name} not found`)
  return found
}

const release = job('release-tauri.yml', 'release')
const promote = job('promote-updater-feed.yml', 'promote')
const platforms = (release.strategy?.matrix?.include ?? []).map(
  (leg) => leg.platform
)

const MARKER_ENV = 'checks-passed-${{ matrix.platform }}.txt'
const NOT_DRY = "env.GAMELIB_DRY_RUN != 'true'"

const indexesOfRun = (part: string) =>
  release.steps.flatMap((step, index) =>
    (step.run ?? '').includes(part) ? [index] : []
  )

const tauriAction = release.steps.findIndex((step) =>
  (step.uses ?? '').startsWith('tauri-apps/tauri-action@')
)

describe('release-tauri.yml passed-checks marker', () => {
  const [upload = -1] = indexesOfRun(
    'gh release upload "$tag" "$MARKER" --clobber'
  )
  const [withdraw = -1] = indexesOfRun(
    'gh api --method DELETE "repos/$GITHUB_REPOSITORY/releases/assets/$id"'
  )

  test('the marker is uploaded after every check, and only when all of them passed', () => {
    const checks = [
      'node meta/noNodeInPackage.cjs',
      'codesign --verify',
      'node meta/releaseNeedles.cjs'
    ].flatMap(indexesOfRun)
    expect(checks).toHaveLength(5)
    expect(upload).toBeGreaterThan(Math.max(...checks))

    const step = release.steps[upload]
    // No status function: the implicit success() holds it back after any failed step.
    expect(step?.if).toBe(NOT_DRY)
    expect(step?.['continue-on-error']).toBeUndefined()
    expect(step?.env?.MARKER).toBe(MARKER_ENV)
    for (const index of checks) {
      expect(release.steps[index]?.['continue-on-error']).toBeUndefined()
    }
  })

  test("an earlier run's marker is withdrawn before anything is uploaded", () => {
    expect(withdraw).toBeGreaterThanOrEqual(0)
    expect(withdraw).toBeLessThan(tauriAction)
    expect(release.steps[withdraw]?.if).toBe(NOT_DRY)
    expect(release.steps[withdraw]?.env?.MARKER).toBe(MARKER_ENV)
  })

  test('a failed leg renames the draft so it is not published by mistake', () => {
    const [index = -1] = indexesOfRun('--title "DO NOT PUBLISH')
    expect(release.steps[index]?.if).toBe(`failure() && ${NOT_DRY}`)
  })
})

const describeOnPosix = process.platform === 'win32' ? describe.skip : describe

describeOnPosix('promote-updater-feed.yml marker check, executed', () => {
  const step = promote.steps.find((s) =>
    (s.run ?? '').includes('checks-passed-')
  )

  let dir: string
  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'gamelib-promote-marker-'))
  })
  afterEach(() => rmSync(dir, { recursive: true, force: true }))

  function run(assetNames: string[]): { status: number; output: string } {
    writeFileSync(
      join(dir, 'assets.json'),
      JSON.stringify({ assets: assetNames.map((name) => ({ name })) })
    )
    const profile = createFakeHomeProfile()
    try {
      const output = execFileSync(
        'bash',
        ['-eo', 'pipefail', '-c', step?.run ?? 'exit 99'],
        {
          cwd: dir,
          env: { ...profile.childEnv(), TAG: 'v9.9.9' },
          encoding: 'utf8'
        }
      )
      return { status: 0, output }
    } catch (error) {
      const failed = error as { status: number; stdout: string }
      return { status: failed.status, output: failed.stdout }
    } finally {
      profile.dispose()
    }
  }

  const markers = platforms.map((platform) => `checks-passed-${platform}.txt`)

  test('it runs for a release with a manifest, before the feed is written', () => {
    expect(step?.if).toBe("steps.download.outputs.found == 'true'")
    const publish = promote.steps.findIndex((s) =>
      (s.run ?? '').includes('gh release upload updater')
    )
    expect(step ? promote.steps.indexOf(step) : publish).toBeLessThan(publish)
    expect(step?.['continue-on-error']).toBeUndefined()
  })

  test('a release carrying one marker per matrix leg is promoted', () => {
    expect(markers).toHaveLength(3)
    expect(run(['latest.json', ...markers]).status).toBe(0)
  })

  test.each(markers)('a release without %s is refused', (missing) => {
    const result = run([
      'latest.json',
      ...markers.filter((name) => name !== missing)
    ])
    expect(result.status).toBe(1)
    expect(result.output).toContain(
      missing.slice('checks-passed-'.length, -'.txt'.length)
    )
  })
})
