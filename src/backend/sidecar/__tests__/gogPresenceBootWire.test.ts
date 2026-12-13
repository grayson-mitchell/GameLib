/**
 * Sidecar boot-time GOG presence (todo 2026-09-06-gog-presence-never-set-at-startup-and-its-keepalive-never-arms.md,
 * quick-260909-k5x), moved to Rust in 92.1-10 (D-17, 92-20).
 *
 * The 'gog-presence' boot step used to call `gogPresence.setPresence` once online (arming the TS 5-minute keep-alive) and toggled
 * presence on a `disableGOGPresence` change. Rust owns presence from boot on: the shell's boot task calls `presence::set_when_online`
 * (which arms Rust's keep-alive), the engine's online transition calls `presence::on_online`, and `RoutedHooks` sends the gog
 * launch hooks to Rust. What stays in the step is the thin `settingChanged` listener, which sends the new `disableGOGPresence`
 * value to Rust (`gogPresenceSettingChanged` -> `presence::setting_changed`) and keeps no timer.
 *
 * This file proves, in one boot each (D-08), that the TypeScript presence leg is off (no `setPresence`, no TS keep-alive, so no
 * commit has two keep-alives, T-92.1-24's presence twin) and that the listener sends the Rust frame once per change. NO
 * per-suite `jest.mock('os', ...)`: containment is `src/backend/jest.setupContainment.ts`'s. NO `expect(runOnceWhenOnline)` anywhere:
 * every assertion is on an effect that only occurs inside a callback.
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
import { RUST_GOG_PRESENCE_SETTING_CHANGED } from 'common/types/sidecarTransport'
import { bootFresh } from './helpers/sidecarHarness'

/* eslint-disable @typescript-eslint/no-require-imports */
/**
 * Boots once (D-08) in a fresh module registry. `setPresence` is spied from before the boot, so a TS presence call anywhere in the
 * boot would be counted.
 */
function bootedWorld() {
  let setPresenceSpy!: jest.SpyInstance
  const fresh = bootFresh({
    before: () => {
      require('../bootstrap')
      const gogPresence = require('../../storeManagers/gog/presence').default
      setPresenceSpy = jest
        .spyOn(gogPresence, 'setPresence')
        .mockResolvedValue(undefined)
    }
  })
  const settingChangedFrames = () =>
    fresh.frames.filter(
      (frame) =>
        frame.kind === 'rustInvoke' &&
        frame.channel === RUST_GOG_PRESENCE_SETTING_CHANGED
    )
  const change = (key: string, newValue: unknown) =>
    fresh.services.appRuntime.events.emit('settingChanged', {
      key,
      oldValue: undefined,
      newValue
    })
  return { setPresenceSpy, settingChangedFrames, change }
}
/* eslint-enable @typescript-eslint/no-require-imports */

describe("92.1-10 -- GOG presence is Rust's; the boot keeps only the disableGOGPresence listener", () => {
  it('case 1 -- a boot calls no TS presence set and sends no setting frame', () => {
    const { setPresenceSpy, settingChangedFrames } = bootedWorld()

    expect(setPresenceSpy).not.toHaveBeenCalled()
    expect(settingChangedFrames()).toHaveLength(0)
  })

  it('case 2 -- toggling disableGOGPresence sends gogPresenceSettingChanged once with the new value, and runs no TS presence', () => {
    const { setPresenceSpy, settingChangedFrames, change } = bootedWorld()

    change('disableGOGPresence', true)
    expect(settingChangedFrames().map((frame) => frame.args)).toEqual([[true]])

    change('disableGOGPresence', false)
    expect(settingChangedFrames().map((frame) => frame.args)).toEqual([
      [true],
      [false]
    ])
    expect(setPresenceSpy).not.toHaveBeenCalled()
  })

  it('case 3 -- another setting changes nothing', () => {
    const { settingChangedFrames, change } = bootedWorld()

    change('disablePlaytimeSync', true)
    change('language', 'de')

    expect(settingChangedFrames()).toHaveLength(0)
  })

  it('case 4 -- the TS presence leg is gone from the bootstrap: no helper, no call, no timer', () => {
    bootFresh()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    const bootstrap = require('../bootstrap') as Record<string, unknown>
    expect(bootstrap.setGogPresenceWhenOnline).toBeUndefined()
    const source = stripSourceComments(
      readFileSync(join(__dirname, '..', 'bootstrap.ts'), 'utf8')
    )
    expect(source).not.toMatch(/setGogPresenceWhenOnline/)
    expect(source).not.toMatch(/gogPresence\.setPresence/)
    // The one TS presence call left is the quit-time delete, which 92.1-11 moves to Rust's exit drain.
    expect(source.match(/gogPresence\./g)).toHaveLength(1)
    expect(source).toMatch(/gogPresence\.deletePresence/)
    expect(source).toMatch(/gogPresenceSettingChanged/)
    expect(source).not.toMatch(/setInterval/)
  })
})
