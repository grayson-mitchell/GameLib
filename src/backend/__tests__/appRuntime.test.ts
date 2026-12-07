/**
 * 66.4-17: the boot-owned app runtime. Two runtimes share nothing (event bus); the frontend-ready flag flips once per
 * instance; construction arms nothing. 90.2-25: the launch single-flight glue left the runtime with its last caller (the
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
    b.events.on('languageChanged', onB)
    a.events.emit('languageChanged')
    expect(onB).not.toHaveBeenCalled()
    b.events.emit('languageChanged')
    expect(onB).toHaveBeenCalledTimes(1)
  })

  it('carries the typed progress and status events on one bus', () => {
    const { events } = createTestAppRuntime()
    const onProgress = jest.fn()
    events.on('progressUpdate-app', onProgress)
    const status = { appName: 'app', runner: 'gog' } as unknown as GameStatus
    events.emit('progressUpdate-app', status)
    expect(onProgress).toHaveBeenCalledWith(status)
  })

  it('the frontend-ready flag flips once per instance', () => {
    const a = createTestAppRuntime()
    const b = createTestAppRuntime()
    expect(a.protocol.isFrontendReady()).toBe(false)
    a.protocol.markFrontendReady()
    a.protocol.markFrontendReady()
    expect(a.protocol.isFrontendReady()).toBe(true)
    expect(b.protocol.isFrontendReady()).toBe(false)
  })
})
