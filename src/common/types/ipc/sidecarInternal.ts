/**
 * Schemas for channels no `<Domain>` file declares (Phase 67, plan 18; RESEARCH open question 2).
 *
 * These are shell-originated (`health`, `trayResolveRunner`, `shellWindowFocused`,
 * `handleProtocolUrl`, the steam-poll callbacks, `storeMirrorEvent`), and the
 * DEV-ONLY `devSweepEpicCookieDomain` (deliberately not on the preload surface; see
 * devEpicCookieSweepRegistration.ts). They are NOT part of the `ipc/index.ts` umbrella types, so
 * they never appear on `window.api`. The map names carry no Sync/Async suffix so the census
 * parser (`ipcDomainParse`) does not treat them as a declared domain part.
 *
 * Envelope checks only (D-05, D-07): the `gamelib://` prefix check stays in bootstrap.ts, the
 * Epic-domain gate stays in the Rust arm, and store field policy is the shell's
 * (`storeChannels.json`, `store_policy.rs`).
 */
import { z } from 'zod'

import {
  gogGameInfoSchema,
  legendaryGameInfoSchema,
  nileGameInfoSchema,
  steamGameInfoSchema
} from './gameInfoSchema'
import { nonEmptyString } from './schemaTypes'

// Phase 85 (FND-06): what the shell tells the sidecar's mirror about a Rust-owned store, in the
// host's rev order. Keep in lockstep with `store_dispatch.rs` (`reply`, `mirror_event_for`).
// An answer to one sidecar store frame (`kind:"store"`) names the frame's `seq` as `originSeq` (a
// JS-safe positive integer); `rev` is the store's change count (0 when the store was never opened);
// `reason` rides only a `refused`. A `changed` event (85-17) reports a write from another origin (the
// renderer, a Rust module) the way a frame names one: `key` and `valueJson` a set, `key` alone a
// delete, `valueJson` alone a replace, neither a clear. `valueJson` is unbounded here, as a frame's is
// bounded only by the frame size the shell accepts.
const storeMirrorAck = z.strictObject({
  store: nonEmptyString(128),
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  op: z.enum(['applied', 'refused', 'flushed']),
  originSeq: z.number().int().positive().max(Number.MAX_SAFE_INTEGER),
  reason: z
    .enum(['read-only', 'evicted', 'rejected', 'io', 'not-owned'])
    .optional()
})
const storeMirrorChanged = z.strictObject({
  store: nonEmptyString(128),
  rev: z.number().int().positive().max(Number.MAX_SAFE_INTEGER),
  op: z.literal('changed'),
  key: nonEmptyString(65536).optional(),
  valueJson: z.string().optional()
})
const storeMirrorEvent = z.discriminatedUnion('op', [
  storeMirrorAck,
  storeMirrorChanged
])

// 97.3-16: the `engineSelectionChanged` frame (87-42, D-24) is retired with the sidecar's engine selection view; the shell no longer sends it.

// Phase 89 (89-15, D-01, D-02): what Rust's Steam library owner tells the sidecar's read-only mirror. Keep in lockstep with
// `gamelib-steamlib` `mirror.rs` (`MirrorFrame::to_value`, `Snapshot::to_value`) and `updates.rs` (`UpdateState`). A
// `steamLibraryChanged` frame is one owner `rev`: `upserts` are whole entries (the strict Steam GameInfo schema, at most
// 20000 as one Refresh can carry), `removed` are appIds, `bridgeFailed` is the whole set when it changed and `updates` a
// list of `{ appId, state }` where a null state drops the app's. Every array is bounded so one frame cannot be oversized.
const steamLibraryMax = 20000
const steamLibraryAppId = z.string().regex(/^\d{1,10}$/)
const steamLibraryRev = z
  .number()
  .int()
  .nonnegative()
  .max(Number.MAX_SAFE_INTEGER)
const steamLibraryCount = z
  .number()
  .int()
  .nonnegative()
  .max(Number.MAX_SAFE_INTEGER)
