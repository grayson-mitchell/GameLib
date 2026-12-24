/**
 * Phase 99-16 (RET-02, RET-03): each leg of the release workflow runs `meta/noNodeInPackage.cjs` on
 * the package it just built, and the signed macOS leg verifies the signature of that package.
 *
 * A workflow cannot be run from jest, so this is wiring: the workflow is parsed to a steps array and
 * compared by INDEX (a raw-text order check is unsound against step comments, which can satisfy it).
 * The rules are a pure function, so each mutation of the parsed workflow proves the rule bites.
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
  env?: Record<string, string>
  'timeout-minutes'?: unknown
  'continue-on-error'?: unknown
}

interface Workflow {
  jobs: Record<
    string,
    {
      strategy?: { matrix?: { include?: { platform: string }[] } }
      steps?: Step[]
    }
  >
}

interface Release {
  platforms: string[]
  steps: Step[]
}

const SIGNED_MACOS =
  "startsWith(matrix.platform, 'macos') && env.APPLE_SIGNING_IDENTITY != ''"

const SIGNATURE_COMMANDS = [
  'codesign --verify --deep --strict --verbose=2',
  'spctl --assess --type execute -vv',
  'xcrun stapler validate'
]

function release(): Release {
  const doc = load(
    readFileSync(
      join(REPO_ROOT, '.github', 'workflows', 'release-tauri.yml'),
      'utf8'
    )
  ) as Workflow
  const job = doc.jobs.release
  const platforms = job?.strategy?.matrix?.include?.map((leg) => leg.platform)
  if (!job?.steps || !platforms) throw new Error('jobs.release not found')
  return { platforms, steps: job.steps }
}

const inspects = (step: Step) =>
  (step.run ?? '').includes('node meta/noNodeInPackage.cjs')

const verifiesSignature = (step: Step) =>
  (step.run ?? '').includes('codesign --verify')

/** The one form an inspection step's `if:` may take, so an unread condition never counts. */
const runsOn = (step: Step, platform: string) =>
  step.if === `matrix.platform == '${platform}'`

function problems({ platforms, steps }: Release): string[] {
  const found: string[] = []
  const tauri = steps.findIndex((step) =>
    (step.uses ?? '').startsWith('tauri-apps/tauri-action@')
  )
  if (tauri < 0) found.push('no tauri-action step')

  const inspections = steps.filter(inspects)
  for (const platform of platforms) {
    const count = inspections.filter((step) => runsOn(step, platform)).length
    if (count !== 1) found.push(`${platform}: ${count} inspection steps`)
  }

  const signatures = steps.filter(verifiesSignature)
  if (signatures.length !== 1) {
    found.push(`${signatures.length} signature steps`)
  }
  for (const step of signatures) {
    if (inspects(step)) found.push('the signature check is not its own step')
    if (step.if !== SIGNED_MACOS) found.push('signature step: wrong if')
    for (const command of SIGNATURE_COMMANDS) {
      if (!(step.run ?? '').includes(command)) {
        found.push(`signature step: no ${command}`)
      }
    }
  }

  for (const step of new Set([...inspections, ...signatures])) {
    const name = step.name ?? '(unnamed)'
    if (steps.indexOf(step) < tauri) found.push(`${name}: before tauri-action`)
    if (typeof step['timeout-minutes'] !== 'number') {
      found.push(`${name}: no numeric timeout-minutes`)
    }
    if (step['continue-on-error'] !== undefined) {
      found.push(`${name}: continue-on-error`)
    }
    if (step.env) found.push(`${name}: maps an env, it needs no secret`)
    if (step.shell !== 'bash') found.push(`${name}: shell is not bash`)
    if (!(step.run ?? '').startsWith('set -euo pipefail\n')) {
      found.push(`${name}: no set -euo pipefail`)
    }
  }
  for (const step of inspections) {
    for (const word of ['--tree', '--min-files', 'package bytes=']) {
      if (!(step.run ?? '').includes(word)) {
        found.push(`${step.name}: no ${word}`)
      }
    }
  }
  return found
}

/** A copy of the parsed workflow with one change, so each mutation starts from the real file. */
function mutated(change: (copy: Release) => void): string[] {
  const copy = structuredClone(release())
  change(copy)
  return problems(copy)
}

const inspectionIndex = (steps: Step[]) => steps.findIndex(inspects)

describe('release-tauri.yml package inspection', () => {
  test('every leg inspects its package and the signed macOS leg verifies it', () => {
    expect(problems(release())).toEqual([])
  })

  test.each([
    ['macos-latest', ['bundle/dmg/*.dmg', 'bundle/macos/*.app.tar.gz']],
    ['ubuntu-22.04', ['bundle/appimage/*.AppImage']],
    ['windows-latest', ['bundle/nsis/*-setup.exe']]
  ])('the %s step unpacks what that leg ships', (platform, packages) => {
    const [step] = release()
      .steps.filter(inspects)
      .filter((candidate) => runsOn(candidate, platform))

    for (const pattern of packages) expect(step?.run).toContain(pattern)
  })

  test('a fourth matrix platform is reported', () => {
    expect(mutated((copy) => copy.platforms.push('windows-11-arm'))).toEqual([
      'windows-11-arm: 0 inspection steps'
    ])
  })

  test('a removed inspection step is reported', () => {
    expect(
      mutated((copy) => copy.steps.splice(inspectionIndex(copy.steps), 1))
    ).toEqual(['macos-latest: 0 inspection steps'])
  })

  test('a removed signature step is reported', () => {
    expect(
      mutated((copy) => {
        copy.steps.splice(copy.steps.findIndex(verifiesSignature), 1)
      })
    ).toEqual(['0 signature steps'])
  })

  test('a step moved before tauri-action is reported', () => {
    expect(
      mutated((copy) => {
        const [step] = copy.steps.splice(inspectionIndex(copy.steps), 1)
        if (step) copy.steps.unshift(step)
      })
    ).toEqual([expect.stringMatching(/: before tauri-action$/)])
  })

  test('continue-on-error is reported', () => {
    expect(
      mutated((copy) => {
        const step = copy.steps[inspectionIndex(copy.steps)]
        if (step) step['continue-on-error'] = true
      })
    ).toEqual([expect.stringMatching(/: continue-on-error$/)])
  })
})
