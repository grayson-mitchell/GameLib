/**
 * Instance state of the app-shell registration (66.4-16, D-05): the one-shot guard belongs to one instance, and a second
 * instance starts clean. The tray colour timer went with `changeTrayColor` (98.1-09, native) and the wake-lock ids with
 * `lock` and `unlock` (98-05).
 */
import { createAppShellState } from '../appShellFlowRegistration'

describe('createAppShellState', () => {
  it('claims the boot work once per instance', () => {
    const a = createAppShellState()
    expect(a.claimFrontendReadyBootWork()).toBe(true)
    expect(a.claimFrontendReadyBootWork()).toBe(false)
    const b = createAppShellState()
    expect(b.claimFrontendReadyBootWork()).toBe(true)
  })
})