const steamUpdateState = z.strictObject({
  appId: steamLibraryAppId,
  kind: z.enum(['bridge', 'registered']),
  state: z.enum(['stale', 'current', 'unknown']),
  installedBuild: z.string().max(256),
  targetBuild: z.string().max(256).optional(),
  branch: z.string().max(256),
  reason: z
    .enum([
      'branch-unresolved',
      'pics-timeout',
      'pics-failed',
      'acf-unreadable'
    ])
    .optional(),
  checkedAt: steamLibraryCount,
  pending: z
    .strictObject({
      bytesToDownload: steamLibraryCount,
      bytesDownloaded: steamLibraryCount,
      scheduledAutoUpdate: steamLibraryCount
    })
    .optional(),
  estimate: z
    .strictObject({
      targetBuild: z.string().max(256),
      downloadBytes: steamLibraryCount,
      peakBytes: steamLibraryCount,
      oldManifestAvailable: z.boolean(),
      computedAt: steamLibraryCount
    })
    .optional()
})
const steamLibraryChanged = z.strictObject({
  rev: steamLibraryRev,
  full: z.boolean(),
  upserts: z.array(steamGameInfoSchema).max(steamLibraryMax),
  removed: z.array(steamLibraryAppId).max(steamLibraryMax),
  syncedAt: steamLibraryCount.optional(),
  bridgeFailed: z.array(steamLibraryAppId).max(steamLibraryMax).optional(),
  updates: z
    .array(
      z.strictObject({
        appId: steamLibraryAppId,
        state: steamUpdateState.nullable()
      })
    )
    .max(steamLibraryMax)
    .optional()
})
// Phase 91.1 (91.1-14, D-23): what Rust's Epic library state tells the sidecar's read-only mirror. Keep in lockstep with
// `gamelib-legendary` `mirror.rs` (`LegendaryMirrorFrame::to_value`, `LegendarySnapshot::to_value`, `INSTALLED_INFO_KEYS`). A
// `legendaryLibraryChanged` frame is one library `rev`: `games` are whole entries (the strict legendary GameInfo schema),
// `installed` are `{ appName, info }` pairs (the installed map's key and its `installed.json` entry, cut to the keys legendary
// writes), `removedGames` and `removedInstalled` are app names, and `allGames`, when present, is the whole account set
// (always on a full frame, and whenever the set moved). `full: true` means the frame is the whole picture: the mirror replaces
// what it holds. Every array is bounded so one frame cannot be oversized. Shell-only (T-91.1-31).
const legendaryLibraryMax = 20000
const legendaryLibraryRev = z
  .number()
  .int()
  .nonnegative()
  .max(Number.MAX_SAFE_INTEGER)
const legendaryAppName = z.string().max(256)
// The fields of `InstalledJsonMetadata` (legendary.ts); each optional because a third-party entry carries only `app_name` and
// `platform`. `prereq_info` is legendary's own blob (null when the title has none), the one loose member, bounded. Legendary
// writes `null` for `manifest_path` (an install made without an override manifest), `save_path` and `prereq_info`, so those
// three take null as the real file holds it (91.2-32: a null `manifest_path` got every snapshot refused on v0.15.4). Rust's
// `project_installed` leaves a null out of the wire anyway; the schema matches the file so it can never refuse one again.
const legendaryInstalledInfo = z.strictObject({
  app_name: z.string().max(256).optional(),
  base_urls: z.array(z.string().max(4096)).max(4096).optional(),
  can_run_offline: z.boolean().optional(),
  egl_guid: z.string().max(4096).optional(),
  executable: z.string().max(4096).optional(),
  install_path: z.string().max(4096).optional(),
  install_size: z.number().optional(),
  install_tags: z.array(z.string().max(4096)).max(4096).optional(),
  is_dlc: z.boolean().optional(),
  launch_parameters: z.string().max(65536).optional(),
  manifest_path: z.string().max(4096).nullable().optional(),
  needs_verification: z.boolean().optional(),
  platform: z.string().max(256).optional(),
  prereq_info: z.looseObject({}).nullable().optional(),
  requires_ot: z.boolean().optional(),
  save_path: z.string().max(4096).nullable().optional(),
  title: z.string().max(4096).optional(),
  version: z.string().max(4096).optional()
})
export const legendaryLibraryChanged = z.strictObject({
  rev: legendaryLibraryRev,
  full: z.boolean(),
  games: z.array(legendaryGameInfoSchema).max(legendaryLibraryMax),
  installed: z
    .array(
      z.strictObject({
        appName: z.string().max(256),
        info: legendaryInstalledInfo
      })
    )
    .max(legendaryLibraryMax),
  removedGames: z.array(legendaryAppName).max(legendaryLibraryMax),
  removedInstalled: z.array(z.string().max(256)).max(legendaryLibraryMax),
  allGames: z.array(z.string().max(256)).max(legendaryLibraryMax).optional()
})
// Phase 89 (89-15, D-27): the one-way frame the Rust steam poll sink sends the sidecar for the state that stays TS-side
// (the i386 recovery prompt). No ack and no reply: the owner has already applied the state, so a frame lost or dropped
// here costs a prompt, never a state. Keep in lockstep with `gamelib-steamlib` `mac_arch.rs` (`MAC_ARCH_VERDICT_FRAME`).
// The adoption reading (`ADOPTION_STATE_FRAME`) is handled in process by Rust's steamlaunch slice since 90.2-25.
const steamMacArchVerdict = z.strictObject({
  appId: steamLibraryAppId,
  verdict: z.enum(['32', '64'])
})
// Phase 91.2 (91.2-08, D-48 bits32): the one-way frame the Rust Epic library sends when a native Mac title settles on a 32-bit
// verdict, so the sidecar queues the "install the Windows version" offer the TS sweep used to queue. No ack and no reply: the
// verdict is already recorded and applied, so a frame lost here costs an offer, never a state. Only `'32'` is ever sent (a
// 64-bit verdict needs nothing from TS). Keep in lockstep with `gamelib-legendary` `library.rs` (`MAC_ARCH_VERDICT_FRAME`).
const legendaryMacArchVerdict = z.strictObject({
  appName: z.string().min(1).max(256),
  verdict: z.literal('32')
})
// Phase 90 (90-14, P-10): a Steam sign-in change, sent by the Rust Steam services (`gamelib-steamsvc`'s `SignInSink`, through
// the shell's `ShellSignInSink`), ack-less, labels only: no token, account name or SteamID. Since 92.3-14 the shell's sign-in
// owner notes and applies it and still forwards it, because the TypeScript Steam session holds one thing the owner cannot reach:
// its leases, dropped on `signedOut`. A `verdict` carries its outcome and the others carry none. Keep in lockstep with
// `steamsvc_dispatch.rs` (`SIGN_IN_FRAME`, `sign_in_payload`).
const steamSignInChanged = z
  .strictObject({
    kind: z.enum(['signedIn', 'signedOut', 'verdict']),
    outcome: z.enum(['healthy', 'expired', 'unknown']).optional()
  })
  .refine(
    ({ kind, outcome }) => (kind === 'verdict') === (outcome !== undefined),
    'a verdict carries an outcome, and no other kind does'
  )
