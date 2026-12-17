import { defined } from 'backend/testUtils/indexed'
import {
  gogGameInfoFixture,
  legendaryGameInfoFixture,
  nileGameInfoFixture,
  steamGameInfoFixture
} from 'backend/testUtils/gameInfoFixtures'
import { channelSchemas } from 'common/types/ipc/channelSchemas'
import {
  legendaryLibraryChanged,
  sidecarInternalInvokeArgs,
  sidecarInternalSendArgs
} from 'common/types/ipc/sidecarInternal'
import {
  expectFixtureCoverage,
  runFixtureTable,
  type FixtureTable
} from 'backend/testUtils/ipcSchemaFixtures'

const noArgs = { valid: [[]], invalid: [['x']] }

function launchTarget(runner = 'steam') {
  return { kind: 'game', appName: 'a', runner, type: 'launch' }
}
function launchLog() {
  return { target: launchTarget(), disabled: false, rotate: false }
}
/** A good `launch` payload for the game `steam`/`a` (92.3-18: Steam is the only runner whose game ops cross), with `over` laid on top. */
function launchVector(over: Record<string, unknown> = {}) {
  return { runner: 'steam', appName: 'a', log: launchLog(), ...over }
}

/** A good `legendaryProgress` progress object, with `over` laid on top (an `undefined` value removes the key). */
function legendaryProgress(over: Record<string, unknown> = {}) {
  return withOver(
    {
      bytes: '1.00MiB',
      eta: '00:00:10',
      percent: 1,
      diskSpeed: 2,
      downSpeed: 3
    },
    over
  )
}
/** A good `legendaryProgress` frame payload, with `over` laid on top (an `undefined` value removes the key). */
function legendaryFrame(over: Record<string, unknown> = {}) {
  return withOver(
    {
      appName: 'a65a0afe57db4cd1ae1d3f38e5c536a2',
      runner: 'legendary',
      status: 'installing',
      progress: legendaryProgress()
    },
    over
  )
}
/** A good `gogProgress` frame payload, with `over` laid on top (an `undefined` value removes the key). */
function gogProgressFrame(over: Record<string, unknown> = {}) {
  return withOver(
    {
      appName: '1207658930',
      runner: 'gog',
      status: 'installing',
      progress: {
        bytes: '12.5MB',
        eta: '00:01:02',
        percent: 12.34,
        diskSpeed: 5.5,
        downSpeed: 10
      }
    },
    over
  )
}
/** A good `gogRedistQueued` frame payload (`redist::queue_element`), with `over` on the element and `params` on its params (an `undefined` removes a key). */
function bridgeRun(mode: string, answer: unknown) {
  return {
    runToken: 'dl-1',
    mode,
    element: { type: 'install', params: { appName: '620', runner: 'steam' } },
    answer
  }
}

function redistElement(
  over: Record<string, unknown> = {},
  params: Record<string, unknown> = {}
) {
  return withOver(
    {
      type: 'update',
      params: withOver(
        {
          appName: 'gog-redist',
          runner: 'gog',
          path: '/Users/x/Library/Application Support/gamelib/tools/redist/gog',
          platformToInstall: 'windows',
          gameInfo: {
            app_name: 'gog-redist',
            title: 'Galaxy Common Redistributables'
          },
          size: '?? MB'
        },
        params
      ),
      addToQueueTime: 1765620000000,
      startTime: 0,
      endTime: 0
    },
    over
  )
}
/** A good `gogLibraryChanged` frame, with `over` laid on top (an `undefined` value removes the key). */
function gogLibraryFrame(over: Record<string, unknown> = {}) {
  return withOver(
    {
      rev: 4,
      full: false,
      games: [gogGameInfoFixture()],
      installed: [
        {
          appName: '1207658930',
          info: {
            appName: '1207658930',
            install_path: '/Games/Witcher',
            install_size: '123',
            platform: 'windows',
            version: '1'
          }
        }
      ],
      removedGames: ['Gone'],
      removedInstalled: ['Gone'],
      missingInstallFolders: ['1207658930']
    },
    over
  )
}
/** A good `nileLibraryChanged` frame (`mirror.rs` `NileMirrorFrame::to_value`), with `over` laid on top (an `undefined` value removes the key). */
function nileLibraryFrame(over: Record<string, unknown> = {}) {
  return withOver(
    {
      rev: 4,
      kind: 'entries',
      entries: [nileGameInfoFixture()],
      installed: [
        {
          appName: 'amzn1.adg.product.x',
          info: {
            id: 'amzn1.adg.product.x',
            version: '1.0',
            path: '/Games/Amazon',
            size: 123
          }
        }
      ],
      removed: ['Gone']
    },
    over
  )
}
/** A good `nileProgress` frame payload (`progress.rs` `Progress::payload`), with `over` laid on top (an `undefined` value removes the key). */
function nileProgressFrame(over: Record<string, unknown> = {}) {
  return withOver(
    {
      appName: 'amzn1.adg.product.x',
      runner: 'nile',
      status: 'installing',
      progress: {
        bytes: '12.5MB',
        eta: '00:01:02',
        percent: 12.34,
        diskSpeed: 5.5,
        downSpeed: 10
      }
    },
    over
  )
}
/**
 * The top-level keys of a `legendaryLibraryChanged` frame, the same list `gamelib-legendary`'s `tests/mirror.rs` pins
 * (`FRAME_KEYS`): a key added on one side fails the other.
 */
