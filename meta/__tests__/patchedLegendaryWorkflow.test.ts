/**
 * Structural tests for .github/workflows/build-patched-legendary.yml (quick
 * 270102-fij): the hand-started workflow that builds GameLib's patched legendary
 * for five platforms and publishes them to one versioned prerelease. Its
 * publish step is also run, against a stub `gh`.
 *
 * Negative assertions read a comment-stripped copy, so the workflow's own
 * prose can neither satisfy nor break one (see helpers/workflowSteps.ts).
 */
import { load as loadYaml } from 'js-yaml'
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'

import legendaryRelease from '../legendary/release.json'
import {
  extractRunBlock,
  runStepScript,
  stripHashComments,
  writeStubExecutable
} from './helpers/workflowSteps'
import { defined } from './helpers/defined'

const ROOT = join(__dirname, '..', '..')
const WORKFLOW = readFileSync(
  join(ROOT, '.github', 'workflows', 'build-patched-legendary.yml'),
  'utf-8'
)
const STRIPPED = stripHashComments(WORKFLOW)

interface Step {
  name?: string
  if?: string
  uses?: string
  with?: Record<string, unknown>
  env?: Record<string, string>
  run?: string
}

interface Job {
  needs?: string
  'runs-on'?: string
  permissions?: Record<string, string>
  strategy?: { matrix?: Record<string, unknown> }
  steps: Step[]
}

const workflow = loadYaml(WORKFLOW) as {
  on?: unknown
  permissions?: Record<string, string>
  concurrency?: unknown
  jobs: Record<string, Job>
}

const job = (name: string) => defined(workflow.jobs[name], `job ${name}`)

describe('build-patched-legendary.yml shape', () => {
  test('the only trigger is workflow_dispatch', () => {
    expect(workflow.on).toEqual({ workflow_dispatch: null })
  })

  test('only the publish job may write', () => {
    expect(workflow.permissions).toEqual({ contents: 'read' })
    expect(Object.keys(workflow.jobs).sort()).toEqual(['build', 'publish'])
    expect(job('build').permissions).toBeUndefined()
    expect(job('publish').permissions).toEqual({ contents: 'write' })
  })

  test('runs queue and are never cancelled', () => {
    expect(workflow.concurrency).toEqual({
      group: 'build-patched-legendary',
      'cancel-in-progress': false
    })
  })

  test('builds the five platforms, and publishes only after all of them', () => {
    expect(job('build').strategy?.matrix).toEqual({
      os: [
        'ubuntu-22.04',
        'ubuntu-22.04-arm',
        'windows-2025',
        'windows-11-arm',
        'macos-15'
      ]
    })
    expect(job('build')['runs-on']).toBe('${{ matrix.os }}')
    expect(job('publish').needs).toBe('build')
    expect(STRIPPED).not.toContain('continue-on-error')
    expect(STRIPPED).not.toContain('always()')
  })

  test('Windows allows long paths before the checkout', () => {
    const [first, second] = job('build').steps
    expect(first).toMatchObject({
      if: "runner.os == 'Windows'",
      run: 'git config --system core.longpaths true'
    })
    expect(second?.uses).toMatch(/^actions\/checkout@/)
  })

  test('each leg builds with build.py and fails without an asset', () => {
    const steps = job('build').steps
    expect(steps.map((step) => step.run)).toContain(
      'python meta/legendary/build.py build'
    )
    const upload = steps.find((step) =>
      step.uses?.startsWith('actions/upload-artifact@')
    )
    expect(upload?.with).toMatchObject({
      path: '.build-tools/legendary/out/*',
      'if-no-files-found': 'error'
    })
  })

  test('the publish job installs nothing from PyPI', () => {
    const runs = job('publish')
      .steps.map((step) => step.run ?? '')
      .join('\n')
    expect(runs).not.toContain('pip')
    expect(runs).toContain('python3 meta/legendary/test_build.py')
    expect(runs).toContain('python3 meta/legendary/build.py manifest')
  })

  test.each(['--clobber', 'secrets.', 'runners-onedir-macos'])(
    'never contains %s',
    (text) => {
      expect(STRIPPED).not.toContain(text)
    }
  )

  test('every checkout drops its credentials', () => {
    const checkouts = Object.values(workflow.jobs)
      .flatMap((each) => each.steps)
      .filter((step) => step.uses?.startsWith('actions/checkout@'))
    expect(checkouts).toHaveLength(2)
    for (const checkout of checkouts) {
      expect(checkout.with).toEqual({ 'persist-credentials': false })
    }
  })
})

describe('build-patched-legendary.yml publish step', () => {
  const assets = [
    ...Object.keys(legendaryRelease.digests),
    'SHA256SUMS',
    'BUILD-MANIFEST.json'
  ].map((name) => `legendary-assets/${name}`)
  const patch = 'meta/legendary/resume-downloads.patch'
  let dir: string

  beforeEach(() => {
    dir = mkdtempSync(join(tmpdir(), 'gamelib-legendary-publish-'))
    for (const folder of ['bin', 'meta/legendary', 'legendary-assets']) {
      mkdirSync(join(dir, folder), { recursive: true })
    }
    for (const file of ['meta/legendary/release.json', patch]) {
      copyFileSync(join(ROOT, file), join(dir, file))
    }
    for (const asset of assets) {
      writeFileSync(join(dir, asset), 'x')
    }
    writeStubExecutable(
      join(dir, 'bin'),
      'gh',
      `#!/bin/sh\nprintf '%s\\n' "$@" >> "${join(dir, 'gh-args')}"\n`
    )
  })

  afterEach(() => {
    rmSync(dir, { recursive: true, force: true })
  })

  test('creates one versioned prerelease with the builds and the patch', () => {
    const script = extractRunBlock(WORKFLOW, 'Publish the pre-release')
    const result = runStepScript(script, dir, {
      PATH: `${join(dir, 'bin')}${delimiter}${process.env.PATH}`,
      GITHUB_SHA: 'c0ffee'
    })
    expect(result.stderr).toBe('')
    expect(result.status).toBe(0)

    const args = readFileSync(join(dir, 'gh-args'), 'utf-8').split('\n')
    expect(args.slice(0, 3)).toEqual([
      'release',
      'create',
      `legendary-${legendaryRelease.version}`
    ])
    expect(args.filter((arg) => arg === 'create')).toHaveLength(1)
    expect(args).toContain('--prerelease')
    expect(args).toContain('--latest=false')
    expect(args[args.indexOf('--target') + 1]).toBe('c0ffee')
    for (const file of [...assets, patch]) {
      expect(args).toContain(file)
      expect(existsSync(join(dir, file))).toBe(true)
    }
    const notes = args.join('\n')
    expect(notes).toContain(legendaryRelease.upstream.repo)
    expect(notes).toContain(legendaryRelease.upstream.commit)
    expect(notes).toContain('GPL-3.0')
    expect(notes).toContain('meta/legendary/')
  })
})