// Phase 92.3 (92.3-14, Decision D): the shell's sign-in owner writes Steam's `credentialsMissing` flag by this one-way frame,
// because the Steam config store stays TypeScript until Phase 98 and the owner never touches its file. One boolean, nothing
// else: `true` sets the key in the Steam config store, `false` deletes it. Sent only by the owner's flag store
// (`signin_dispatch.rs`, `STEAM_FLAG_FRAME`); keep the channel name in lockstep with it. Deleted in Phase 98.
const steamCredentialsMissingChanged = z.strictObject({
  credentialsMissing: z.boolean()
})
// Phase 90.1 (90.1-20, Headline 4, Pitfall 1): one progress payload of a Rust Steam install (`gamelib-steaminstall`'s
// `ProgressMapper`, through the shell's `ShellFrontend::bus`), ack-less and ordered. The sidecar re-emits it on its event
// bus so the download manager's stall watchdog (`withStallTimeout`, `progressUpdate-<appName>`) re-arms during a Rust
// install; without it every install longer than the no-progress window is aborted. Labels and counts only: the event
// names the game's numeric app id and the payload is the mapper's bounded `GameStatus` progress shape, with the event
// and the payload naming the same game. Keep in lockstep with `progress.rs` (`ProgressMapper::on_progress`) and
// `steaminstall_dispatch.rs` (`PROGRESS_FRAME`, `progress_frame_payload`, `sidecar_progress_frame`: the shell's filter
// frames only a `progressUpdate-*` advance whose status is `installing` or `repairing`, the two words this schema admits, so
// a new status word must be added there too or its frames are dropped silently).
const steamInstallProgressSpeed = z.number().finite().nonnegative().max(1e9)
const steamInstallProgressPayload = z.strictObject({
  appName: steamLibraryAppId,
  runner: z.literal('steam'),
  status: z.enum(['installing', 'repairing']),
  progress: z.strictObject({
    percent: z.number().finite().min(0).max(100),
    bytes: z.string().max(64),
    eta: z.string().max(64),
    downSpeed: steamInstallProgressSpeed,
    diskSpeed: steamInstallProgressSpeed
  })
})
const steamInstallProgress = z
  .strictObject({
    event: z.string().regex(/^progressUpdate-[0-9]{1,10}$/),
    payload: steamInstallProgressPayload
  })
  .refine(
    ({ event, payload }) => event === `progressUpdate-${payload.appName}`,
    'the event and the payload name the same game'
  )
/** The answer to `steamlib_snapshot`, validated by the boot pull before the mirror takes it. */
export const steamLibrarySnapshotReply = z.strictObject({
  rev: steamLibraryRev,
  games: z.array(steamGameInfoSchema).max(steamLibraryMax),
  syncedAt: steamLibraryCount.nullable(),
  bridgeFailed: z.array(steamLibraryAppId).max(steamLibraryMax),
  updates: z.array(steamUpdateState).max(steamLibraryMax)
})

// Phase 88.2 (88.2-15, D-02): output of a runner call that watches its stream, and the spawn of its child. The shell sends
// them on the sidecar's stdin before the call's reply, so they reach the stream that asked in order; `seq` numbers a
// stream's chunks from 0 and the stream table delivers by it. `chunk` is bounded by the largest read of a child (64 KiB)
// and the tail of a game's capture file with room to spare, so a legitimate frame is never refused for its size. Never
// renderer-reachable.
const runnerStreamId = nonEmptyString(256)
const runnerOutputFrame = z.strictObject({
  streamId: runnerStreamId,
  seq: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  pipe: z.enum(['stdout', 'stderr']),
  chunk: z.string().max(4 * 1024 * 1024)
})
const runnerSpawnedFrame = z.strictObject({
  streamId: runnerStreamId,
  pid: z.number().int().positive().max(0xffffffff)
})