const LEGENDARY_LIBRARY_FRAME_KEYS = [
  'rev',
  'full',
  'games',
  'installed',
  'removedGames',
  'removedInstalled',
  'allGames'
]
/** A good `legendaryLibraryChanged` frame, with `over` laid on top (an `undefined` value removes the key). */
function libraryChangedFrame(over: Record<string, unknown> = {}) {
  return withOver(
    {
      rev: 4,
      full: false,
      games: [legendaryGameInfoFixture()],
      installed: [
        {
          appName: 'Fortnite',
          info: {
            app_name: 'Fortnite',
            install_path: '/Games/Fortnite',
            install_size: 123,
            platform: 'Mac',
            prereq_info: null,
            save_path: null
          }
        }
      ],
      removedGames: ['Gone'],
      removedInstalled: ['Gone'],
      allGames: ['Fortnite', 'Gone']
    },
    over
  )
}
function withOver(
  base: Record<string, unknown>,
  over: Record<string, unknown>
) {
  const out: Record<string, unknown> = { ...base, ...over }
  for (const key of Object.keys(out))
    if (out[key] === undefined) delete out[key]
  return out
}
/** One `steamInstallProgress` frame for app 70 as the Rust `ProgressMapper` builds it, with `over` and `progress` laid on top. */
function installProgressFrame(
  over: Record<string, unknown> = {},
  progress: Record<string, unknown> = {}
) {
  return {
    event: 'progressUpdate-70',
    payload: {
      appName: '70',
      runner: 'steam',
      status: 'installing',
      progress: {
        percent: 42,
        bytes: '1.5 GiB',
        eta: '00:03:10',
        downSpeed: 12.25,
        diskSpeed: 30,
        ...progress
      },
      ...over
    }
  }
}

const invokeTable: FixtureTable<typeof sidecarInternalInvokeArgs> = {
  // terminate_veto.rs sends an empty arg list
  health: noArgs,
  devSweepEpicCookieDomain: {
    valid: [['fortnite.com']],
    invalid: [[], [''], [1], ['x'.repeat(254)]]
  },
  // tray.rs: vec![Value::String(app_name)]
  trayResolveRunner: {
    valid: [['Fortnite']],
    invalid: [[], [''], [1], ['a', 'b']]
  },
  // main.rs / single_instance.rs: [Value::String(url)]
  handleProtocolUrl: {
    valid: [['gamelib://launch/steam/220']],
    invalid: [[], [''], [1], ['gamelib://x'.padEnd(9000, 'x')]]
  },
  // 88.2-18 / 88.2-20 / 88.3-08: the shell's ManagerHooks call, `[op, payload]`: 88.2's two ops carry `{ runner, appName }`,
  // each of the eight funnel ops (88.3-06) its own strict payload
  launchManagerCall: {
    valid: [
      ['game_title', { runner: 'steam', appName: 'some-app' }],
      ['force_uninstall', { runner: 'steam', appName: '480' }],
      ['launch_facts', { runner: 'steam', appName: 'a' }],
      ['launch', launchVector()],
      [
        'launch',
        launchVector({
          launchArguments: { type: 'basic', name: 'Default' },
          args: ['--a', '-b'],
          skipVersionCheck: false
        })
      ],
      [
        'sync_saves',
        {
          runner: 'steam',
          appName: 'a',
          direction: '--skip-upload',
          savesPath: '/saves',
          gogSaves: [{ name: 'Slot', location: '/g' }]
        }
      ],
      [
        'sync_saves',
        {
          runner: 'steam',
          appName: 'a',
          direction: '--skip-download',
          savesPath: null,
          gogSaves: []
        }
      ],
      // GOG's presence is Rust's (92.1-10): the sidecar takes presence for every other runner.
      ['set_presence', { runner: 'legendary', appName: 'a' }],
      ['clear_presence', { runner: 'nile' }],
      [
        'persist_bottle_wine_version',
        { runner: 'steam', appName: '480', wine: { bin: '/w', name: 'n' } }
      ],
      [
        'update_gog_playtime',
        {
          appName: 'a',
          start: '2026-11-28T10:00:00.000Z',
          end: '2026-11-28T10:30:00.000Z'
        }
      ],
      ['wine_settings_write', { appName: 'a' }],
      ['wine_settings_write', { appName: 'a', global: {}, game: {} }]
    ],
    invalid: [
      [],
      ['game_title'],
      ['delete_everything', { runner: 'steam', appName: 'a' }],
      ['game_title', { runner: 'epic', appName: 'a' }],
      ['game_title', { runner: 'steam', appName: '' }],
      ['game_title', { runner: 'steam', appName: 'a'.repeat(257) }],
      ['game_title', { runner: 'steam', appName: 'a', extra: 1 }],
      ['game_title', { runner: 'steam', appName: 'a' }, 'third'],
      // a payload that fits another op
      ['launch', { runner: 'steam', appName: 'a' }],
      ['launch_facts', launchVector()],
      ['clear_presence', { runner: 'steam', appName: 'a' }],
      ['set_presence', { runner: 'steam' }],
      // 92.3-18: a game op names Steam only; Rust answers it for every other runner, and GOG's presence is Rust's
      ...['gog', 'legendary', 'nile', 'sideload'].flatMap((runner) => [
        ['game_title', { runner, appName: 'a' }],
        ['force_uninstall', { runner, appName: 'a' }],
        ['launch_facts', { runner, appName: 'a' }],
        [
          'launch',
          launchVector({
            runner,
            log: { ...launchLog(), target: launchTarget(runner) }
          })
        ],
        [
          'sync_saves',
          {
            runner,
            appName: 'a',
            direction: '--skip-upload',
            savesPath: '/s',
            gogSaves: []
          }
        ]
      ]),
      ['set_presence', { runner: 'gog', appName: 'a' }],
      ['clear_presence', { runner: 'gog' }],
      // launch
      ['launch', launchVector({ extra: 1 })],
      ['launch', launchVector({ args: [1] })],
      ['launch', launchVector({ skipVersionCheck: 'yes' })],
      ['launch', launchVector({ launchArguments: 'basic' })],
      ['launch', launchVector({ log: { disabled: false, rotate: false } })],
      [
        'launch',
        launchVector({
          log: { target: { kind: 'general' }, disabled: false, rotate: false }
        })
      ],
      [
        'launch',
        launchVector({
          log: {
            target: { ...launchTarget(), type: 'install' },
            disabled: false,
            rotate: false
          }
        })
      ],
      [
        'launch',
        launchVector({
          log: {
            target: { ...launchTarget(), appName: 'other' },
            disabled: false,
            rotate: false
          }
        })
      ],
      ['launch', launchVector({ log: { ...launchLog(), rotate: 'yes' } })],
      // sync_saves
      [
        'sync_saves',
        {
          runner: 'steam',
          appName: 'a',
          direction: '--force',
          savesPath: '/s',
          gogSaves: []
        }
      ],
      [
        'sync_saves',
        {
          runner: 'steam',
          appName: 'a',
          direction: '--skip-upload',
          savesPath: 3,
          gogSaves: []
        }
      ],
      [
        'sync_saves',
        {
          runner: 'steam',
          appName: 'a',
          direction: '--skip-upload',
          savesPath: '/s',
          gogSaves: ['x']
        }
      ],
      ['sync_saves', { runner: 'steam', appName: 'a' }],
      // clear_presence
      ['clear_presence', {}],
      ['clear_presence', { runner: 'epic' }],
      // persist_bottle_wine_version
      [
        'persist_bottle_wine_version',
        { runner: 'steam', appName: '480', extra: 1, wine: {} }
      ],
      ['persist_bottle_wine_version', { appName: '480', wine: {} }],
      // update_gog_playtime
      [
        'update_gog_playtime',
        { appName: 'a', start: 'not a date', end: '2026-11-28T10:30:00.000Z' }
      ],
      [
        'update_gog_playtime',
        { appName: 'a', start: '2026-11-28T10:00:00.000Z' }
      ],
      ['update_gog_playtime', { appName: 'a', start: '', end: '' }],
      [
        'update_gog_playtime',
        {
          runner: 'steam',
          appName: 'a',
          start: '2026-11-28T10:00:00.000Z',
          end: '2026-11-28T10:30:00.000Z'
        }
      ],
      // wine_settings_write
      ['wine_settings_write', {}],
      ['wine_settings_write', { appName: 'a', key: 'wineVersion' }],
      ['wine_settings_write', { appName: '' }]
    ]
  }
}

