/**
 * The `queue` golden family (93-06, D-11): what the real TypeScript download queue does, step by
 * step, for every state transition. Recorded with `GAMELIB_WRITE_DOWNLOADS_GOLDEN=1`, compared
 * otherwise.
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

const FAMILY = 'queue'
const OPTIONS = goldenOptions()
const FLOOR = 29

function element(
  appName: string,
  runner: string,
  params: Record<string, unknown> = {}
): Record<string, unknown> {
  return {
    type: 'install',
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

/** A queue row as a previous process left it on disk: sized, and with the start time it was given. */
const persisted = (appName: string, runner: string) => ({
  ...element(appName, runner, { size: '1 GiB' }),
  startTime: 500
})

const enqueue = (row: Record<string, unknown>) =>
  ({ do: 'enqueue', element: row }) as const
const settle = (appName: string, status: string) =>
  ({ do: 'settle', appName, result: { resolve: { status } } }) as const
const done = (appName: string) => settle(appName, 'done')
const aborted = (appName: string) => settle(appName, 'abort')
const info = { do: 'info' } as const
const pause = { do: 'pause' } as const
const resume = { do: 'resume' } as const
const startup = { do: 'startup' } as const
const restart = { do: 'restart' } as const
const online = (value: boolean) => ({ do: 'online', value }) as const
const cancel = (removeDownloaded: boolean) =>
  ({ do: 'cancel', removeDownloaded }) as const

/** A Steam install head whose Delete Files cancel gets `reply` from Rust. */
function cancelSteam(reply: unknown): QueueScenario {
  return {
    seed: null,
    games: {
      'steam:570': { info: { title: 'Dota 2' } },
      'gog:other': {
        info: {
          title: 'Other Game',
          is_installed: true,
          install: { install_path: '{home}/games/Other Game' }
        }
      }
    },
    rust: { steaminstall_delete_cancelled: [{ resolve: reply }] },
    steps: [
      enqueue(element('570', 'steam')),
      cancel(true),
      aborted('570'),
      info
    ]
  }
}