// Phase 91 (D-14): the Rust Epic install and update's progress, one frame per parser update, carrying the TS `GameStatus` the
// renderer's `progressUpdate` message carries (`{ appName, runner: 'legendary', status, progress }`). 91-14 (`progress_sink.rs`)
// is the sender, 91-20 adds the listener that turns it back into the backend bus `progressUpdate-<app>` event the install-stall
// watchdog re-arms on, and Phase 93 deletes both with the watchdog. A speed the parser could not read is `null`, as
// `JSON.stringify` writes a non-finite one (`js::json_number`); a manifest with no total (zero or unknown) has no percent, so
// the key is absent (91.2-17, `legendary-progress-no-total-is-indeterminate`). Never renderer-reachable (T-91-44).
const legendaryProgressFrame = z.strictObject({
  appName: nonEmptyString(256),
  runner: z.literal('legendary'),
  status: z.enum(['installing', 'updating']),
  progress: z.strictObject({
    bytes: z.string().max(256),
    eta: z.string().max(256),
    percent: z.number().finite().optional(),
    diskSpeed: z.number().finite().nullable(),
    downSpeed: z.number().finite().nullable()
  })
})

// Phase 92.1 (92.1-06, D-14): what Rust's GOG library state tells the sidecar's read-only mirror. Keep in lockstep with
// `gamelib-gog` `mirror.rs` (`GogMirrorFrame::to_value`, `GogSnapshot::to_value`). A `gogLibraryChanged` frame is one library
// `rev`: `games` are whole entries as a read answers them (the strict GOG GameInfo schema, installed overlay included),
// `installed` are `{ appName, info }` pairs (the installed map's key and its whole `installed.json` entry), `removedGames` and
// `removedInstalled` are app names, and `missingInstallFolders` (D-09) is the whole set of installed games whose install folder
// is not on disk: a full frame and the snapshot always carry it, an incremental one carries it when the set moved. `full: true`
// means the frame is the whole picture: the mirror replaces what it holds. App names are strings, kept as strings even when they
// look like numbers. Every array is bounded so one frame cannot be oversized. Shell-only (T-92.1-14).
const gogLibraryMax = 20000
const gogLibraryFrameBase = z.strictObject({
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  full: z.boolean(),
  games: z.array(gogGameInfoSchema).max(gogLibraryMax),
  installed: z
    .array(
      z.strictObject({
        appName: z.string().max(256),
        info: gogGameInfoSchema.shape.install
      })
    )
    .max(gogLibraryMax),
  removedGames: z.array(z.string().max(256)).max(gogLibraryMax),
  removedInstalled: z.array(z.string().max(256)).max(gogLibraryMax),
  missingInstallFolders: z
    .array(z.string().max(256))
    .max(gogLibraryMax)
    .optional()
})
export const gogLibraryChanged = gogLibraryFrameBase.refine(
  ({ full, missingInstallFolders }) =>
    !full || missingInstallFolders !== undefined,
  'a full frame carries the missing install folders'
)
/**
 * The answer to `gog_library_snapshot`, validated by the boot pull before the mirror takes it: the frame's own member schemas,
 * so the two cannot drift, but strict and with `missingInstallFolders` required (a snapshot is the whole picture).
 */
export const gogLibrarySnapshotReply = gogLibraryFrameBase
  .pick({ rev: true, games: true, installed: true })
  .extend({
    missingInstallFolders: z.array(z.string().max(256)).max(gogLibraryMax)
  })
  .strict()
// Phase 92.1 (92.1-06, D-12): the Rust GOG install, update and repair's progress, one frame per parser update, carrying the
// `GameStatus` the renderer's `progressUpdate` message carries (`{ appName, runner: 'gog', status, progress }`; `progress.rs`
// `ChunkOutcome::payload`). `progress_sink.rs` is the sender and the listener turns it back into the backend bus
// `progressUpdate-<app>` event the install stall watchdog re-arms on; Phase 93 deletes both with the watchdog. A number the
// parser could not read is `null`, as `JSON.stringify` writes a non-finite one (`js::json_number`). Never renderer-reachable.
const gogProgressFrame = z.strictObject({
  appName: nonEmptyString(256),
  runner: z.literal('gog'),
  status: z.enum(['installing', 'updating']),
  progress: z.strictObject({
    bytes: z.string().max(256),
    eta: z.string().max(256),
    percent: z.number().finite().nullable(),
    diskSpeed: z.number().finite().nullable(),
    downSpeed: z.number().finite().nullable()
  })
})
// Phase 92.1 (92.1-06, D-12): the install stall watchdog's pause while a GOG install waits on the user (`setup.rs`
// `AwaitingUser`): `awaiting: true` when the wait begins and `false` when it ends, whatever ended it. The listener re-emits it as
// `installAwaitingUser-<app>` until Phase 93. Never renderer-reachable.
const gogInstallAwaitingUserFrame = z.strictObject({
  appName: nonEmptyString(256),
  awaiting: z.boolean()
})
// Phase 92.3 (92.3-01, D-14): what Rust's Amazon library state tells the sidecar's read-only mirror. Keep in lockstep with
// `gamelib-nile` `mirror.rs` (`NileMirrorFrame::to_value`, `NileSnapshot::to_value`). A `nileLibraryChanged` frame is one library
// `rev`: `entries` are whole library entries as a read answers them (the strict nile GameInfo schema, installed overlay included),
// `installed` are `{ appName, info }` pairs (the installed map's key and its whole `installed.json` record) and `removed` are the app
// names whose installed record went. `kind: "full"` is the whole picture (the mirror replaces what it holds; `removed` is empty);
// `"entries"` adds or replaces `entries` and `installed` and drops `removed` first; `"removed"` only drops (`entries` and `installed`
// are empty). App names are strings, kept as strings. Every array is bounded so one frame cannot be oversized. An installed record is
// nile's own (`{ id, version, path, size? }`), so the schema types those members and leaves any other key nile writes alone. No
// account field rides on it. Shell-only (T-92.3-04). The sign-in change (`nileSignInChanged`) has NO schema here: the shell's sign-in
// owner consumes it (Decision B).
const nileLibraryMax = 20000
const nileInstalledRecord = z.looseObject({
  id: z.string().max(256),
  version: z.string().max(4096).optional(),
  path: z.string().max(4096).optional(),
  size: z.number().finite().optional()
})
const nileLibraryFrameBase = z.strictObject({
  rev: z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER),
  kind: z.enum(['full', 'entries', 'removed']),
  entries: z.array(nileGameInfoSchema).max(nileLibraryMax),
  installed: z
    .array(
      z.strictObject({
        appName: z.string().max(256),
        info: nileInstalledRecord
      })
    )
    .max(nileLibraryMax),
  removed: z.array(z.string().max(256)).max(nileLibraryMax)
})
export const nileLibraryChanged = nileLibraryFrameBase.refine(
  ({ kind, entries, installed, removed }) =>
    kind === 'full'
      ? removed.length === 0
      : kind === 'removed'
        ? entries.length === 0 && installed.length === 0
        : true,
  'a full frame has no removals and a removed frame has no entries'
)
/**
 * The answer to `nile_library_snapshot`, validated by the boot pull before the mirror takes it: the frame's own member schemas, so the
 * two cannot drift, but strict (a snapshot is the whole picture, so it has no `kind` or `removed`).
 */
