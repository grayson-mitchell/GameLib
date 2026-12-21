/**
 * Phase 98.5-05 (RET-04). Covers `meta/releaseNeedles.cjs`, the binary check that a release build
 * carries no dev-vault code, against a debug control that must carry it.
 *
 * Fake-HOME rule: the script reads no profile, but every spawn under `meta/` runs under
 * createFakeHomeProfile().childEnv().
 */
import { spawnSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import {
  createFakeHomeProfile,
  type FakeHomeProfile
} from '../../src/backend/testUtils/fakeHomeProfile'

const SCRIPT = join(__dirname, '..', 'releaseNeedles.cjs')

// Spelled out here, not imported from the script, so a needle dropped or mistyped there fails.
const NEEDLES = [
  'GAMELIB_DEV_SECRET_VAULT',
  'gamelib-dev-secret-vault.json',
  '[dev-secret-vault]',
  'skipped-dev-vault'
] as const

/** Stand-in binary bytes around the needles, to prove none of them reaches the output. */
const NEIGHBOUR = 'neighbouring-binary-bytes'

let dir: string
let profile: FakeHomeProfile

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'gamelib-needles-'))
  profile = createFakeHomeProfile({ prefix: 'gamelib-needles-home-' })
})

afterEach(() => {
  rmSync(dir, { recursive: true, force: true })
  profile.dispose()
})

function binary(name: string, strings: readonly string[]): string {
  const path = join(dir, name)
  const parts = strings.map((text) => `\0${NEIGHBOUR}${text}${NEIGHBOUR}\0`)
  writeFileSync(path, Buffer.from(`\x7fELF${parts.join('')}`, 'latin1'))
  return path
}

function run(...args: string[]) {
  const result = spawnSync(process.execPath, [SCRIPT, ...args], {
    env: profile.childEnv(),
    encoding: 'utf8'
  })
  return {
    status: result.status,
    output: `${result.stdout}${result.stderr}`
  }
}

describe('meta/releaseNeedles.cjs', () => {
  test('a clean release and a control with every needle exits 0 with one count line per needle per file', () => {
    const release = binary('release', ['info secret source: keyring'])
    const control = binary('control', [...NEEDLES, NEEDLES[0]])

    const { status, output } = run('--release', release, '--control', control)

    expect(status).toBe(0)
    const lines = output.split('\n').filter((line) => line.includes('count='))
    expect(lines).toHaveLength(NEEDLES.length * 2)
    for (const needle of NEEDLES) {
      expect(lines).toContainEqual(
        `release count=0 needle=${needle} file=${release}`
      )
    }
    expect(lines).toContainEqual(
      `control count=2 needle=${NEEDLES[0]} file=${control}`
    )
    expect(output).not.toContain(NEIGHBOUR)
  })

  test.each(NEEDLES)(
    'a release file containing %s exits 1 and names it, without the surrounding bytes',
    (needle) => {
      const release = binary('release', [needle])
      const control = binary('control', NEEDLES)

      const { status, output } = run('--release', release, '--control', control)

      expect(status).toBe(1)
      expect(output).toContain(`FOUND in release: ${needle}`)
      expect(output).not.toContain(NEIGHBOUR)
    }
  )

  test('every release file is checked, not only the first', () => {
    const clean = binary('clean', ['nothing here'])
    const dirty = binary('dirty', [NEEDLES[1]])
    const control = binary('control', NEEDLES)

    const { status, output } = run(
      '--release',
      clean,
      dirty,
      '--control',
      control
    )

    expect(status).toBe(1)
    expect(output).toContain(`FOUND in release: ${NEEDLES[1]}`)
  })

  test.each(NEEDLES)(
    'a control missing %s proves nothing and exits 2',
    (gone) => {
      const release = binary('release', ['nothing here'])
      const control = binary(
        'control',
        NEEDLES.filter((needle) => needle !== gone)
      )

      const { status, output } = run('--release', release, '--control', control)

      expect(status).toBe(2)
      expect(output).toContain('control proves nothing')
    }
  )

  test('a missing file exits 2', () => {
    const control = binary('control', NEEDLES)
    const release = binary('release', ['nothing here'])
    const absent = join(dir, 'absent')

    expect(run('--release', absent, '--control', control).status).toBe(2)
    expect(run('--release', release, '--control', absent).status).toBe(2)
  })

  test('an empty release file exits 2', () => {
    const release = join(dir, 'empty')
    writeFileSync(release, '')
    const control = binary('control', NEEDLES)

    expect(run('--release', release, '--control', control).status).toBe(2)
  })

  test('a call without both a release and a control file exits 2', () => {
    const file = binary('release', ['nothing here'])

    expect(run().status).toBe(2)
    expect(run('--release', file).status).toBe(2)
    expect(run('--control', file).status).toBe(2)
  })
})
