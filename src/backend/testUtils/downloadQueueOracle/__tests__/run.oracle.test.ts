/**
 * The `run` golden family (93-06, D-11): what one queue element's run does, from the real
 * TypeScript `installQueueElement` / `updateQueueElement`. Every case goes through the queue, so a
 * recording includes the queue's own notification, finished row and removal. Recorded with
 * `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1`, compared otherwise.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  ensureDeltas,
  goldenOptions,
  runQueueScenario,
  type QueueScenario
} from '../harness'

const FAMILY = 'run'
const OPTIONS = goldenOptions()
const FLOOR = 21

function element(
  type: 'install' | 'update',
  appName: string,
  runner: string,
  params: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    type,
    addToQueueTime: 1000,
    startTime: 0,
    endTime: 0,
    params: {
      appName,
      runner,
      path: '{home}/games',
      platformToInstall: 'osx',
      gameInfo: { app_name: appName, title: `Title of ${appName}`, runner },
      ...params
    }
  }
}

const install = (
  appName: string,
  runner: string,
  params: Record<string, unknown> = {}
) =>
  ({
    do: 'enqueue',
    element: element('install', appName, runner, params)
  }) as const
const update = (
  appName: string,
  runner: string,
  params: Record<string, unknown> = {}
) =>
  ({
    do: 'enqueue',
    element: element('update', appName, runner, params)
  }) as const
const settle = (appName: string, resolve: Record<string, unknown>) =>
  ({ do: 'settle', appName, result: { resolve } }) as const
const fail = (appName: string, message: string, isTimeout?: true) =>
  ({
    do: 'settle',
    appName,
    result: { reject: { message, ...(isTimeout ? { isTimeout } : {}) } }
  }) as const
const info = { do: 'info' } as const
const epicDown = { launch_epic_service_offline: [{ resolve: true }] }

const CASES: Record<string, QueueScenario> = {
  // No status, no start toast and no runner call: the run is an error before it begins.
  install_offline: {
    seed: null,
    online: false,
    steps: [install('a', 'gog'), info]
  },

  install_epic_outage: {
    seed: null,
    rust: epicDown,
    steps: [install('a', 'legendary'), info]
  },

  // A manifest left by an earlier gogdl run is deleted before the install; another game's stays.
  install_gog_manifest_removed: {
    seed: null,
    files: [
      'appFolder/gogdlConfig/heroic_gogdl/manifests/a',
      'appFolder/gogdlConfig/heroic_gogdl/manifests/other'
    ],
    steps: [install('a', 'gog'), settle('a', { status: 'done' }), info]
  },

  install_done_toast: {
    seed: null,
    steps: [
      install('a', 'nile', {
        path: "{home}/games/it's here",
        sdlList: ['', 'voice_de'],
        installLanguage: 'de-DE',
        build: '42',
        branch: 'beta'
      }),
      { do: 'advance', ms: 5000 },
      settle('a', { status: 'done' }),
      info
    ]
  },

  // The failure reason of a non-Steam run is logged only: no dialog, no stop().
  install_error_failed: {
    seed: null,
    steps: [
      install('a', 'gog'),
      settle('a', { status: 'error', error: 'disk full' }),
      info
    ]
  },

  install_abort_paused: {
    seed: null,
    steps: [
      install('a', 'gog'),
      { do: 'pause' },
      settle('a', { status: 'abort' }),
      info
    ]
  },

  // The runner answers abort with nobody having pressed pause.
  install_abort_canceled: {
    seed: null,
    steps: [install('a', 'gog'), settle('a', { status: 'abort' }), info]
  },

  install_steam_error_sign_in_button: {
    seed: null,
    steps: [
      install('570', 'steam', {
        steamForceWindowsViaBottle: true,
        steamOptInDlc: [571]
      }),
      settle('570', {
        status: 'error',
        error: 'You are not signed in to Steam',
        errorAction: 'signIn'
      }),
      info
    ]
  },

  // A rejection that is neither a stall nor a timeout: the dialog carries the error's own text.
  install_steam_thrown_reason: {
    seed: null,
    steps: [
      install('570', 'steam'),
      fail('570', 'depot manifest missing'),
      info
    ]
  },

  // A resolved error with no error text.
  install_steam_error_unknown_reason: {
    seed: null,
    steps: [install('570', 'steam'), settle('570', { status: 'error' }), info]
  },

  // Eight minutes with no progress: the watchdog aborts, the run is an error with the English
  // reason in the dialog, and the next element starts.
  install_stall_reason: {
    seed: null,
    controllers: ['570'],
    steps: [
      install('570', 'steam'),
      install('b', 'gog'),
      { do: 'advance', ms: 480000 },
      info
    ]
  },

  // An advance re-arms the window and a wait on the user suspends it, through the queue.
  install_stall_after_progress_and_wait: {
    seed: null,
    steps: [
      install('570', 'steam'),
      { do: 'advance', ms: 300000 },
      { do: 'progress', appName: '570', payload: { percent: 10 } },
      { do: 'advance', ms: 300000 },
      info,
      { do: 'awaiting', appName: '570', value: true },
      { do: 'advance', ms: 900000 },
      info,
      { do: 'awaiting', appName: '570', value: false },
      { do: 'advance', ms: 480000 },
      info
    ]
  },

  install_timeout_reason: {
    seed: null,
    steps: [install('570', 'steam'), fail('570', 'PICS timed out', true), info]
  },

  // Nothing was installed: no finished row, and a Steam run still clears its status.
  install_deferred_to_setup: {
    seed: null,
    steps: [
      install('570', 'steam'),
      settle('570', { status: 'done', deferredToSetup: true }),
      info
    ]
  },

  install_handed_off_to_steam: {
    seed: null,
    steps: [
      install('570', 'steam'),
      settle('570', { status: 'done', handedOffToSteam: true }),
      info
    ]
  },

  install_dlcs_warning: {
    seed: null,
    steps: [
      install('a', 'gog', { installDlcs: ['d1', 'd2'] }),
      settle('a', { status: 'done' }),
      info
    ]
  },

  // The fetch is not awaited, and a rejected call is a log line only.
  install_known_fixes_fetched: {
    seed: null,
    rust: {
      knownfix_fetch_remote: [{ resolve: null }, { reject: 'shell-not-ready' }]
    },
    steps: [
      install('a', 'gog'),
      settle('a', { status: 'done' }),
      install('b', 'nile'),
      settle('b', { status: 'done' }),
      info
    ]
  },

  update_done: {
    seed: null,
    steps: [
      update('a', 'gog', {
        build: '42',
        branch: 'beta',
        installLanguage: 'de-DE',
        installDlcs: ['d1'],
        dependencies: ['MSVC2017'],
        unattended: true
      }),
      settle('a', { status: 'done' }),
      info
    ]
  },

  update_offline: {
    seed: null,
    online: false,
    steps: [update('a', 'nile'), info]
  },

  update_error_result: {
    seed: null,
    steps: [update('a', 'nile'), settle('a', { status: 'error' }), info]
  },

  update_error_thrown: {
    seed: null,
    steps: [update('570', 'steam'), fail('570', 'connection reset'), info]
  },

  // The status stays 'updating', marked as Steam's, and the toast says it was handed over.
  update_handed_off_to_steam: {
    seed: null,
    steps: [
      update('570', 'steam', { steamOptInDlc: [571] }),
      settle('570', { status: 'done', handedOffToSteam: true }),
      info
    ]
  },

  update_epic_outage: {
    seed: null,
    rust: epicDown,
    steps: [update('a', 'legendary'), info]
  },

  // The queue's own notification step is skipped for gog-redist; the run's start toast is not.
  gog_redist_silent: {
    seed: null,
    games: {
      'gog:gog-redist': { info: { title: 'Galaxy Common Redistributables' } }
    },
    steps: [
      update('gog-redist', 'gog', { dependencies: ['MSVC2017'] }),
      settle('gog-redist', { status: 'done' }),
      info
    ]
  }
}

describe('download queue oracle: run', () => {
  const ids = Object.keys(CASES)

  beforeAll(() => {
    ensureDeltas(FAMILY)
    syncManifest(FAMILY, ids, ids.length, OPTIONS)
  })

  test.each(ids)('%s', async (id) => {
    const recording = await runQueueScenario(CASES[id]!)
    // A case that recorded nothing at all proves nothing.
    expect(recording.steps.length).toBe(CASES[id]!.steps.length)
    expect(recording.steps.some((step) => step.effects.length > 0)).toBe(true)
    writeOrCompareGolden(
      FAMILY,
      id,
      { family: FAMILY, case: id, input: CASES[id], ...recording },
      OPTIONS
    )
  })

  test('the manifest holds every case', () => {
    assertManifest(FAMILY, ids, FLOOR, OPTIONS)
  })

  test('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, FLOOR, OPTIONS)
  })
})