export const nileLibrarySnapshotReply = nileLibraryFrameBase
  .pick({ rev: true, entries: true, installed: true })
  .strict()
// Phase 92.3 (92.3-01, D-12): the Rust Amazon install and update's progress, one frame per parser update, carrying the `GameStatus`
// the renderer's `progressUpdate` message carries (`{ appName, runner: 'nile', status, progress }`; `progress.rs` `Progress::payload`).
// `progress_sink.rs` is the sender and the listener turns it back into the backend bus `progressUpdate-<app>` event the install stall
// watchdog re-arms on; Phase 93 deletes both with the watchdog. A number the parser could not read is `null`, as `JSON.stringify`
// writes a non-finite one (`js::json_number`). Never renderer-reachable.
const nileProgressFrame = z.strictObject({
  appName: nonEmptyString(256),
  runner: z.literal('nile'),
  status: z.enum(['installing', 'updating']),
  progress: z.strictObject({
    bytes: z.string().max(256),
    eta: z.string().max(256),
    percent: z.number().finite().nullable(),
    diskSpeed: z.number().finite().nullable(),
    downSpeed: z.number().finite().nullable()
  })
})
// Phase 92.3 (92.3-01, D-12): the install stall watchdog's pause while an Amazon install waits on the user (`setup.rs`
// `AwaitingUser`): `awaiting: true` when the wait begins and `false` when it ends, whatever ended it. The listener re-emits it as
// `installAwaitingUser-<app>` until Phase 93. Never renderer-reachable.
const nileInstallAwaitingUserFrame = z.strictObject({
  appName: nonEmptyString(256),
  awaiting: z.boolean()
})
// Phase 92.1 (92.1-11, D-17): the one-way frame Rust's GOG boot sends when its redistributables check found an update due: the
// download-queue element (`gamelib-gog` `redist::queue_element`, the shape `createRedistDMQueueElement` builds). The listener adds it
// to the download queue unless a `gog-redist` element is already queued. `gameInfo` is the library's own `gog-redist` entry and is
// only checked to be an object here. No ack: a lost frame costs the update until the next boot's check, never a state. Keep in
// lockstep with `gog_dispatch.rs` (`REDIST_QUEUED_FRAME`). Never renderer-reachable.
const gogRedistQueuedFrame = z.strictObject({
  type: z.literal('update'),
  params: z.strictObject({
    appName: z.literal('gog-redist'),
    runner: z.literal('gog'),
    path: z.string().min(1).max(4096),
    platformToInstall: z.literal('windows'),
    gameInfo: z.record(z.string(), z.unknown()),
    size: z.string().max(64)
  }),
  addToQueueTime: z.number().finite(),
  startTime: z.number().finite(),
  endTime: z.number().finite()
})
// Phase 92.1 (92.1-11, D-17): the one-way frame Rust's GOG Mac arch sweep sends for each native title it recorded as 32-bit, so the
// sidecar queues the "install the Windows version" offer. Only 32-bit is ever sent, so the frame carries the name alone. No ack: the
// verdict is recorded and applied before the frame, so a lost frame costs an offer, never a state. Keep in lockstep with
// `gog_dispatch.rs` (`MAC_ARCH_VERDICT_FRAME`). Never renderer-reachable.
const gogMacArchVerdictFrame = z.strictObject({
  appName: nonEmptyString(256)
})

