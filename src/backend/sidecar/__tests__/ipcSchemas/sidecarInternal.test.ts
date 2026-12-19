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

function bridgeRun(mode: string, answer: unknown) {
  return {
    runToken: 'dl-1',
    mode,
    element: { type: 'install', params: { appName: '620', runner: 'steam' } },
    answer
  }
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
const invokeTable: FixtureTable<typeof sidecarInternalInvokeArgs> = {
  // terminate_veto.rs sends an empty arg list
  health: noArgs,
  // main.rs / single_instance.rs: [Value::String(url)]
  handleProtocolUrl: {
    valid: [['gamelib://launch/steam/220']],
    invalid: [[], [''], [1], ['gamelib://x'.padEnd(9000, 'x')]]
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
  // 98-09: one publish of the Rust connectivity owner, for the sidecar's read-only mirror
  connectivityMirror: {
    valid: [
      [{ status: 'online', retryIn: 0, epoch: 'e', seq: 1 }],
      [{ status: 'check-online', retryIn: 5, epoch: 'e', seq: 2 }],
      [{ status: 'offline', retryIn: 0, epoch: 'e', seq: 0 }]
    ],
    invalid: [
      [],
      [{}],
      [{ status: 'banana', retryIn: 0, epoch: 'e', seq: 1 }],
      [{ status: 'online', retryIn: -1, epoch: 'e', seq: 1 }],
      [{ status: 'online', retryIn: 0.5, epoch: 'e', seq: 1 }],
      [{ status: 'online', retryIn: 0, epoch: '', seq: 1 }],
      [{ status: 'online', retryIn: 0, epoch: 'e', seq: -1 }],
      [{ status: 'online', retryIn: 0, epoch: 'e' }],
      [{ status: 'online', retryIn: 0, epoch: 'e', seq: 1, extra: 1 }],
      [{ status: 'online', retryIn: 0, epoch: 'e', seq: 1 }, 1]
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

  // 98.2-01 (2026-12-19): 20 -> 19, the manager-hook channel is retired.
  // 98.2-07 (2026-12-19): 19 -> 18, the tray's runner lookup channel is retired.
  // 98.2-17 (2026-12-20): 18 -> 17, the window-focus frame is retired (the reconcile is the shell's).
  it('registers the seventeen channels with the right kind and caller', () => {
    const shell = [
      'health',
      'handleProtocolUrl',
      'storeMirrorEvent',
      'steamLibraryChanged',
      'steamMacArchVerdict',
      'legendaryMacArchVerdict',
      'steamSignInChanged',
      'steamCredentialsMissingChanged',
      'connectivityMirror',
      'runnerOutput',
      'runnerSpawned',
      'legendaryLibraryChanged',
      'gogLibraryChanged',
      'gogMacArchVerdict',
      'nileLibraryChanged',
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
    // 2026-12-17 (93-18): 27 -> 26, gogRedistQueued is deleted (the shell enqueues the redistributables itself).
    // 2026-12-17 (93-22): 26 -> 20, the four progress frames and the two awaiting-user frames are deleted (the install stall
    // watchdog is Rust and reads the in-process install observer).
    expect(
      Object.keys(sidecarInternalInvokeArgs).length +
        Object.keys(sidecarInternalSendArgs).length
    ).toBe(17) // 18 -> 17, 98.2-17 (2026-12-20): `shellWindowFocused` is deleted; 19 -> 18, 98.2-07 (2026-12-19): `trayResolveRunner` is deleted; 20 -> 19, Phase 98 Plan 05 (2026-12-18, D-10): `devSweepEpicCookieDomain` is deleted; 19 -> 20, Phase 98 Plan 09 (2026-12-18): `connectivityMirror` is added; 20 -> 19, 98.2-01 (2026-12-19): `launchManagerCall` is deleted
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
