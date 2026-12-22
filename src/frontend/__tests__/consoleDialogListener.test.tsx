/**
 * Source gate: a boot on a `/console` route must register the dialog listener.
 *
 * `DialogHandler` is the only caller of `markDialogListenerRegistered`, and the boot waits
 * `DIALOG_LISTENER_WAIT_MS` (10 s) on it before `frontendReady`. `Root()` used to render it
 * in the normal branch only, so a boot or reload on `/console` stalled ten seconds and then
 * flushed held dialogs (a deep-link confirmation, a boot warning) into a page with no listener
 * (review warning WR-01).
 *
 * WHAT THIS CAN AND CANNOT SEE. It reads `App.tsx`'s source and splits `Root()`'s render at
 * the `isConsoleMode ? (...) : (...)` ternary; it does not mount the tree. The frontend jest
 * project has no jsdom, importing `App.tsx` starts every lazy route import at module load, and
 * the `jestMock` ratchet has no headroom for the dozens of mocks a real render would need. It
 * convicts removing the dialog host from either branch, and adding the nav shell or the other
 * hosts to the console branch; it is blind to a `DialogHandler` that renders but never
 * registers (that is `DialogHandler`'s own concern, and the live gate re-checks it in 98.5-26).
 */
import { readFileSync } from 'fs'
import { join } from 'path'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'

const REPO_ROOT = join(__dirname, '..', '..', '..')

const appSource = stripSourceComments(
  readFileSync(join(REPO_ROOT, 'src/frontend/App.tsx'), 'utf8')
)

/** Splits the JSX ternary into the console branch and the normal branch. */
function splitBranches(source: string): {
  consoleBranch: string
  normalBranch: string
} {
  const start = source.indexOf('isConsoleMode ? (')
  const mid = source.indexOf(') : (', start)
  const end = source.indexOf('</StoreEmbedSuppressionProvider>', mid)
  if (start < 0 || mid < 0 || end < 0) {
    throw new Error('Root()`s isConsoleMode ternary was not found in App.tsx')
  }
  return {
    consoleBranch: source.slice(start, mid),
    normalBranch: source.slice(mid, end)
  }
}

const count = (haystack: string, needle: string): number =>
  haystack.split(needle).length - 1

describe('a boot on /console registers the dialog listener', () => {
  const { consoleBranch, normalBranch } = splitBranches(appSource)

  it('renders DialogHandler in the console branch, beside the Outlet', () => {
    expect(count(consoleBranch, '<DialogHandler />')).toBe(1)
    expect(consoleBranch).toMatch(/<DialogHandler \/>\s*<Outlet \/>/)
  })

  it('still renders DialogHandler exactly once in the normal branch', () => {
    expect(count(normalBranch, '<DialogHandler />')).toBe(1)
  })

  it('adds only the dialog host to the console branch', () => {
    for (const host of [
      'NavShell',
      'TourProvider',
      'AppNoticeStack',
      'OfflineMessage',
      'InstallGameWrapper',
      'ControllerHints'
    ]) {
      expect(consoleBranch).not.toContain(`<${host}`)
    }
    expect(normalBranch).toContain('<NavShell />')
  })

  it('consumes the start-in-console setting from Root', () => {
    expect(appSource).toMatch(/from '\.\/state\/consoleModeBoot'/)
    expect(appSource).toMatch(/startInConsoleOnce\(/)
  })

  // Negative control: the splitter must be shown telling the branches apart, or a green run
  // proves nothing.
  it('the splitter can actually convict a console branch with no dialog host', () => {
    const broken =
      'isConsoleMode ? (<main><Outlet /></main>) : (<DialogHandler />)</StoreEmbedSuppressionProvider>'
    const parts = splitBranches(broken)
    expect(count(parts.consoleBranch, '<DialogHandler />')).toBe(0)
    expect(count(parts.normalBranch, '<DialogHandler />')).toBe(1)
  })
})
