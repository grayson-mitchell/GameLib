/**
 * 66.4-09: the Steam install runtime holds per-instance state. Construction arms no timer. The shared-redist lock
 * left with the TS runner (95.1-19; `gamelib-steaminstall::redist_locks`). The appinfo order tap and the depot job registry left with depot/ and depotRust/ (90.1-26).
 */
import * as logger from 'backend/logger'
import { createSteamInstallRuntime } from '../steamInstallRuntime'

describe('createSteamInstallRuntime', () => {
  beforeEach(() => {
    // invokeSteamPoll logs the channel; no writer is initialised in a unit test.
    jest.spyOn(logger, 'logDebug').mockImplementation(() => undefined)
  })
  afterEach(() => jest.restoreAllMocks())

  it('arms no timer at construction', () => {
    jest.useFakeTimers()
    try {
      createSteamInstallRuntime()
      expect(jest.getTimerCount()).toBe(0)
    } finally {
      jest.useRealTimers()
    }
  })
})