const CASES: Record<string, QueueScenario> = {
  info_empty: { seed: null, steps: [info] },

  single_enqueue_runs_and_finishes: {
    seed: null,
    steps: [enqueue(element('a', 'gog')), info, done('a'), info]
  },

  // The second element waits for the first; the finished list is in completion order.
  two_elements_fifo: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      enqueue(element('b', 'nile')),
      info,
      { do: 'advance', ms: 1000 },
      done('a'),
      info,
      { do: 'advance', ms: 1000 },
      done('b'),
      info
    ]
  },

  // Same appName and runner: the row is replaced where it is, with no size lookup, so the
  // replacement has no `size`. The same appName under another runner is a new row.
  dedupe_replaces_in_place: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      enqueue(element('b', 'gog')),
      enqueue(element('c', 'gog')),
      enqueue(element('b', 'gog', { branch: 'beta', installLanguage: 'de' })),
      info,
      enqueue(element('b', 'nile')),
      info
    ]
  },

  // EA-managed and Ubisoft-managed Epic games never ask for install info.
  size_legendary_third_party: {
    seed: null,
    games: {
      'legendary:ea': { info: { isEAManaged: true } },
      'legendary:ubi': { info: { isUbisoftManaged: true } },
      'legendary:own': {
        installInfo: { manifest: { download_size: 3221225472 } }
      }
    },
    steps: [
      enqueue(element('ea', 'legendary')),
      enqueue(element('ubi', 'legendary')),
      enqueue(element('own', 'legendary')),
      info
    ]
  },

  // Steam sizes come from the store appdetails op: a byte figure, a zero, a failed op, a
  // rejected call, an already installed game's own figure and a non-numeric appId.
  size_steam_store: {
    seed: null,
    rust: {
      steamcm_store_appdetails: [
        { resolve: { ok: true, result: { storageBytes: 16106127360 } } },
        { resolve: { ok: true, result: { storageBytes: 0 } } },
        { resolve: { ok: false, kind: 'network' } },
        { reject: 'shell-not-ready' }
      ]
    },
    steps: [
      enqueue(element('570', 'steam')),
      enqueue(element('571', 'steam')),
      enqueue(element('572', 'steam')),
      enqueue(element('573', 'steam')),
      enqueue(
        element('574', 'steam', {
          gameInfo: {
            app_name: '574',
            title: 'Title of 574',
            runner: 'steam',
            is_installed: true,
            install: { install_size: '7.5 GiB' }
          }
        })
      ),
      enqueue(element('not-a-number', 'steam')),
      info
    ]
  },

  size_install_info: {
    seed: null,
    games: {
      'nile:kib': { installInfo: { manifest: { download_size: 1536 } } },
      'nile:gib': { installInfo: { manifest: { download_size: 5905580032 } } }
    },
    steps: [
      enqueue(element('kib', 'nile', { branch: 'beta', build: '42' })),
      enqueue(element('gib', 'nile')),
      info
    ]
  },

  // No install info, no manifest, no download_size and a zero one all size as '?? MB'.
  size_unknown: {
    seed: null,
    games: {
      'nile:b': { installInfo: {} },
      'nile:c': { installInfo: { manifest: {} } },
      'nile:d': { installInfo: { manifest: { download_size: 0 } } }
    },
    steps: [
      enqueue(element('a', 'nile')),
      enqueue(element('b', 'nile')),
      enqueue(element('c', 'nile')),
      enqueue(element('d', 'nile')),
      info
    ]
  },

  // A Windows GOG game with manifest dependencies puts the redist update in front of itself.
  gog_windows_redist_first: {
    seed: null,
    games: {
      'gog:w': {
        installInfo: {
          manifest: { download_size: 1048576, dependencies: ['MSVC2017'] }
        }
      },
      'gog:gog-redist': { info: { title: 'Galaxy Common Redistributables' } }
    },
    rust: {
      gog_redist_queue_element: [
        {
          resolve: {
            type: 'update',
            addToQueueTime: 2000,
            startTime: 0,
            endTime: 0,
            params: {
              appName: 'gog-redist',
              runner: 'gog',
              path: '{home}/tools/redist/gog',
              platformToInstall: 'windows',
              gameInfo: {
                app_name: 'gog-redist',
                title: 'Galaxy Common Redistributables',
                runner: 'gog'
              },
              size: '?? MB'
            }
          }
        }
      ]
    },
    steps: [
      enqueue(element('w', 'gog', { platformToInstall: 'Windows' })),
      info,
      done('gog-redist'),
      info,
      done('w'),
      info
    ]
  },

  remove_not_head: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      enqueue(element('b', 'gog')),
      enqueue(element('570', 'steam')),
      enqueue(element('d', 'gog')),
      { do: 'remove', appName: 'b' },
      info,
      // A Steam row is removed with no 'done' status.
      { do: 'remove', appName: '570' },
      info,
      { do: 'remove', appName: 'nobody' },
      info
    ]
  },

  pause_then_resume: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      pause,
      aborted('a'),
      info,
      { do: 'advance', ms: 2000 },
      resume,
      info,
      done('a'),
      info
    ]
  },

  cancel_keep_files: {
    seed: null,
    games: { 'gog:a': { info: { folder_name: 'A Game' } } },
    files: ['games/A Game/data.bin'],
    steps: [
      enqueue(element('a', 'gog')),
      enqueue(element('b', 'gog')),
      cancel(false),
      info,
      aborted('a'),
      info
    ]
  },

  cancel_remove_non_steam: {
    seed: null,
    games: { 'gog:a': { info: { folder_name: 'A Game' } } },
    files: ['games/A Game/data.bin', 'games/Neighbour/data.bin'],
    steps: [
      enqueue(element('a', 'gog')),
      {
        do: 'cancel',
        removeDownloaded: true,
        awaitRemoved: 'games/A Game'
      },
      aborted('a'),
      info
    ]
  },

  cancel_remove_steam_refused: cancelSteam({
    status: 'refused',
    reason: 'contains another install'
  }),

  cancel_remove_steam_kept_shared: cancelSteam({
    status: 'deleted',
    keptSharedDirectory: true
  }),

  // The head's `installDlcs` rows leave the queue with it, each with a forced 'done'.
  cancel_removes_install_dlcs: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog', { installDlcs: ['dlc1', 'dlc2'] })),
      enqueue(element('dlc1', 'gog')),
      enqueue(element('keep', 'gog')),
      enqueue(element('dlc2', 'steam')),
      info,
      cancel(false),
      info,
      aborted('a'),
      info
    ]
  },

  // The cancel lands in the run's first tick: an Epic run is still awaiting its outage check, so
  // the row is removed and the abort sent before `install()` is called, and `install()` is
  // called anyway.
  cancel_at_first_tick: {
    seed: { queue: [persisted('a', 'legendary')], finished: [] },
    steps: [
      { do: 'burst', steps: [resume, cancel(false)] },
      info,
      done('a'),
      info
    ]
  },

  // D-03: only the startup call defers a Steam head; Resume runs it.
  startup_steam_head_deferred: {
    seed: {
      queue: [persisted('570', 'steam'), persisted('g', 'gog')],
      finished: []
    },
    steps: [startup, info, resume, info, done('570'), info, done('g'), info]
  },

  // D-03: a Steam install head that is already a full install is dropped, not finished.
  startup_steam_head_installed_dropped: {
    seed: {
      queue: [persisted('570', 'steam'), persisted('g', 'gog')],
      finished: []
    },
    rust: { steaminstall_queue_head_installed: [{ resolve: true }] },
    steps: [startup, info, done('g'), info]
  },

  startup_prunes_unknown_runner: {
    seed: {
      queue: [persisted('z1', 'zoom'), persisted('g', 'gog')],
      finished: [{ ...persisted('z2', 'zoom'), status: 'done' }]
    },
    steps: [startup, info, done('g'), info]
  },

  // The pause is recorded against the seeded head, and `initQueue(true)` starts the head anyway.
  pause_persisted_head_before_startup: {
    seed: { queue: [persisted('a', 'gog')], finished: [] },
    steps: [pause, info, startup, info, done('a'), info]
  },

  // A relaunch while offline: the offline skip errors the head and removes it from the queue.
  startup_offline_today: {
    seed: { queue: [persisted('a', 'gog')], finished: [] },
    online: false,
    steps: [startup, info]
  },

  offline_pauses_online_resumes: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      online(false),
      aborted('a'),
      info,
      online(true),
      info,
      done('a'),
      info
    ]
  },

  offline_while_user_paused: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      pause,
      aborted('a'),
      online(false),
      info,
      online(true),
      info
    ]
  },

  // Pattern 2.1: Resume before the aborted run has settled starts a second run of the same head.
  // The first run's abort is then handled with the state `running`: the head is notified as
  // canceled, recorded as finished and removed while the second run is still going.
  quirk_resume_before_abort_settled: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      pause,
      resume,
      info,
      aborted('a'),
      info,
      done('a'),
      info
    ]
  },

  // Pattern 2.2: an enqueue inside the startup window starts the persisted head, and the timer's
  // `initQueue(true)` then enters while that run is going and runs the head a second time.
  quirk_enqueue_in_startup_window: {
    seed: { queue: [persisted('a', 'gog')], finished: [] },
    steps: [
      enqueue(element('b', 'gog')),
      info,
      startup,
      info,
      done('a'),
      info,
      done('a'),
      info
    ]
  },

  // Pattern 2.3: `currentElement` still names the last finished head, so a pause on the drained
  // queue sets `paused`, and a later enqueue does not start.
  quirk_pause_stale_current: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      done('a'),
      info,
      pause,
      info,
      enqueue(element('b', 'gog')),
      info,
      resume,
      info,
      done('b'),
      info
    ]
  },

  // Today's quit: stdin EOF pauses the running queue, so the head stays queued, and the next
  // launch's startup runs it again.
  quit_mid_download_today: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      { do: 'quit' },
      aborted('a'),
      info,
      restart,
      info,
      startup,
      info,
      done('a'),
      info
    ]
  },

  // Today's restart forgets a pause the user pressed.
  user_pause_then_restart_today: {
    seed: null,
    steps: [
      enqueue(element('a', 'gog')),
      pause,
      aborted('a'),
      info,
      restart,
      info,
      startup,
      info,
      done('a'),
      info
    ]
  }
}

describe('download queue oracle: queue', () => {
  const ids = Object.keys(CASES)

  beforeAll(() => {
    ensureDeltas(FAMILY)
    syncManifest(FAMILY, ids, ids.length, OPTIONS)
  })

  test.each(ids)('%s', async (id) => {
    const recording = await runQueueScenario(CASES[id]!)
    // A case that recorded nothing at all proves nothing.
    expect(recording.steps.length).toBe(CASES[id]!.steps.length)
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

  test('a scenario path outside the fake HOME is refused', async () => {
    await expect(
      runQueueScenario({
        seed: null,
        steps: [enqueue(element('a', 'gog', { path: '/games' }))]
      })
    ).rejects.toThrow(/outside the fake HOME/)
    await expect(
      runQueueScenario({ seed: null, files: ['../escape'], steps: [] })
    ).rejects.toThrow(/outside the fake HOME/)
  })
})
