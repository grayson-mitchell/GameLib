import { defined } from '../fixtures/indexed'
import { channelSchemas } from '../../../src/common/types/ipc/channelSchemas'
import {
  testStubsAsyncArgs,
  testStubsSyncArgs
} from '../../../src/common/types/ipc/testStubs'
import {
  windowAsyncArgs,
  windowSyncArgs
} from '../../../src/common/types/ipc/window'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from '../../testUtils/ipcSchemaFixtures'

const noArgs = { valid: [[]], invalid: [['x']] }

// 98-09: the mainProcess domain is gone: `set-connectivity-online` and `get-connectivity-status` are native `app-shell` channels (their
// vectors are in `nativeChannels.json`, with `getSignInProbeOutcomes` of 92.3-14).
const winSync: FixtureTable<typeof windowSyncArgs> = {
  setZoomFactor: {
    valid: [['1.25'], ['1']],
    invalid: [[], [1], ['1'.repeat(33)]]
  },
  minimizeWindow: noArgs,
  maximizeWindow: noArgs,
  unmaximizeWindow: noArgs,
  closeWindow: noArgs,
  setFullscreen: { valid: [[true], [false]], invalid: [[], ['yes']] }
}
const winAsync: FixtureTable<typeof windowAsyncArgs> = {
  isFullscreen: noArgs,
  isFrameless: noArgs,
  isMaximized: noArgs,
  isMinimized: noArgs
}
const stubsSync: FixtureTable<typeof testStubsSyncArgs> = {
  createNewWindow: {
    valid: [['https://www.protondb.com/app/220']],
    invalid: [[], [''], ['not a url'], [1]]
  },
  clearDMFinished: noArgs
  // 98-09: `connectivity-changed` is a native `app-shell` send; its vectors are in `nativeChannels.json`.
}
const stubsAsync: FixtureTable<typeof testStubsAsyncArgs> = {
  updateAll: noArgs,
  gamepadAction: {
    valid: [[{ action: 'tab' }], [{ action: 'leftClick', metadata: { x: 1 } }]],
    invalid: [[]]
  }
}

describe('window / testStubs schemas', () => {
  expectFixtureCoverage(windowSyncArgs, winSync)
  expectFixtureCoverage(windowAsyncArgs, winAsync)
  expectFixtureCoverage(testStubsSyncArgs, stubsSync)
  expectFixtureCoverage(testStubsAsyncArgs, stubsAsync)
  runFixtureTable(windowSyncArgs, winSync)
  runFixtureTable(windowAsyncArgs, winAsync)
  runFixtureTable(testStubsSyncArgs, stubsSync)
  runFixtureTable(testStubsAsyncArgs, stubsAsync)

  it('tags window / preload-served channels as local', () => {
    for (const k of [
      ...Object.keys(windowSyncArgs),
      ...Object.keys(windowAsyncArgs),
      'createNewWindow',
      'clearDMFinished',
      'updateAll',
      'gamepadAction'
    ]) {
      expect(defined(channelSchemas[k], k).caller).toBe('local')
    }
    // 98-09: the renderer's two connectivity sends are native `app-shell` channels; `connectivity-changed` survives in `channelSchemas` only as
    // the backend -> renderer push (typing-only, never parsed), and `set-connectivity-online` has no sidecar schema at all.
    expect(
      defined(channelSchemas['connectivity-changed'], 'connectivity-changed')
        .kind
    ).toBe('push')
    expect(channelSchemas['set-connectivity-online']).toBeUndefined()
  })
})
