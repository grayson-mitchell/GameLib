import type { Status } from 'common/types'

/**
 * quick/261220-gsz: the shortest a Stop click keeps the play button disabled.
 * The button that reads Stop re-renders as Play as soon as the stop lands, so
 * without a floor the second click of a double-click relaunches the game. The
 * default double-click interval on macOS and Windows is 500 ms; this adds a
 * margin.
 */
export const STOP_CLICK_FLOOR_MS = 600

/**
 * quick/261220-gsz: the longest a Stop click keeps the button disabled. A stop
 * that never lands must not leave a running game with no working Stop.
 */
export const STOP_CLICK_CEILING_MS = 15_000

/**
 * quick/261220-gsz: whether a rendered status shows that a stop landed. Stop is
 * only offered while `playing`, and a stop ends in `done`, `installed`,
 * `syncing-saves` or `error`, so anything else counts.
 */
export function releasesStopClicked(status: Status | undefined): boolean {
  return status !== 'playing'
}

/** quick/261220-gsz: GamePage's guard against a double-click on Stop relaunching. */
export interface StopClickLatch {
  /** A Stop click. Ignored while already held, so the first click's time stands. */
  hold: () => void
  /** The stop landed. Ends the hold, but not before the floor has passed. */
  release: () => void
  /** True from the click until the hold ends. A click in that window does nothing. */
  isHeld: () => boolean
  /** Ends the hold now, for a page that is going away. */
  cancel: () => void
}

/**
 * quick/261220-gsz: a Stop-side latch beside `playClickedLatch.ts`. It owns its
 * timers so the floor and the ceiling are testable without a DOM; `onChange`
 * mirrors the held flag into React state.
 */
export function createStopClickLatch(
  onChange: (held: boolean) => void,
  now: () => number = Date.now
): StopClickLatch {
  let held = false
  let heldAt = 0
  let ceiling: ReturnType<typeof setTimeout> | undefined
  let floor: ReturnType<typeof setTimeout> | undefined

  function end() {
    if (!held) return
    held = false
    clearTimeout(ceiling)
    clearTimeout(floor)
    ceiling = undefined
    floor = undefined
    onChange(false)
  }

  return {
    hold() {
      if (held) return
      held = true
      heldAt = now()
      ceiling = setTimeout(end, STOP_CLICK_CEILING_MS)
      onChange(true)
    },
    release() {
      if (!held || floor !== undefined) return
      const wait = Math.max(0, heldAt + STOP_CLICK_FLOOR_MS - now())
      if (wait === 0) {
        end()
        return
      }
      floor = setTimeout(end, wait)
    },
    isHeld: () => held,
    cancel: end
  }
}
