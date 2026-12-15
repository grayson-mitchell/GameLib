import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import {
  assertSteambridgeCliPresent,
  parseCliResult,
  resolveSteambridgeCliPath,
  runSteambridgeCliSync
} from '../gamelibSteambridgeCli'

const GOLDEN = join(
  __dirname,
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-steambridge',
  'tests',
  'fixtures',
  'golden',
  'coverage',
  'coverage--eval-unserved-required-version.json'
)

interface GoldenStep {
  input: {
    name: string
    arch: 'x86' | 'x64'
    symbols: string[]
    requiredInterfaceVersions: Record<string, string>
  }
  result: { missingSymbols: string[]; stubbedInterfaces: string[] }
}

const built = existsSync(resolveSteambridgeCliPath())
// Without the debug binary the golden replay below cannot run; `pnpm steambridge-cli:build` builds it.
const itBuilt = built ? it : it.skip

describe('gamelibSteambridgeCli', () => {
  it('resolves the debug binary under src-tauri/target', () => {
    const exe = process.platform === 'win32' ? '.exe' : ''
    expect(resolveSteambridgeCliPath({}, '/repo')).toBe(
      join(
        '/repo',
        'src-tauri',
        'target',
        'debug',
        `gamelib-steambridge-cli${exe}`
      )
    )
  })

  it('honours CARGO_TARGET_DIR', () => {
    expect(
      resolveSteambridgeCliPath({ CARGO_TARGET_DIR: '/t' }, '/repo')
    ).toContain(join('/t', 'debug'))
  })

  it('assertSteambridgeCliPresent names the build command when the binary is missing', () => {
    expect(() =>
      assertSteambridgeCliPresent(
        join(tmpdir(), 'definitely-not-gamelib-steambridge-cli')
      )
    ).toThrow(
      /gamelib-steambridge-cli not found.*cargo build -p gamelib-steambridge-cli/
    )
  })

  it('parseCliResult parses status 0 and throws otherwise', () => {
    expect(parseCliResult('walk_root', 0, '{"root":"/a"}', '')).toEqual({
      root: '/a'
    })
    expect(parseCliResult('unreal_layout', 0, 'null\n', '')).toBeNull()
    expect(() =>
      parseCliResult('walk_root', 2, '', 'walk_root:bad-args\n')
    ).toThrow(/walk_root.*status 2.*walk_root:bad-args/)
    expect(() => parseCliResult('walk_root', 64, '', 'usage')).toThrow(
      /status 64/
    )
    expect(() => parseCliResult('walk_root', 0, 'nope', '')).toThrow(
      /unparseable/
    )
  })

  it('names the build command when the binary is missing', () => {
    const dir = mkdtempSync(join(tmpdir(), 'gamelib-steambridgecli-test-'))
    const prev = process.env.CARGO_TARGET_DIR
    process.env.CARGO_TARGET_DIR = dir
    try {
      expect(() =>
        runSteambridgeCliSync('effective_arch', { path: '/nope.exe' })
      ).toThrow(
        /cargo build -p gamelib-steambridge-cli --manifest-path src-tauri\/Cargo\.toml.*is cargo on PATH\?/
      )
    } finally {
      if (prev === undefined) delete process.env.CARGO_TARGET_DIR
      else process.env.CARGO_TARGET_DIR = prev
      rmSync(dir, { recursive: true, force: true })
    }
  })

  itBuilt(
    'coverage_evaluate answers what the coverage golden recorded (the tracer)',
    () => {
      const golden = JSON.parse(readFileSync(GOLDEN, 'utf-8')) as {
        steps: GoldenStep[]
      }
      expect(golden.steps.length).toBeGreaterThan(0)
      for (const step of golden.steps) {
        // The golden hands the shim coverage its required versions directly; the CLI resolves them from a
        // version pool, so the pool is those versions and must resolve back to the same family pairs.
        const required = Object.entries(step.input.requiredInterfaceVersions)
        const answer = runSteambridgeCliSync('coverage_evaluate', {
          arch: step.input.arch,
          symbols: step.input.symbols,
          pool: { dllVersions: required.map(([, version]) => version) }
        })
        expect(answer.required.map(([, v]) => v)).toEqual(
          required.map(([, v]) => v)
        )
        expect({
          missingSymbols: answer.missingSymbols,
          stubbedInterfaces: answer.stubbedInterfaces
        }).toEqual(step.result)
      }
    }
  )
})
