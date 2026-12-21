/**
 * 66.4-17: the boot-owned app runtime. Two runtimes share nothing (event bus); construction arms nothing. 98.4-08: the frontend-ready flag
 * is Rust's, and its case left with `protocol.ts`. 90.2-25: the launch single-flight glue left the runtime with its last caller (the
 * table is Rust's, and so is every launch that enters it), and its cases with it. (The CrossOver index fetch layer and memo it once held are
 * Rust's, 86-19, and their cases moved with the TS module, 86-24.)
 */
import * as logger from 'backend/logger'

import { createTestAppRuntime } from 'backend/testUtils/testAppRuntime'
import type { GameStatus } from 'common/types'

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
})
afterEach(() => {
  jest.restoreAllMocks()
  jest.useRealTimers()
})

describe('createAppRuntime', () => {
  it('construction arms no timer and adds no listener', () => {
    jest.useFakeTimers()
    const runtime = createTestAppRuntime()
    expect(jest.getTimerCount()).toBe(0)
    expect(runtime.events.eventNames()).toEqual([])
  })

  it('two runtimes have independent event buses', () => {
    const a = createTestAppRuntime()
    const b = createTestAppRuntime()
    const onB = jest.fn()
    b.events.on('recentGamesChanged', onB)
    a.events.emit('recentGamesChanged', [])
    expect(onB).not.toHaveBeenCalled()
    b.events.emit('recentGamesChanged', [])
    expect(onB).toHaveBeenCalledTimes(1)
  })

  it('carries the typed status event on the bus', () => {
    const { events } = createTestAppRuntime()
    const onStatus = jest.fn()
    events.on('gameStatusUpdate', onStatus)
    const status = { appName: 'app', runner: 'gog' } as unknown as GameStatus
    events.emit('gameStatusUpdate', status)
    expect(onStatus).toHaveBeenCalledWith(status)
  })
})