// Phase 93 (93-14, D-17): the two one-way frames of the Rust download manager's temporary hand-off to the TypeScript bridge
// drivers, deleted in Phase 98. `downloadsBridgeRun` starts one run; the listener answers it with the `downloads_run_settled`
// op, naming the frame's `runToken`. `downloadsBridgeCancel` aborts that run, which then settles as `abort`. The element is the
// queue's own, checked here only for the app it names; the listener takes the install arguments out of it. Keep in lockstep
// with `downloads_handoff.rs`. Never renderer-reachable.
const downloadsBridgeRunToken = nonEmptyString(64)
const downloadsBridgeElement = z.looseObject({
  params: z.looseObject({
    appName: z.string().regex(/^\d{1,20}$/),
    runner: z.literal('steam')
  })
})
const downloadsBridgeRunFrame = z.discriminatedUnion('mode', [
  z.strictObject({
    runToken: downloadsBridgeRunToken,
    mode: z.literal('router'),
    element: downloadsBridgeElement,
    answer: z.null()
  }),
  z.strictObject({
    runToken: downloadsBridgeRunToken,
    mode: z.literal('install'),
    element: downloadsBridgeElement,
    answer: z.strictObject({
      route: z.literal('bridge'),
      forceWindowsViaBottle: z.boolean(),
      nativeOrphan: z.boolean()
    })
  }),
  z.strictObject({
    runToken: downloadsBridgeRunToken,
    mode: z.literal('update'),
    element: downloadsBridgeElement,
    answer: z.strictObject({
      unattended: z.boolean(),
      optInDlc: z.array(z.string().regex(/^\d+$/)).nullable()
    })
  }),
  z.strictObject({
    runToken: downloadsBridgeRunToken,
    mode: z.literal('settle'),
    element: downloadsBridgeElement,
    answer: z.strictObject({
      // The Rust install's own InstallResult, which may also carry `timedOut`; it is answered back as it came.
      result: z.looseObject({ status: z.enum(['done', 'abort', 'error']) })
    })
  })
])
const downloadsBridgeCancelFrame = z.strictObject({
  runToken: downloadsBridgeRunToken
})

// Phase 88.2 (88.2-20, D-26) and 88.3 (88.3-08): the shell's ManagerHooks call into the TS managers, `[op, payload]`. The
// op names the manager action and the payload is one strict object per op. 88.2's two ops carry `{ runner, appName }`
// (`game_title`, the title to show a person; `force_uninstall`, remove a game whose folder is gone from the installed
// list); 88.3's eight funnel ops carry the payloads `launch_dispatch.rs` sends (88.3-06). The app name is bounded as the crate
// bounds it (non-empty, 256), so a forged call is refused at the boundary. Never renderer-reachable.
//
// Phase 92.3 (92.3-18, 92.2-HANDOFF item 5): Steam is the only runner whose game ops the sidecar still answers. Rust answers
// the five game ops (`game_title`, `force_uninstall`, `launch_facts`, `launch`, `sync_saves`) for legendary, GOG, sideload and
// nile itself (`RoutedHooks`, an exhaustive match with no arm that falls through to the sidecar), so those payloads carry
// `runner: 'steam'` and a call for another runner is refused here. The wine write-back (`persist_bottle_wine_version`) stays
// open to every runner until Phase 98 moves the settings stores, and presence goes to the sidecar for every runner but GOG
// (GOG's presence is Rust's, 92.1-10).
const managerHookRunner = z.enum([
  'gog',
  'legendary',
  'nile',
  'sideload',
  'steam'
])
const steamHookRunner = z.literal('steam')
const presenceHookRunner = z.enum(['legendary', 'nile', 'sideload', 'steam'])
const managerHookGame = z.strictObject({
  runner: steamHookRunner,
  appName: nonEmptyString(256)
})
const presenceHookGame = z.strictObject({
  runner: presenceHookRunner,
  appName: nonEmptyString(256)
})
const hookGameOps = ['game_title', 'force_uninstall'] as const
const hookFunnelOps = [
  'launch_facts',
  'launch',
  'sync_saves',
  'set_presence',
  'clear_presence',
  'persist_bottle_wine_version',
  'update_gog_playtime',
  'wine_settings_write'
] as const

/** One ISO instant (`Date.prototype.toISOString` text) the shell sends for a playtime post. */
const hookInstant = z
  .string()
  .min(1)
  .max(64)
  .refine((text) => !Number.isNaN(new Date(text).getTime()), 'not an instant')

/**
 * The per-game log's state the funnel hands the `launch` op (`LogHandOffWire`): the typed `launch` target of the same game
 * the call names, the writer's own switch and whether the rotation is still owed (true only when the writer is not
 * disabled and nobody claimed it yet).
 */
const hookLogHandOff = z.strictObject({
  target: z.strictObject({
    kind: z.literal('game'),
    appName: nonEmptyString(256),
    runner: steamHookRunner,
    type: z.literal('launch')
  }),
  disabled: z.boolean(),
  rotate: z.boolean()
})

const hookLaunchPayload = z
  .strictObject({
    runner: steamHookRunner,
    appName: nonEmptyString(256),
    // The Play's launch option, opaque here (a `LaunchOption` the manager reads); an absent one is absent, never null.
    launchArguments: z.record(z.string(), z.unknown()).optional(),
    args: z.array(z.string().max(32768)).max(4096).optional(),
    skipVersionCheck: z.boolean().optional(),
    log: hookLogHandOff
  })
  .refine(
    ({ runner, appName, log }) =>
      log.target.runner === runner && log.target.appName === appName,
    'log target is another game'
  )

