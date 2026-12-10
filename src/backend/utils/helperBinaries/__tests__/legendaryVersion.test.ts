import {
  createScriptedRunner,
  type ScriptStep
} from 'backend/testUtils/scriptedRunner'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { getLegendaryBin } from 'backend/utils'
import { join } from 'path'
import { getLegendaryVersion } from '../index'

// The probe path is derived, never spawned: the runner is scripted. The Epic library manager is the Rust-fed router (91.2-11) and
// has no command runner, so the probe runs the binary itself, as comet's does.
const cfg = {
  config: createTestGlobalConfig(),
  paths: createTestAppPaths('/fake/root')
}
const bin = getLegendaryBin(cfg)
const CMD = join(bin.dir, bin.bin)

describe('getLegendaryVersion', () => {
  it('reads the version and codename from legendary --version and bounds the probe at 5 s', async () => {
    const runner = createScriptedRunner([
      {
        cmd: CMD,
        argv: ['--version'],
        result: {
          stdout: 'legendary version "0.20.33", codename "Undue Alarm"\n'
        }
      }
    ])
    expect(await getLegendaryVersion({ runner, ...cfg })).toBe(
      '0.20.33 Undue Alarm'
    )
    expect(runner.calls[0]?.opts).toMatchObject({ timeoutMs: 5000 })
  })

  it('is invalid on a spawn error, a timeout, a non-zero exit and output it cannot read', async () => {
    const cases: ScriptStep[] = [
      { cmd: CMD, argv: ['--version'], error: { code: 'ENOENT' } },
      {
        cmd: CMD,
        argv: ['--version'],
        result: { timedOut: true, code: null, signal: 'SIGKILL' }
      },
      { cmd: CMD, argv: ['--version'], result: { code: 1, stdout: 'x' } },
      { cmd: CMD, argv: ['--version'], result: { stdout: 'nonsense' } }
    ]
    for (const scripted of cases) {
      const runner = createScriptedRunner([scripted])
      expect(await getLegendaryVersion({ runner, ...cfg })).toBe('invalid')
    }
  })
})
