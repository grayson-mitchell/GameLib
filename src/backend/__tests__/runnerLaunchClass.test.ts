/**
 * Which runner spawns are Game class (Phase 88.2, 88.2-21, D-05, T-88.2-29). A game outlives GameLib's helpers, so Rust spawns
 * it as `SpawnClass::Game` (never reaped at exit); every other runner spawn (installs, auth, lists, the Steam bridge) stays
 * Helper. No launch spawn in the manager code says so any more: every runner's launch is Rust's funnel (Epic's since 91.1, its TypeScript
 * `launch()` deleted in 91.2-14; GOG's `gog/games.ts` in 92.1-16; sideload's `launchGame` in `storeManagerCommon/games.ts` in
 * 92.3-16; nile's `launch()` in `nile/games.ts` in 92.3-18). The adapter still carries `spawnClass` for the Rust-side callers.
 *
 * Two kinds of proof, because a manager's `launch()` cannot be driven without a launcher, a prefix and a game:
 * - behaviour: the real runner adapter, over a fake `requestRustInvoke`, sends `spawnClass: 'game'` on
 *   `launch_wine_command` when the caller sets it and `helper` when it does not, and every request passes the same zod
 *   schema the sidecar checks before the frame is written;
 * - source: no call in the manager code names the class.
 */
import {
  mkdtempSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync
} from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { rustInvokeArgs } from 'common/types/ipc/rustInvoke'
import { RUST_LAUNCH_WINE_COMMAND } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { createRunnerStreams } from 'backend/runnerStream'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import type { GameSettings } from 'common/types'

import { createRunnerAdapter } from '../runnerAdapter'

const RESULT = { stdout: '', stderr: '' }

function rig() {
  const invokes: Array<{ channel: string; args: unknown[] }> = []
  const deps = {
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      invokes.push({ channel, args })
      return Promise.resolve(RESULT)
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
  const adapter = createRunnerAdapter({
    ...deps,
    streams: createRunnerStreams({ kill: () => Promise.resolve(true) }),
    flushLogs: () => Promise.resolve()
  })
  return { adapter, invokes }
}

describe('the runner adapter carries the spawn class (D-05)', () => {
  it('sends spawnClass game on launch_wine_command for a game launch, and helper for any other wine command', async () => {
    const r = rig()
    const gameSettings = { winePrefix: '/p' } as GameSettings
    await r.adapter.runWineCommand({
      commandParts: ['/games/x.exe'],
      gameSettings,
      wait: true,
      options: { trackKey: 'x', spawnClass: 'game' }
    })
    await r.adapter.runWineCommand({
      commandParts: ['/games/setup.exe'],
      gameSettings,
      wait: true,
      options: { trackKey: 'x' }
    })
    const [launch, setup] = r.invokes
    expect(launch?.channel).toBe(RUST_LAUNCH_WINE_COMMAND)
    expect(
      rustInvokeArgs[RUST_LAUNCH_WINE_COMMAND].parse(launch?.args)[0].spawnClass
    ).toBe('game')
    expect(
      rustInvokeArgs[RUST_LAUNCH_WINE_COMMAND].parse(setup?.args)[0].spawnClass
    ).toBe('helper')
  })
})

const MANAGERS = join(__dirname, '..', 'storeManagers')

/** Every non-test `.ts` file under `dir`. */
function walk(dir: string): string[] {
  const out: string[] = []
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) {
      if (name === '__tests__') continue
      out.push(...walk(path))
    } else if (name.endsWith('.ts') && !name.endsWith('.test.ts')) {
      out.push(path)
    }
  }
  return out
}

/**
 * The walk reads 110 non-test files under storeManagers/ (2026-12-17). The floor sits below that so a deletion does not trip it, and
 * well above zero so a mis-rooted or empty walk cannot pass the empty-counts check (92.3 WR-10).
 */
// 98.3-12 (2026-12-21): 90 -> 86, the TS 32-bit recovery is deleted with its tests; measured 86.
// 98.3-13 (2026-12-21): 86 -> 76, the TS bridge install route is deleted with its tests; measured 76.
// 98.3-14 (2026-12-21): 76 -> 72, the session shim's lease side (`leaseClient.ts`, `sessionTypes.ts`, `steamCmTypes.ts`, `signInFrames.ts`) is deleted; measured 72.
// 98.3-16 (2026-12-21): 72 -> 67, `bridge/bridgeVerdict.ts`, `bridge/bridgeRoute.ts`, `library/acfState.ts` and `bridgeBottleLifecycle.ts` are deleted; measured 67.
// 98.4-06 (2026-12-21): 67 -> 65, `session/bridgeShims.ts` and `session/bridgeReplies.ts` are deleted; measured 65.
const MANAGER_FILES_FLOOR = 44 // 65 -> 44 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 44)

/** The files under `root` that name `spawnClass` outside comments, with the count of each, and how many files were read. */
function spawnClassCounts(root: string): {
  files: number
  counts: Record<string, number>
} {
  const files = walk(root)
  const counts: Record<string, number> = {}
  for (const file of files) {
    const found = stripSourceComments(readFileSync(file, 'utf8')).match(
      /spawnClass/g
    )
    if (found) counts[file.slice(root.length + 1)] = found.length
  }
  return { files: files.length, counts }
}

describe('no other call sets the game class (T-88.2-29)', () => {
  it('no manager file names spawnClass: no launch, install, auth, list or bridge call does', () => {
    const { files, counts } = spawnClassCounts(MANAGERS)
    assertAtOrAboveFloor(
      'runnerLaunchClass storeManagers walk',
      files,
      MANAGER_FILES_FLOOR
    )
    expect(counts).toEqual({})
  })

  it('the scan can fail: a planted manager file that names spawnClass is counted, and an empty walk is below the floor', () => {
    const root = mkdtempSync(join(tmpdir(), 'runner-launch-class-'))
    try {
      mkdirSync(join(root, 'planted'))
      writeFileSync(
        join(root, 'planted', 'games.ts'),
        "// spawnClass in a comment is not counted\nrun({ spawnClass: 'game' })\n"
      )
      writeFileSync(join(root, 'planted', 'games.test.ts'), 'spawnClass\n')
      const planted = spawnClassCounts(root)
      expect(planted.counts).toEqual({ [join('planted', 'games.ts')]: 1 })
      expect(() =>
        assertAtOrAboveFloor('planted walk', planted.files, MANAGER_FILES_FLOOR)
      ).toThrow(/below the floor/)
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  })
})
