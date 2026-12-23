/**
 * The install-info argument order, read from the real frontend wrapper and the real native manifest (REQ-34.5-10).
 *
 * This file was the game-details slice's import-graph gate (Phase 34.2 Plan 04). 98.5-11 (2026-12-22): its electron-import
 * gates read `src/backend/sidecar/*.ts` and its do-not-touch digest pinned `electronUntouched.test.ts`, all deleted with the
 * sidecar backend, so only this cross-check stays.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

describe('getInstallInfo argument order (REQ-34.5-10)', () => {
  // Moved here from `gameDetailsFlows.test.ts`, which went with the sidecar's game-details registrations (98.3-10). It
  // reads the REAL frontend wrapper and the REAL native manifest and asserts they agree on build-then-branch order.
  it('REQ-34.5-10 source-text cross-check: the wrapper forwards build before branch, and the native manifest takes build at position 3 and branch at position 4', () => {
    const wrapperSource = readFileSync(
      join(__dirname, '..', '..', 'src', 'frontend', 'helpers', 'index.ts'),
      'utf-8'
    )
    const manifest = JSON.parse(
      readFileSync(
        join(
          __dirname,
          '..',
          '..',
          'src',
          'common',
          'types',
          'ipc',
          'nativeChannels.json'
        ),
        'utf-8'
      )
    ) as { channels: Record<string, { args: { name: string }[] }> }

    // Ground truth 1: frontend/helpers/index.ts's wrapper forwards
    // (appName, runner, installPlatform, build, branch) -- build BEFORE
    // branch -- to window.api.getInstallInfo.
    const wrapperCallMatch = wrapperSource.match(
      /window\.api\.getInstallInfo\(\s*appName,\s*runner,\s*handleRunnersPlatforms\([^)]*\),\s*build,\s*branch\s*\)/
    )
    expect(wrapperCallMatch).not.toBeNull()

    // Ground truth 2: the Rust handler's manifest (the schema authority for a native channel, D-07) names position 3 `build` and
    // position 4 `branch`; `game_native.rs`'s own unit tests pin which one each position fills.
    const names = manifest.channels['getInstallInfo']?.args.map((a) => a.name)
    expect(names).toEqual([
      'appName',
      'runner',
      'installPlatform',
      'build',
      'branch'
    ])
  })
})
