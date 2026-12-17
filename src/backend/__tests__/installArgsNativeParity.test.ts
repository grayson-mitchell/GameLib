/**
 * Phase 93 (93-08, D-10): the zod half of the install-argument parity proof. The shell's native validators
 * (`src-tauri/src/downloads_native.rs`) run the same case file and must give the same verdict on every case, so a case
 * added here is a case added to both sides.
 */
import { readFileSync } from 'fs'
import path from 'path'

import { installAsyncArgs } from 'common/types/ipc/install'

interface Case {
  name: string
  channel: 'install' | 'updateGame'
  valid: boolean
  args: unknown[]
}

const cases = JSON.parse(
  readFileSync(
    path.join(__dirname, '../../common/__fixtures__/installArgsCases.json'),
    'utf8'
  )
) as Case[]

describe('install argument schemas over the shared case file', () => {
  it('holds cases for both channels, accepting and rejecting', () => {
    for (const channel of ['install', 'updateGame']) {
      for (const valid of [true, false]) {
        expect(
          cases.some((c) => c.channel === channel && c.valid === valid)
        ).toBe(true)
      }
    }
    expect(cases.length).toBeGreaterThanOrEqual(20)
  })

  it('names each case once', () => {
    const names = cases.map((c) => c.name)
    expect(new Set(names).size).toBe(names.length)
  })

  it.each(cases)('$name', ({ channel, valid, args }) => {
    expect(installAsyncArgs[channel].safeParse(args).success).toBe(valid)
  })
})
