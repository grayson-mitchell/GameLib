/**
 * Sidecar boot-time GOG presence (todo 2026-09-06-gog-presence-never-set-at-startup-and-its-keepalive-never-arms.md,
 * quick-260909-k5x), moved to Rust in 92.1-10 (D-17, 92-20) and 98.1-05.
 *
 * Rust owns presence from boot on: the shell's boot task calls `presence::set_when_online` (which arms Rust's keep-alive), the
 * engine's online transition calls `presence::on_online`, and `RoutedHooks` sends the gog launch hooks to Rust. The last TS
 * part, the `disableGOGPresence` listener, left with 98.1-05: the settings write itself runs `presence::setting_changed`
 * (`settings_native::apply_setting`, pinned by its `cargo test`).
 *
 * This file proves, in one boot each (D-08), that a toggle leaves the sidecar as one `settings_set` call and no presence frame,
 * and that the TypeScript presence leg is gone from the bootstrap source. NO per-suite `jest.mock('os', ...)`: containment is
 * `src/backend/jest.setupContainment.ts`'s.
 */

// ── axios — never a real network call (initOnlineMonitor()'s pingSites() runs during init()) ─
jest.mock('axios', () => ({
  __esModule: true,
  default: {
    head: jest.fn(() => Promise.resolve({ status: 200 })),
    get: jest.fn(),
    create: jest.fn(() => ({ get: jest.fn(), head: jest.fn() }))
  }
}))

// ── Imports (after mocks) ────────────────────────────────────────────────────
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import { bootFresh, writeSend } from './helpers/sidecarHarness'

/* eslint-disable @typescript-eslint/no-require-imports */
/** Boots once (D-08) in a fresh module registry, with the writer answering as the shell does. */
function bootedWorld() {
  const fresh = bootFresh({
    before: () => {
      require('../bootstrap')
    },
    rustAnswers: { settings_set: () => true }
  })
  const rustChannels = (match: RegExp) =>
    fresh.frames
      .filter(
        (frame) =>
          frame.kind === 'rustInvoke' && match.test(String(frame.channel))
      )
      .map((frame) => [frame.channel, frame.args])
  return { input: fresh.input, rustChannels }
}
/* eslint-enable @typescript-eslint/no-require-imports */

const settle = () => new Promise((resolve) => setImmediate(resolve))

describe("98.1-05 -- GOG presence is Rust's, the disableGOGPresence change included", () => {
  it('case 1 -- a boot sends no settings write and no presence frame', async () => {
    const { rustChannels } = bootedWorld()
    await settle()

    expect(rustChannels(/^settings_|^gog_presence/)).toEqual([])
  })

  it('case 2 -- toggling disableGOGPresence is one settings_set call and nothing else for presence', async () => {
    const { input, rustChannels } = bootedWorld()

    writeSend(input, 'toggle-1', 'setSetting', [
      { appName: 'default', key: 'disableGOGPresence', value: true }
    ])
    await settle()
    await settle()

    expect(rustChannels(/^settings_|^gog_presence/)).toEqual([
      [
        'settings_set',
        [{ appName: 'default', key: 'disableGOGPresence', value: true }]
      ]
    ])
  })

  it('case 3 -- the TS presence leg is gone from the bootstrap: no listener, no helper, no timer', () => {
    bootFresh()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const bootstrap = require('../bootstrap') as Record<string, unknown>
    expect(bootstrap.setGogPresenceWhenOnline).toBeUndefined()
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'bootstrap.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setGogPresenceWhenOnline/)
    expect(source).not.toMatch(/gogPresence/)
    expect(source).not.toMatch(/settingChanged/)
    expect(source).not.toMatch(/deletePresence/)
    expect(source).not.toMatch(/setInterval/)
  })
})