const hookSyncSavesPayload = z.strictObject({
  runner: steamHookRunner,
  appName: nonEmptyString(256),
  direction: z.enum(['--skip-upload', '--skip-download']),
  // The game settings' `savesPath` as stored: a game with none sends null (the TS passed undefined).
  savesPath: z.string().max(32768).nullable(),
  gogSaves: z
    .array(
      z.object({ name: z.string().max(4096), location: z.string().max(32768) })
    )
    .max(256)
})

const hookClearPresencePayload = z.strictObject({ runner: presenceHookRunner })

// The wine values are opaque here and narrowed to a wine installation by the handler (T-88.1-40, T-88.3-18).
const hookPersistBottleWinePayload = z.strictObject({
  runner: managerHookRunner,
  appName: nonEmptyString(256),
  wine: z.unknown()
})

const hookGogPlaytimePayload = z.strictObject({
  appName: nonEmptyString(256),
  start: hookInstant,
  end: hookInstant
})

const hookWineSettingsWritePayload = z.strictObject({
  appName: nonEmptyString(256),
  global: z.unknown().optional(),
  game: z.unknown().optional()
})

/** The eight funnel ops (88.3-06's `SidecarManagerHooks`), each `[op, strict payload]`. */
const funnelHookCall = z.union([
  z.tuple([z.literal('launch_facts'), managerHookGame]),
  z.tuple([z.literal('launch'), hookLaunchPayload]),
  z.tuple([z.literal('sync_saves'), hookSyncSavesPayload]),
  z.tuple([z.literal('set_presence'), presenceHookGame]),
  z.tuple([z.literal('clear_presence'), hookClearPresencePayload]),
  z.tuple([
    z.literal('persist_bottle_wine_version'),
    hookPersistBottleWinePayload
  ]),
  z.tuple([z.literal('update_gog_playtime'), hookGogPlaytimePayload]),
  z.tuple([z.literal('wine_settings_write'), hookWineSettingsWritePayload])
])
/**
 * One `launchManagerCall` as a union of strict per-op tuples (an op enum and one strict payload per op): the handler's
 * second validation, whose result is typed per op.
 */
export const launchManagerCallUnion = z.union([
  z.tuple([z.literal('game_title'), managerHookGame]),
  z.tuple([z.literal('force_uninstall'), managerHookGame]),
  funnelHookCall
])

/** The op names a `launchManagerCall` carries, in the order the shell sends them. */
export const LAUNCH_MANAGER_OPS = [...hookGameOps, ...hookFunnelOps] as const

/** One funnel hook call (`[op, payload]`) as validated off the wire (88.3-08). */
export type FunnelHookCall = z.infer<typeof funnelHookCall>

// The channel table takes a tuple, so the boundary's schema is a pair (the op, any payload) whose check is the union above:
// the same strictness at the boundary, and a wrong payload for the op is refused the same way.
const launchManagerCall = z
  .tuple([z.enum([...hookGameOps, ...hookFunnelOps]), z.unknown()])
  .refine(
    (args) => launchManagerCallUnion.safeParse(args).success,
    'launchManagerCall: payload does not fit the op'
  )

const noArgs = z.tuple([])

export const sidecarInternalInvokeArgs = {
  health: noArgs,
  // DEV-ONLY (unpackaged sidecars); driven from DevTools with ['fortnite.com'].
  devSweepEpicCookieDomain: z.tuple([nonEmptyString(253)]),
  trayResolveRunner: z.tuple([nonEmptyString(256)]),
  // The `gamelib://` prefix check stays in bootstrap.ts (D-05).
  handleProtocolUrl: z.tuple([nonEmptyString(8192)]),
  // Shell-originated: the Rust launch crate asks a TS manager for a game's title, to remove a game (88.2-18, 88.2-20, D-26) or
  // one of the funnel's eight hook ops (88.3-06, 88.3-08).
  launchManagerCall
}