const updateStateVector = {
  appId: '220',
  kind: 'registered',
  state: 'stale',
  installedBuild: '1',
  targetBuild: '2',
  branch: 'public',
  checkedAt: 1000,
  pending: { bytesToDownload: 5, bytesDownloaded: 1, scheduledAutoUpdate: 0 },
  estimate: {
    targetBuild: '2',
    downloadBytes: 5,
    peakBytes: 9,
    oldManifestAvailable: false,
    computedAt: 1000
  }
}
const libraryFrame = (over: Record<string, unknown> = {}) => ({
  rev: 3,
  full: false,
  upserts: [steamGameInfoFixture()],
  removed: ['440'],
  ...over
})

const sendTable: FixtureTable<typeof sidecarInternalSendArgs> = {
  // main.rs SHELL_WINDOW_FOCUSED: empty args
  shellWindowFocused: noArgs,
  // 89-15: one rev of Rust's Steam library owner, for the sidecar's read-only mirror
  steamLibraryChanged: {
    valid: [
      [libraryFrame()],
      [libraryFrame({ rev: 0, full: true, upserts: [], removed: [] })],
      [
        libraryFrame({
          syncedAt: 1700000000000,
          bridgeFailed: ['220'],
          updates: [
            { appId: '220', state: updateStateVector },
            { appId: '440', state: null }
          ]
        })
      ]
    ],
    invalid: [
      [],
      [{}],
      [libraryFrame({ rev: -1 })],
      [libraryFrame({ rev: 1.5 })],
      [libraryFrame({ full: undefined })],
      [libraryFrame({ extra: 1 })],
      [libraryFrame({ removed: ['x'] })],
      [libraryFrame({ removed: [''] })],
      [libraryFrame({ upserts: [{ ...steamGameInfoFixture(), extra: 1 }] })],
      [libraryFrame({ upserts: [{ app_name: '220' }] })],
      [libraryFrame({ bridgeFailed: ['nope'] })],
      [libraryFrame({ updates: [{ appId: '220' }] })],
      [
        libraryFrame({
          updates: [
            { appId: '220', state: { ...updateStateVector, state: 'old' } }
          ]
        })
      ],
      [libraryFrame({ upserts: Array(20001).fill(steamGameInfoFixture()) })],
      [libraryFrame({ removed: Array(20001).fill('1') })]
    ]
  },
  // 89-15 (D-27): the Mach-O arch verdict, ack-less
  steamMacArchVerdict: {
    valid: [
      [{ appId: '220', verdict: '32' }],
      [{ appId: '220', verdict: '64' }]
    ],
    invalid: [
      [],
      [{ appId: '220' }],
      [{ appId: '220', verdict: '16' }],
      [{ appId: '', verdict: '32' }],
      [{ appId: '220', verdict: '32', extra: 1 }]
    ]
  },
  // 91.2-08 (D-48 bits32): a 32-bit native Mac Epic title, ack-less; only '32' is ever sent
  legendaryMacArchVerdict: {
    valid: [[{ appName: 'Fortnite', verdict: '32' }]],
    invalid: [
      [],
      [{ appName: 'Fortnite' }],
      [{ appName: 'Fortnite', verdict: '64' }],
      [{ appName: 'Fortnite', verdict: '16' }],
      [{ appName: '', verdict: '32' }],
      [{ appName: 'Fortnite', verdict: '32', extra: 1 }],
      [{ appName: 'Fortnite', verdict: '32' }, 1]
    ]
  },
  // 90-14 (P-10): a Steam sign-in change from the Rust services, ack-less; a verdict carries its outcome, no other kind does
  steamSignInChanged: {
    valid: [
      [{ kind: 'signedIn' }],
      [{ kind: 'signedOut' }],
      [{ kind: 'verdict', outcome: 'healthy' }],
      [{ kind: 'verdict', outcome: 'expired' }],
      [{ kind: 'verdict', outcome: 'unknown' }]
    ],
    invalid: [
      [],
      [{}],
      [{ kind: 'verdict' }],
      [{ kind: 'signedIn', outcome: 'healthy' }],
      [{ kind: 'verdict', outcome: 'maybe' }],
      [{ kind: 'logout' }],
      [{ kind: 'signedIn', extra: 1 }],
      [{ kind: 'signedIn', refreshToken: 'x' }]
    ]
  },
  // 92.3-14 (Decision D): the shell's sign-in owner sets or clears Steam's `credentialsMissing` flag by this frame: one boolean.
  // (`humbleSignInChanged` and `gogSignInChanged` have no schema now: the shell's owner consumes both.)
  steamCredentialsMissingChanged: {
    valid: [[{ credentialsMissing: true }], [{ credentialsMissing: false }]],
    invalid: [
      [],
      [{}],
      [{ credentialsMissing: 'true' }],
      [{ credentialsMissing: 1 }],
      [{ credentialsMissing: null }],
      [{ credentialsMissing: true, extra: 1 }],
      [{ credentialsMissing: true, token: 'x' }],
      [{ credentialsMissing: true }, { credentialsMissing: false }]
    ]
  },
  // 90.1-20 (Pitfall 1): a Rust Steam install's progress payload for the sidecar bus, as `ProgressMapper` builds it
  steamInstallProgress: {
    valid: [
      [installProgressFrame()],
      [installProgressFrame({ status: 'repairing' })],
      [
        installProgressFrame(
          {},
          { percent: 100, bytes: '0 B', eta: '', downSpeed: 0 }
        )
      ]
    ],
    invalid: [
      [],
      [{}],
      [installProgressFrame(), installProgressFrame()],
      [{ ...installProgressFrame(), event: 'progressUpdate-abc' }],
      [{ ...installProgressFrame(), event: 'gameStatusUpdate' }],
      [{ ...installProgressFrame(), event: 'progressUpdate-71' }],
      [{ ...installProgressFrame(), extra: 1 }],
      [installProgressFrame({ token: 'x' })],
      [installProgressFrame({ runner: 'gog' })],
      [installProgressFrame({ status: 'done' })],
      [installProgressFrame({}, { percent: 101 })],
      [installProgressFrame({}, { percent: -1 })],
      [installProgressFrame({}, { downSpeed: -1 })],
      [installProgressFrame({}, { diskSpeed: 2e9 })],
      [installProgressFrame({}, { bytes: 'x'.repeat(65) })],
      [installProgressFrame({}, { url: 'https://cdn/x' })]
    ]
  },
  // 88.2-15: a runner call's output chunk and its child's spawn, sent by the shell ahead of the call's reply
  runnerOutput: {
    valid: [
      [{ streamId: 'runner-stream-1', seq: 0, pipe: 'stdout', chunk: 'hi\n' }],
      [{ streamId: 's', seq: 41, pipe: 'stderr', chunk: '' }]
    ],
    invalid: [
      [],
      [{ streamId: '', seq: 0, pipe: 'stdout', chunk: 'x' }],
      [{ streamId: 's', seq: -1, pipe: 'stdout', chunk: 'x' }],
      [{ streamId: 's', seq: 0.5, pipe: 'stdout', chunk: 'x' }],
      [{ streamId: 's', seq: 0, pipe: 'stdin', chunk: 'x' }],
      [{ streamId: 's', seq: 0, pipe: 'stdout' }],
      [{ streamId: 's', seq: 0, pipe: 'stdout', chunk: 'x', extra: 1 }]
    ]
  },
  runnerSpawned: {
    valid: [[{ streamId: 'runner-stream-1', pid: 4242 }]],
    invalid: [
      [],
      [{ streamId: '', pid: 4242 }],
      [{ streamId: 's', pid: 0 }],
      [{ streamId: 's', pid: -1 }],
      [{ streamId: 's', pid: 1.5 }],
      [{ streamId: 's' }],
      [{ streamId: 's', pid: 4242, extra: 1 }]
    ]
  },
  // 91-19: the Rust Epic install or update's progress, the crate's exact shape (`progress_sink.rs`, `ChunkOutcome::payload`);
  // a number the parser could not read is `null`
  legendaryProgress: {
    valid: [
      [
        {
          appName: 'a65a0afe57db4cd1ae1d3f38e5c536a2',
          runner: 'legendary',
          status: 'installing',
          progress: {
            bytes: '12.50MiB',
            eta: '00:01:02',
            percent: 12.34,
            diskSpeed: 5.5,
            downSpeed: 10
          }
        }
      ],
      [
        {
          appName: 'x',
          runner: 'legendary',
          status: 'updating',
          progress: {
            bytes: '',
            eta: '',
            diskSpeed: null,
            downSpeed: null
          }
        }
      ]
    ],
    invalid: [
      [],
      // a runner that is not legendary
      [legendaryFrame({ runner: 'gog' })],
      [legendaryFrame({ runner: 'nile' })],
      [legendaryFrame({ runner: undefined })],
      // a status the crate never sends
      [legendaryFrame({ status: 'playing' })],
      [legendaryFrame({ status: 'done' })],
      // an empty app name, a missing or mistyped progress
      [legendaryFrame({ appName: '' })],
      [legendaryFrame({ progress: undefined })],
      [legendaryFrame({ progress: legendaryProgress({ bytes: 5 }) })],
      [legendaryFrame({ progress: legendaryProgress({ percent: 'x' }) })],
      // a percent is a number or absent, never null (a zero or unknown total leaves the key out)
      [legendaryFrame({ progress: legendaryProgress({ percent: null }) })],
      [legendaryFrame({ progress: legendaryProgress({ downSpeed: '3' }) })],
      [legendaryFrame({ progress: legendaryProgress({ eta: undefined }) })],
      // an extra key, on the frame or on its progress
      [legendaryFrame({ extra: 1 })],
      [legendaryFrame({ progress: legendaryProgress({ file: 'f' }) })],
      // a second argument
      [legendaryFrame(), 1]
    ]
  },
  // 91.1-14: one rev of Rust's Epic library state, for the sidecar's read-only mirror (the crate's `mirror.rs`)
  legendaryLibraryChanged: {
    valid: [
      [libraryChangedFrame()],
      // an incremental frame leaves `allGames` out
      [libraryChangedFrame({ allGames: undefined })],
      // a full frame with nothing in it (an empty library)
      [
        libraryChangedFrame({
          rev: 0,
          full: true,
          games: [],
          installed: [],
          removedGames: [],
          removedInstalled: [],
          allGames: []
        })
      ],
      // a third-party entry carries only its name and platform; a null save path is legendary's own
      [
        libraryChangedFrame({
          installed: [
            { appName: 'Tp', info: { app_name: 'Tp', platform: 'Windows' } }
          ]
        })
      ]
    ],
    invalid: [
      [],
      [{}],
      // a wrong type or a missing key on the frame
      [libraryChangedFrame({ rev: 'x' })],
      [libraryChangedFrame({ rev: -1 })],
      [libraryChangedFrame({ rev: 1.5 })],
      [libraryChangedFrame({ full: undefined })],
      [libraryChangedFrame({ games: undefined })],
      [libraryChangedFrame({ installed: undefined })],
      [libraryChangedFrame({ removedGames: [1] })],
      [libraryChangedFrame({ allGames: 'x' })],
      // an extra key, on the frame, an entry or an installed pair
      [libraryChangedFrame({ extra: 1 })],
      [
        libraryChangedFrame({
          games: [{ ...legendaryGameInfoFixture(), extra: 1 }]
        })
      ],
      [libraryChangedFrame({ games: [steamGameInfoFixture()] })],
      [libraryChangedFrame({ installed: [{ appName: 'a', info: {}, x: 1 }] })],
      [libraryChangedFrame({ installed: [{ appName: 'a', info: { x: 1 } }] })],
      [
        libraryChangedFrame({
          installed: [{ appName: 'a', info: { install_size: '1' } }]
        })
      ],
      // a bare entry where a pair is expected
      [libraryChangedFrame({ installed: [{ app_name: 'a' }] })],
      // a second argument
      [libraryChangedFrame(), 1]
    ]
  },
  // 92.1-06 (D-14): one rev of Rust's GOG library state, for the sidecar's read-only mirror (the crate's `mirror.rs`)
  gogLibraryChanged: {
    valid: [
      [gogLibraryFrame()],
      // an incremental frame leaves `missingInstallFolders` out when the set did not move
      [gogLibraryFrame({ missingInstallFolders: undefined })],
      // a full frame with nothing in it (an empty library) still carries the set
      [
        gogLibraryFrame({
          rev: 0,
          full: true,
          games: [],
          installed: [],
          removedGames: [],
          removedInstalled: [],
          missingInstallFolders: []
        })
      ]
    ],
    invalid: [
      [],
      [{}],
      // a full frame without the missing set
      [gogLibraryFrame({ full: true, missingInstallFolders: undefined })],
      // a wrong type or a missing key on the frame
      [gogLibraryFrame({ rev: 'x' })],
      [gogLibraryFrame({ rev: -1 })],
      [gogLibraryFrame({ rev: 1.5 })],
      [gogLibraryFrame({ full: undefined })],
      [gogLibraryFrame({ games: undefined })],
      [gogLibraryFrame({ installed: undefined })],
      [gogLibraryFrame({ removedGames: [1] })],
      [gogLibraryFrame({ missingInstallFolders: [1] })],
      [gogLibraryFrame({ missingInstallFolders: 'x' })],
      // an extra key, on the frame, an entry or an installed pair
      [gogLibraryFrame({ extra: 1 })],
      [
        gogLibraryFrame({
          games: [{ ...gogGameInfoFixture(), extra: 1 }]
        })
      ],
      [gogLibraryFrame({ games: [legendaryGameInfoFixture()] })],
      [gogLibraryFrame({ installed: [{ appName: 'a', info: {}, x: 1 }] })],
      [gogLibraryFrame({ installed: [{ appName: 'a', info: { x: 1 } }] })],
      // a bare entry where a pair is expected
      [gogLibraryFrame({ installed: [{ app_name: 'a' }] })],
      // a second argument
      [gogLibraryFrame(), 1]
    ]
  },
  // 92.1-06 (D-12): the Rust GOG install, update or repair's progress, the crate's exact shape (`progress.rs`,
  // `ChunkOutcome::payload`); a number the parser could not read is `null`
  gogProgress: {
    valid: [
      [gogProgressFrame()],
      [
        gogProgressFrame({
          status: 'updating',
          progress: {
            bytes: '',
            eta: '',
            percent: null,
            diskSpeed: null,
            downSpeed: null
          }
        })
      ]
    ],
    invalid: [
      [],
      [gogProgressFrame({ runner: 'legendary' })],
      [gogProgressFrame({ runner: undefined })],
      [gogProgressFrame({ status: 'playing' })],
      [gogProgressFrame({ appName: '' })],
      [gogProgressFrame({ progress: undefined })],
      [gogProgressFrame({ progress: { bytes: 5, eta: '', percent: 1 } })],
      [
        gogProgressFrame({
          progress: {
            bytes: '',
            eta: '',
            percent: 'x',
            diskSpeed: 1,
            downSpeed: 1
          }
        })
      ],
      [gogProgressFrame({ extra: 1 })],
      [
        gogProgressFrame({
          progress: {
            bytes: '',
            eta: '',
            percent: 1,
            diskSpeed: 1,
            downSpeed: 1,
            file: 'f'
          }
        })
      ],
      [gogProgressFrame(), 1]
    ]
  },
  // 92.1-06 (D-12): the install stall watchdog's pause while a GOG install waits on the user (`setup.rs` `AwaitingUser`)
  gogInstallAwaitingUser: {
    valid: [
      [{ appName: '1207658930', awaiting: true }],
      [{ appName: '1207658930', awaiting: false }]
    ],
    invalid: [
      [],
      [{}],
      [{ appName: '1207658930' }],
      [{ awaiting: true }],
      [{ appName: '', awaiting: true }],
      [{ appName: '1207658930', awaiting: 'yes' }],
      [{ appName: '1207658930', awaiting: true, extra: 1 }],
      [{ appName: '1207658930', awaiting: true }, 1]
    ]
  },
  // 92.3-01 (D-14): one rev of Rust's Amazon library state, for the sidecar's read-only mirror (the crate's `mirror.rs`)
  nileLibraryChanged: {
    valid: [
      [nileLibraryFrame()],
      [
        nileLibraryFrame({
          kind: 'full',
          removed: []
        })
      ],
      [nileLibraryFrame({ kind: 'removed', entries: [], installed: [] })],
      // a full frame with nothing in it (an empty library)
      [
        nileLibraryFrame({
          rev: 0,
          kind: 'full',
          entries: [],
          installed: [],
          removed: []
        })
      ],
      // nile's own record may carry a key the schema does not name, and a record with no size (an old `installed.json`)
      [
        nileLibraryFrame({
          installed: [
            {
              appName: 'a',
              info: { id: 'a', version: '1', path: '/p', extra: true }
            }
          ]
        })
      ],
      [nileLibraryFrame({ installed: [{ appName: 'a', info: { id: 'a' } }] })]
    ],
    invalid: [
      [],
      [{}],
      // a wrong type or a missing key on the frame
      [nileLibraryFrame({ rev: 'x' })],
      [nileLibraryFrame({ rev: -1 })],
      [nileLibraryFrame({ rev: 1.5 })],
      [nileLibraryFrame({ kind: 'partial' })],
      [nileLibraryFrame({ kind: undefined })],
      [nileLibraryFrame({ entries: undefined })],
      [nileLibraryFrame({ installed: undefined })],
      [nileLibraryFrame({ removed: undefined })],
      [nileLibraryFrame({ removed: [1] })],
      // the kind's own rules: a full frame removes nothing, a removed frame carries no entries
      [nileLibraryFrame({ kind: 'full' })],
      [nileLibraryFrame({ kind: 'removed' })],
      // an extra key, on the frame, an entry or an installed pair
      [nileLibraryFrame({ extra: 1 })],
      [nileLibraryFrame({ entries: [{ ...nileGameInfoFixture(), extra: 1 }] })],
      [nileLibraryFrame({ entries: [gogGameInfoFixture()] })],
      [
        nileLibraryFrame({
          installed: [{ appName: 'a', info: { id: 'a' }, x: 1 }]
        })
      ],
      // a record with no id, or a bare entry where a pair is expected
      [nileLibraryFrame({ installed: [{ appName: 'a', info: { x: 1 } }] })],
      [nileLibraryFrame({ installed: [{ app_name: 'a' }] })],
      // no account field rides on it
      [nileLibraryFrame({ account: 'x' })],
      // a second argument
      [nileLibraryFrame(), 1]
    ]
  },
  // 92.3-01 (D-12): the Rust Amazon install or update's progress, the crate's exact shape (`progress.rs`, `Progress::payload`); a
  // number the parser could not read is `null`
  nileProgress: {
    valid: [
      [nileProgressFrame()],
      [
        nileProgressFrame({
          status: 'updating',
          progress: {
            bytes: '',
            eta: '',
            percent: null,
            diskSpeed: null,
            downSpeed: null
          }
        })
      ]
    ],
    invalid: [
      [],
      [nileProgressFrame({ runner: 'gog' })],
      [nileProgressFrame({ runner: undefined })],
      [nileProgressFrame({ status: 'repairing' })],
      [nileProgressFrame({ appName: '' })],
      [nileProgressFrame({ progress: undefined })],
      [nileProgressFrame({ progress: { bytes: 5, eta: '', percent: 1 } })],
      [nileProgressFrame({ extra: 1 })],
      [
        nileProgressFrame({
          progress: {
            bytes: '',
            eta: '',
            percent: 1,
            diskSpeed: 1,
            downSpeed: 1,
            file: 'f'
          }
        })
      ],
      [nileProgressFrame(), 1]
    ]
  },
  // 92.3-01 (D-12): the install stall watchdog's pause while an Amazon install waits on the user (`setup.rs` `AwaitingUser`)
  nileInstallAwaitingUser: {
    valid: [
      [{ appName: 'amzn1.adg.product.x', awaiting: true }],
      [{ appName: 'amzn1.adg.product.x', awaiting: false }]
    ],
    invalid: [
      [],
      [{}],
      [{ appName: 'amzn1.adg.product.x' }],
      [{ awaiting: true }],
      [{ appName: '', awaiting: true }],
      [{ appName: 'amzn1.adg.product.x', awaiting: 'yes' }],
      [{ appName: 'amzn1.adg.product.x', awaiting: true, extra: 1 }],
      [{ appName: 'amzn1.adg.product.x', awaiting: true }, 1]
    ]
  },
  // 93-14 (D-17): the download manager's hand-off of a Steam run to the TS bridge drivers, one shape per mode. Deleted in Phase 98.
  downloadsBridgeRun: {
    valid: [
      [bridgeRun('router', null)],
      [
        bridgeRun('install', {
          route: 'bridge',
          forceWindowsViaBottle: false,
          nativeOrphan: true
        })
      ],
      [bridgeRun('update', { unattended: true, optInDlc: null })],
      [bridgeRun('update', { unattended: false, optInDlc: ['730'] })],
      [bridgeRun('settle', { result: { status: 'error', timedOut: true } })]
    ],
    invalid: [
      [],
      [{}],
      [bridgeRun('uninstall', null)],
      [bridgeRun('router', {})],
      [bridgeRun('install', null)],
      [bridgeRun('update', { unattended: true })],
      [bridgeRun('update', { unattended: true, optInDlc: ['x'] })],
      [bridgeRun('settle', { result: {} })],
      [{ ...bridgeRun('router', null), runToken: '' }],
      [{ ...bridgeRun('router', null), extra: 1 }],
      [
        {
          ...bridgeRun('router', null),
          element: { params: { appName: '../620', runner: 'steam' } }
        }
      ],
      [
        {
          ...bridgeRun('router', null),
          element: { params: { appName: '620', runner: 'gog' } }
        }
      ],
      [bridgeRun('router', null), 1]
    ]
  },
  downloadsBridgeCancel: {
    valid: [[{ runToken: 'dl-1' }]],
    invalid: [
      [],
      [{}],
      [{ runToken: '' }],
      [{ runToken: 1 }],
      [{ runToken: 'dl-1', extra: 1 }],
      [{ runToken: 'dl-1' }, 1]
    ]
  },
  // 92.1-11 (D-17): the GOG boot's redistributables update, the download-queue element Rust builds (`redist::queue_element`)
  gogRedistQueued: {
    valid: [
      [redistElement()],
      [redistElement({}, { size: '12 MB' })],
      [redistElement({ addToQueueTime: 0 })]
    ],
    invalid: [
      [],
      [{}],
      [redistElement({ type: 'install' })],
      [redistElement({ extra: 1 })],
      [redistElement({}, { extra: 1 })],
      [redistElement({}, { appName: '1207658930' })],
      [redistElement({}, { runner: 'legendary' })],
      [redistElement({}, { path: '' })],
      [redistElement({}, { platformToInstall: 'osx' })],
      [redistElement({}, { gameInfo: null })],
      [redistElement({ addToQueueTime: 'now' })],
      [redistElement({ startTime: undefined })],
      [redistElement(), 1]
    ]
  },
  // 92.1-11 (D-17): a native Mac GOG title settled on a 32-bit verdict; only the name is sent
  gogMacArchVerdict: {
    valid: [[{ appName: '1207658930' }]],
    invalid: [
      [],
      [{}],
      [{ appName: '' }],
      [{ appName: 'a'.repeat(257) }],
      [{ appName: '1207658930', verdict: '32' }],
      [{ appName: 1207658930 }],
      [{ appName: '1207658930' }, 1]
    ]
  },
  // 85-10 store_dispatch.rs send_mirror_event: one answer per sidecar store frame
  storeMirrorEvent: {
    valid: [
      [
        {
          store: 'store_cache/wikigameinfo',
          rev: 3,
          op: 'applied',
          originSeq: 7
        }
      ],
      [
        {
          store: 'store/config',
          rev: 0,
          op: 'flushed',
          originSeq: 9007199254740991
        }
      ],
      [
        {
          store: 'store_cache/wikigameinfo',
          rev: 0,
          op: 'refused',
          originSeq: 1,
          reason: 'not-owned'
        }
      ],
      // 85-17: a write from another origin, named the way a frame names one
      [
        {
          store: 'store/config',
          rev: 4,
          op: 'changed',
          key: 'theme',
          valueJson: '"dark"'
        }
      ],
      [{ store: 'store/config', rev: 5, op: 'changed', key: 'theme' }],
      [{ store: 'store/config', rev: 6, op: 'changed', valueJson: '{}' }],
      [{ store: 'store/config', rev: 7, op: 'changed' }]
    ],
    invalid: [
      [],
      [{ store: '', rev: 1, op: 'applied', originSeq: 1 }],
      [{ store: 's', rev: -1, op: 'applied', originSeq: 1 }],
      [{ store: 's', rev: 1.5, op: 'applied', originSeq: 1 }],
      [{ store: 's', rev: 1, op: 'applied', originSeq: 0 }],
      [{ store: 's', rev: 1, op: 'nack', originSeq: 1 }],
      [{ store: 's', rev: 1, op: 'refused', originSeq: 1, reason: 'why' }],
      [{ store: 's', rev: 1, op: 'applied', originSeq: 1, extra: 1 }],
      [{ store: 's', rev: 1, op: 'applied' }],
      [{ store: 's', rev: 0, op: 'changed' }],
      [{ store: 's', rev: 1, op: 'changed', originSeq: 1 }],
      [{ store: 's', rev: 1, op: 'changed', key: '' }],
      [{ store: 's', rev: 1, op: 'changed', valueJson: 1 }],
      [{ store: 's', rev: 1, op: 'applied', originSeq: 1, key: 'k' }]
    ]
  }
}

