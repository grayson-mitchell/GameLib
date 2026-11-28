/**
 * The legendary argv oracle (91-06, D-13): `LegendaryLibraryManager.commandToArgsArray` recorded from the
 * TypeScript before any Rust argv builder exists.
 *
 * Every case is a golden `{ fn, input, argv }` under
 * `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/<case>.json`. `input` is the
 * `LegendaryCommand` object in the insertion order the TS call site builds it (the builder walks
 * `Object.entries`, so the order is the argv order); `argv` is what the builder answered, or `{ threw }`.
 * A property the TS leaves `undefined` is absent from the JSON, as the Rust replay treats it. The paths in
 * a case are inside the fake HOME profile and are recorded as `<HOME>`.
 *
 * `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens; the default compares, so a hand edit of a golden
 * fails. This file is deleted with the TypeScript in 91.1; the goldens stay.
 */
import { mkdirSync, writeFileSync } from 'fs'
import { join } from 'path'
import { Path } from 'backend/schemas'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withLegendaryOracleProfile,
  writeOrCompareGolden
} from 'backend/testUtils/legendaryOracle/harness'
import LegendaryLibraryManager from '../../library'
import { LegendaryAppName, LegendaryPlatform } from '../../commands/base'
import type { LegendaryCommand } from '../../commands'

const SLICE = 'argv'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const ARGV_FLOOR = 1

interface CaseContext {
  /** The fake HOME of this case: every path a case names is inside it. */
  home: string
  /** A wine prefix with a `user.reg`, so `ValidWinePrefix` accepts it. */
  prefix: string
}

interface ArgvCase {
  /** The golden file name; names the TS call site it models. */
  id: string
  build: (ctx: CaseContext) => LegendaryCommand
}

const app = (name: string) => LegendaryAppName.parse(name)

const CASES: readonly ArgvCase[] = [
  {
    // games.ts install(): platform, base path, skip-dlcs, -y, then --skip-sdl without an sdlList.
    id: 'argv--install-plain',
    build: ({ home }) => ({
      subcommand: 'install',
      appName: app('Fortnite'),
      '--platform': LegendaryPlatform.parse('Windows'),
      '--base-path': Path.parse(join(home, 'Games')),
      '--skip-dlcs': true,
      '-y': true,
      '--skip-sdl': true
    })
  }
]

/** A recorded output: the argv, or the error the builder threw. */
function record(run: () => string[]): { argv: string[] } | { threw: string } {
  try {
    return { argv: run() }
  } catch (error) {
    const e = error as Error
    return { threw: `${e.name}: ${e.message}` }
  }
}

describe('legendary argv oracle: commandToArgsArray', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await withLegendaryOracleProfile((profile) => {
      const prefix = join(profile.home, 'prefix')
      mkdirSync(prefix, { recursive: true })
      writeFileSync(join(prefix, 'user.reg'), '')
      const manager = new LegendaryLibraryManager(
        createTestManagerDeps({ paths: profile.paths })
      )
      const input = c.build({ home: profile.home, prefix })
      const recorded = record(() => manager.commandToArgsArray(input))
      writeOrCompareGolden(
        SLICE,
        c.id,
        profile.normaliseValue({
          fn: 'commandToArgsArray',
          input,
          ...recorded
        })
      )
    })
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, ARGV_FLOOR)
    assertManifest(SLICE, ids, ARGV_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, ARGV_FLOOR)
  })
})
