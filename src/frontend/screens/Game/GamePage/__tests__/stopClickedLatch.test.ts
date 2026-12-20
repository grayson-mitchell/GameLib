// quick/261220-gsz. In the 96.2 live test, a double-click on the game page's
// Stop button relaunched bridged game 1297900: the kill reply landed, the same
// button re-rendered as an enabled Play, and the second click launched
// (`steamlaunch_stop` -> `steambridge_session_stop` -> `steamlaunch_play`).
//
// The "two clicks on Stop" proof is split in three because the frontend jest
// project has no jsdom/renderHook: (1) here, the latch still reports held at
// the second click's time even after the stop landed; (2) a source pin below
// shows handlePlay returns on isHeld() before sendKill and launch; (3)
// components/__tests__/MainButton.stopClick.test.tsx shows the play button is
// disabled in the flipped state, so a browser never dispatches the click.
import { readFileSync } from 'fs'
import { resolve } from 'path'
import type { Status } from 'common/types'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  createStopClickLatch,
  releasesStopClicked,
  STOP_CLICK_CEILING_MS,
  STOP_CLICK_FLOOR_MS
} from '../stopClickedLatch'

describe('createStopClickLatch', () => {
  let onChange: jest.Mock<void, [boolean]>

  beforeEach(() => {
    jest.useFakeTimers()
    onChange = jest.fn()
  })

  afterEach(() => {
    jest.useRealTimers()
  })

  const changes = () => onChange.mock.calls.map(([held]) => held)

  it('uses a 600 ms floor and a 15 s ceiling', () => {
    expect(STOP_CLICK_FLOOR_MS).toBe(600)
    expect(STOP_CLICK_CEILING_MS).toBe(15_000)
  })

  it('holds through the second click of a double-click, although the stop already landed', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    expect(latch.isHeld()).toBe(true)
    expect(changes()).toEqual([true])

    jest.advanceTimersByTime(50)
    latch.release() // the kill settled, the status flipped

    jest.advanceTimersByTime(150) // t=200: the second click
    expect(latch.isHeld()).toBe(true)
    jest.advanceTimersByTime(399) // t=599
    expect(latch.isHeld()).toBe(true)
    jest.advanceTimersByTime(1) // t=600
    expect(latch.isHeld()).toBe(false)
    expect(changes()).toEqual([true, false])
  })

  it('releases at once when the stop lands after the floor', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    jest.advanceTimersByTime(1000)
    latch.release()
    jest.advanceTimersByTime(0)
    expect(latch.isHeld()).toBe(false)
    expect(changes()).toEqual([true, false])
  })

  it('lets go at the ceiling when the stop never lands', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    jest.advanceTimersByTime(14_999)
    expect(latch.isHeld()).toBe(true)
    jest.advanceTimersByTime(1)
    expect(latch.isHeld()).toBe(false)
    expect(changes()).toEqual([true, false])
  })

  it('keeps the first click time when held again', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    jest.advanceTimersByTime(300)
    latch.hold()
    jest.advanceTimersByTime(100) // t=400
    latch.release()
    jest.advanceTimersByTime(200) // t=600, not 900
    expect(latch.isHeld()).toBe(false)
    expect(changes()).toEqual([true, false])
  })

  it('ends the hold once for two releases', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    latch.release()
    latch.release()
    jest.advanceTimersByTime(STOP_CLICK_CEILING_MS)
    latch.release()
    expect(changes()).toEqual([true, false])
  })

  it('cancel() ends a hold now and leaves no timer behind', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    latch.release()
    latch.cancel()
    expect(latch.isHeld()).toBe(false)
    expect(changes()).toEqual([true, false])
    expect(jest.getTimerCount()).toBe(0)
    jest.advanceTimersByTime(STOP_CLICK_CEILING_MS)
    expect(changes()).toEqual([true, false])
  })

  it('cancel() does nothing when not held', () => {
    const latch = createStopClickLatch(onChange)
    latch.cancel()
    expect(onChange).not.toHaveBeenCalled()
  })

  it('can be held again after it let go', () => {
    const latch = createStopClickLatch(onChange)
    latch.hold()
    latch.cancel()
    latch.hold()
    expect(latch.isHeld()).toBe(true)
    jest.advanceTimersByTime(STOP_CLICK_CEILING_MS)
    expect(changes()).toEqual([true, false, true, false])
  })
})

describe('releasesStopClicked', () => {
  it('keeps the latch while the game still renders as playing', () => {
    expect(releasesStopClicked('playing')).toBe(false)
  })

  it.each(['done', 'error', 'installed', 'syncing-saves', undefined] as Array<
    Status | undefined
  >)('releases on %s', (s) => {
    expect(releasesStopClicked(s)).toBe(true)
  })
})

describe('GamePage and MainButton call sites', () => {
  const read = (...parts: string[]) =>
    stripSourceComments(
      readFileSync(resolve(__dirname, '..', ...parts), 'utf8')
    )
  const page = read('index.tsx')
  const handlePlay = page.slice(
    page.indexOf('async function handlePlay('),
    page.indexOf('async function handleInstall(')
  )

  it('imports the latch', () => {
    for (const name of ['createStopClickLatch', 'releasesStopClicked']) {
      expect(page).toMatch(
        new RegExp(
          `import\\s*\\{[^}]*\\b${name}\\b[^}]*\\}\\s*from\\s*'\\./stopClickedLatch'`
        )
      )
    }
  })

  it('handlePlay returns while the latch is held, before it can kill or launch', () => {
    const guard = handlePlay.search(/isHeld\(\)\s*\)\s*\{?\s*return/)
    expect(guard).toBeGreaterThan(-1)
    expect(guard).toBeLessThan(handlePlay.indexOf('sendKill('))
    expect(guard).toBeLessThan(handlePlay.indexOf('await launch('))
  })

  it('holds before the kill and releases in a finally after it', () => {
    expect(handlePlay).toMatch(
      /\.hold\(\)\s*try\s*\{[^}]*\bsendKill\([^}]*\}\s*finally\s*\{[^}]*\.release\(\)/
    )
  })

  it('releases on status, cancels on page change and passes the flag down', () => {
    expect(page).toContain('releasesStopClicked(status)')
    expect(page).toContain('.cancel()')
    expect(page).toContain('stopping={stopClicked}')
  })

  it('leaves the Play-side latch as it was', () => {
    expect(page).toContain('releasesPlayClicked(status)')
    expect(handlePlay).toMatch(
      /try\s*\{\s*await launch\([\s\S]*?\}\s*finally\s*\{\s*setPlayClicked\(false\)/
    )
  })

  it('MainButton disables the play button while stopping', () => {
    const button = read('components', 'MainButton.tsx')
    const initialiser = button.slice(
      button.indexOf('const disabledPlayButtons ='),
      button.indexOf('const disabledInstallButtons =')
    )
    expect(initialiser).toMatch(/\bstopping\s*\|\|/)
  })
})