describe('sidecarInternal schemas', () => {
  expectFixtureCoverage(sidecarInternalInvokeArgs, invokeTable)
  expectFixtureCoverage(sidecarInternalSendArgs, sendTable)
  runFixtureTable(sidecarInternalInvokeArgs, invokeTable)
  runFixtureTable(sidecarInternalSendArgs, sendTable)

  it('registers the twenty-five channels with the right kind and caller', () => {
    const shell = [
      'health',
      'trayResolveRunner',
      'handleProtocolUrl',
      'shellWindowFocused',
      'storeMirrorEvent',
      'launchManagerCall',
      'steamLibraryChanged',
      'steamMacArchVerdict',
      'legendaryMacArchVerdict',
      'steamSignInChanged',
      'steamCredentialsMissingChanged',
      'steamInstallProgress',
      'runnerOutput',
      'runnerSpawned',
      'legendaryProgress',
      'legendaryLibraryChanged',
      'gogLibraryChanged',
      'gogProgress',
      'gogInstallAwaitingUser',
      'gogRedistQueued',
      'gogMacArchVerdict',
      'nileLibraryChanged',
      'nileProgress',
      'nileInstallAwaitingUser',
      'downloadsBridgeRun',
      'downloadsBridgeCancel'
    ]
    for (const k of Object.keys(sidecarInternalInvokeArgs)) {
      expect(defined(channelSchemas[k], k).kind).toBe('invoke')
      expect(defined(channelSchemas[k], k).caller).toBe(
        shell.includes(k) ? 'shell' : 'renderer'
      )
    }
    for (const k of Object.keys(sidecarInternalSendArgs)) {
      expect(defined(channelSchemas[k], k).kind).toBe('send')
      expect(defined(channelSchemas[k], k).caller).toBe(
        shell.includes(k) ? 'shell' : 'renderer'
      )
    }
    // 2026-12-04 (90.1-26): 19 -> 16, the three depot callback channels (depotCdnToken,
    // depotManifestRequestCode, depotJobEvent) are deleted with depotHostRegistration.ts.
    // 2026-12-05 (90.2-25): 16 -> 15, steamAdoptionState: Rust's steamlaunch slice handles the reading in process.
    // 2026-12-08 (merge of phase 91 into main): 16 -> 17, legendaryProgress (91-19), the Rust Epic install
    // or update's progress frame.
    // 2026-12-11 (96.2-14): 17 -> 18, steamBridgeSessionEvent, the Rust bridge session's event for the arms 97 serves.
    // 2026-12-11 (96.2-21): 18 -> 17, engineDeadlineFired, the fired bridge deadline's frame, is deleted (SC2).
    // 2026-12-08 (91.1-14): 17 -> 18, legendaryLibraryChanged, the Rust Epic library's frame feed.
    // 2026-12-13 (92.1-06): 19 -> 23, gogLibraryChanged, gogProgress, gogInstallAwaitingUser and gogSignInChanged, the
    // Rust GOG frames the sidecar listens for.
    // 2026-12-13 (92.1-11): 23 -> 25, gogRedistQueued and gogMacArchVerdict, the GOG boot's two hand-offs.
    // 2026-12-15 (97.3-13): 25 -> 24, steamBridgeSessionEvent is deleted (the session reactions run in Rust).
    // 2026-12-15 (97.3-16): 24 -> 23, engineSelectionChanged is deleted (the sidecar's engine selection view is gone; the shell no longer sends it).
    // 2026-12-17 (92.3-01): 23 -> 26, nileLibraryChanged, nileProgress and nileInstallAwaitingUser, the Rust Amazon frames the sidecar
    // listens for (`nileSignInChanged` has none: the shell's sign-in owner consumes it).
    // 2026-12-17 (93-14): 25 -> 27, downloadsBridgeRun and downloadsBridgeCancel, the download manager's bridge hand-off.
    // 2026-12-17 (92.3-14): 26 -> 25, `gogSignInChanged` and `humbleSignInChanged` are deleted (the shell's sign-in owner consumes
    // both) and `steamCredentialsMissingChanged` is added (the owner's Steam flag write, Decision D).
    expect(
      Object.keys(sidecarInternalInvokeArgs).length +
        Object.keys(sidecarInternalSendArgs).length
    ).toBe(27)
  })

  it('has no schema for nileSignInChanged (92.3-01, Decision B), gogSignInChanged or humbleSignInChanged (92.3-14): the shell consumes them, the sidecar never hears them', () => {
    for (const name of [
      'nileSignInChanged',
      'gogSignInChanged',
      'humbleSignInChanged'
    ]) {
      expect(channelSchemas[name]).toBeUndefined()
    }
  })

  it('pins the legendaryLibraryChanged frame keys against the Rust crate', () => {
    expect(Object.keys(legendaryLibraryChanged.shape).sort()).toEqual(
      [...LEGENDARY_LIBRARY_FRAME_KEYS].sort()
    )
  })

  it('has no channel for a fired bridge deadline (96.2-21, SC2): a send of it is refused, there is no schema to take it', () => {
    expect('engineDeadlineFired' in sidecarInternalSendArgs).toBe(false)
    expect('engineDeadlineFired' in sidecarInternalInvokeArgs).toBe(false)
    expect(channelSchemas['engineDeadlineFired']).toBeUndefined()
  })

  it('engineSelectionChanged is retired (97.3-16): the shell sends no frame and no schema names it', () => {
    expect('engineSelectionChanged' in sidecarInternalSendArgs).toBe(false)
    expect(channelSchemas['engineSelectionChanged']).toBeUndefined()
  })
})