export const sidecarInternalSendArgs = {
  shellWindowFocused: noArgs,
  // Shell-originated: the answer to one sidecar store frame (Phase 85).
  storeMirrorEvent: z.tuple([storeMirrorEvent]),
  // Shell-originated: one rev of Rust's Steam library owner, for the sidecar's read-only mirror (89-15). Never renderer-reachable.
  steamLibraryChanged: z.tuple([steamLibraryChanged]),
  // Shell-originated, ack-less (89-15, D-27): the Mach-O arch verdict. Never renderer-reachable.
  steamMacArchVerdict: z.tuple([steamMacArchVerdict]),
  // Shell-originated, ack-less (91.2-08, D-48): a 32-bit native Mac Epic title. Never renderer-reachable.
  legendaryMacArchVerdict: z.tuple([legendaryMacArchVerdict]),
  // Shell-originated, ack-less (90-14, P-10): a Steam sign-in change from the Rust services. Never renderer-reachable.
  steamSignInChanged: z.tuple([steamSignInChanged]),
  // Shell-originated, ack-less (92.3-14, Decision D): the shell's sign-in owner set or cleared Steam's `credentialsMissing`
  // flag. Never renderer-reachable. Deleted in Phase 98 with the TypeScript Steam config store.
  steamCredentialsMissingChanged: z.tuple([steamCredentialsMissingChanged]),
  // Shell-originated, ack-less, ordered (90.1-20, Pitfall 1): a Rust Steam install's progress, re-emitted on the sidecar
  // bus for the stall watchdog. Never renderer-reachable.
  steamInstallProgress: z.tuple([steamInstallProgress]),
  // Shell-originated: a runner call's output chunk and its child's spawn (88.2-15). Never renderer-reachable.
  runnerOutput: z.tuple([runnerOutputFrame]),
  runnerSpawned: z.tuple([runnerSpawnedFrame]),
  // Shell-originated: the Rust Epic install or update's progress (91-14 sends it, 91-20 listens, Phase 93 deletes it). Never
  // renderer-reachable.
  legendaryProgress: z.tuple([legendaryProgressFrame]),
  // Shell-originated (91.1-14, D-23): one rev of Rust's Epic library state, for the sidecar's read-only mirror (91.1-17 builds
  // it, 91.2 reads it). Never renderer-reachable.
  legendaryLibraryChanged: z.tuple([legendaryLibraryChanged]),
  // Shell-originated (92.1-06, D-14): one rev of Rust's GOG library state, for the sidecar's read-only mirror. Never
  // renderer-reachable.
  gogLibraryChanged: z.tuple([gogLibraryChanged]),
  // Shell-originated, ack-less, ordered (92.1-06, D-12): a Rust GOG install, update or repair's progress, re-emitted on the
  // sidecar bus for the stall watchdog until Phase 93. Never renderer-reachable.
  gogProgress: z.tuple([gogProgressFrame]),
  // Shell-originated, ack-less (92.1-06, D-12): the GOG install is waiting on the user (or no longer). Never
  // renderer-reachable.
  gogInstallAwaitingUser: z.tuple([gogInstallAwaitingUserFrame]),
  // Shell-originated, ack-less (92.1-11, D-17): the GOG boot found the redistributables update due. Never renderer-reachable.
  gogRedistQueued: z.tuple([gogRedistQueuedFrame]),
  // Shell-originated, ack-less (92.1-11, D-17): a native Mac GOG title settled on a 32-bit verdict. Never renderer-reachable.
  gogMacArchVerdict: z.tuple([gogMacArchVerdictFrame]),
  // Shell-originated (92.3-01, D-14): one rev of Rust's Amazon library state, for the sidecar's read-only mirror. Never
  // renderer-reachable.
  nileLibraryChanged: z.tuple([nileLibraryChanged]),
  // Shell-originated, ack-less, ordered (92.3-01, D-12): a Rust Amazon install or update's progress, re-emitted on the sidecar
  // bus for the stall watchdog until Phase 93. Never renderer-reachable.
  nileProgress: z.tuple([nileProgressFrame]),
  // Shell-originated, ack-less (92.3-01, D-12): the Amazon install is waiting on the user (or no longer). Never
  // renderer-reachable.
  nileInstallAwaitingUser: z.tuple([nileInstallAwaitingUserFrame]),
  // Shell-originated (93-14, D-17): a queued Steam run for the TS bridge drivers, and its cancel. Deleted in Phase 98. Never
  // renderer-reachable.
  downloadsBridgeRun: z.tuple([downloadsBridgeRunFrame]),
  downloadsBridgeCancel: z.tuple([downloadsBridgeCancelFrame])
}

/** Channels only the Rust shell invokes; the 67-19 relay allow-list excludes them. */
export const sidecarInternalCallers = {
  health: 'shell',
  trayResolveRunner: 'shell',
  handleProtocolUrl: 'shell',
  shellWindowFocused: 'shell',
  storeMirrorEvent: 'shell',
  launchManagerCall: 'shell',
  steamLibraryChanged: 'shell',
  steamMacArchVerdict: 'shell',
  legendaryMacArchVerdict: 'shell',
  steamSignInChanged: 'shell',
  steamCredentialsMissingChanged: 'shell',
  steamInstallProgress: 'shell',
  runnerOutput: 'shell',
  runnerSpawned: 'shell',
  legendaryProgress: 'shell',
  legendaryLibraryChanged: 'shell',
  gogLibraryChanged: 'shell',
  gogProgress: 'shell',
  gogInstallAwaitingUser: 'shell',
  gogRedistQueued: 'shell',
  gogMacArchVerdict: 'shell',
  nileLibraryChanged: 'shell',
  nileProgress: 'shell',
  nileInstallAwaitingUser: 'shell',
  downloadsBridgeRun: 'shell',
  downloadsBridgeCancel: 'shell'
} as const

/** One `downloadsBridgeRun` frame, as validated off the wire. */
export type DownloadsBridgeRunFrame = z.infer<typeof downloadsBridgeRunFrame>
/** One `runnerOutput` frame, as validated off the wire. */
export type RunnerOutputFrame = z.infer<typeof runnerOutputFrame>
/** One `runnerSpawned` frame, as validated off the wire. */
export type RunnerSpawnedFrame = z.infer<typeof runnerSpawnedFrame>
