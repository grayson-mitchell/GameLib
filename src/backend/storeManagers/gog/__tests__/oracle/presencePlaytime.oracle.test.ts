/**
 * The GOG presence, playtime and achievements oracle (92-12, D-13, D-18): what the deployed TypeScript posts to
 * presence.gog.com and gameplay.gog.com and keeps in its stores, recorded as `golden/presence_playtime/<case>.json` in the
 * `gamelib-gog` fixtures. 92-20 replays the goldens against its Rust presence, playtime and achievements code in
 * `cargo test -p gamelib-gog --test golden_presence_playtime`.
 *
 * Case ids are `<area>--<fn>--<variant>` (the area is `presence`, `playtime` or `achievements`); the host platform is
 * `darwin` for every case, because none of this code reads it. Each case runs on a fresh `createFakeHomeProfile()` through
 * `gogOracle/sessionRig.ts` (`withGogSessionRig`) with the HTTP seam scripted (an unscripted call rejects, so no presence,
 * session or achievement request ever reaches a GOG account, T-92-58), the credential cache holding sentinel tokens, and the
 * presence keep-alive and every other timer on the profile's fake clock (`advance`).
 *
 * The golden shape is the session rig's `golden()`: `{ family, case, platform, entry, input, result, threw, reply, replyNote,
 * runnerCalls, delivered, rust, http, log, stores: { before, after }, onlineRegistrations, timeline, execResults, ... }`, plus
 * `keepAlivePending` (the timers left on the fake clock: 1 when the presence keep-alive is armed) and `axiosCalls` (the
 * `get` calls with the headers the HTTP seam does not pin, `Authorization` redacted). `http` carries each exchange in the
 * shape Rust's `Replay` reads, request body and response body inline. `timeline` orders the HTTP calls, the `advance` steps,
 * the logger lines, the keep-alive counts and the online-callback registrations.
 *
 * Every answer is built here and labelled synthetic (D-05): no live call is made, and the GOG answers are the minimal bodies
 * the code reads. The `presence--setting--` and `presence--boot--` cases call the members the boot's listener and boot steps call
 * (`input.via`): importing the whole boot does work the harness refuses.
 *
 * Quirk (e), owed to 92-20: `syncQueuedPlaytime` pushes a session to `failed` when the monitor says offline and then posts it
 * anyway, so a session posted while the connection flickers stays queued and is sent again (`playtime--drain--offline-flicker`);
 * a run offline throughout pushes each session twice (`playtime--drain--offline-throughout`).
 *
 * `GAMELIB_WRITE_GOG_GOLDEN=1` writes the goldens and the manifest; the default compares.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/gogOracle/harness'
import {
  withGogSessionRig,
  type SessionRig,
  type SessionRigOptions
} from 'backend/testUtils/gogOracle/sessionRig'
import type { HttpScriptStep } from 'backend/testUtils/gogOracle/scriptedHttp'
import {
  clearStrandedPlaytimeSyncLock,
  setGogPresenceWhenOnline,
  syncQueuedPlaytimeWhenOnline
} from 'backend/testUtils/gogOracle/bootLegs'
import gogPresence from 'backend/storeManagers/gog/presence'
import { buildOracleLaunchHooks } from 'backend/testUtils/gogOracle/launchRig'
import { axiosClient } from 'backend/utils'
import {
  legacyClearAchievementCache,
  legacyClearCache
} from 'backend/testUtils/gogOracle/legacyClearCache'
import { RUST_INFO_WIKI_CACHE_CLEAR } from 'common/types/sidecarTransport'
import type { GOGAchievement } from 'common/types/gog'

const FAMILY = 'presence_playtime'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const PRESENCE_PLAYTIME_FLOOR = 65

const APP = '1000000001'
const OTHER_APP = '1000000002'

const PRESENCE_URL = 'https://presence.gog.com/users/%3CUSER_ID%3E/status'
const sessionsUrl = (app: string): string =>
  `https://gameplay.gog.com/games/${app}/users/%3CGALAXY_USER_ID%3E/sessions`
const achievementsUrl = (app: string): string =>
  `https://gameplay.gog.com/clients/${app}/users/%3CUSER_ID%3E/achievements`

/** The session `updateGOGPlaytime` is given: an instant and the one two and a half minutes later (two whole minutes). */
const SESSION_START = new Date('2026-12-11T11:50:00.000Z')
const SESSION_END = new Date('2026-12-11T11:52:30.000Z')
const SESSION_SHORT_END = new Date('2026-12-11T11:50:59.000Z')

const NOTE_NONE = 'no GOG answer is scripted: the case makes no request'
const NOTE_HTTP = 'synthetic GOG answers (D-05)'
const NOTE_FAIL = 'synthetic failing gogdl auth (D-05)'

const answer = (
  method: 'GET' | 'POST' | 'DELETE',
  url: string,
  status: number,
  body = ''
): HttpScriptStep => ({
  method,
  url,
  status,
  headers: body === '' ? {} : { 'content-type': 'application/json' },
  body,
  synthetic: true
})
const networkError = (
  method: 'GET' | 'POST' | 'DELETE',
  url: string
): HttpScriptStep => ({ method, url, networkError: true, synthetic: true })

const post = (status: number): HttpScriptStep =>
  answer('POST', PRESENCE_URL, status)
const del = (status: number): HttpScriptStep =>
  answer('DELETE', PRESENCE_URL, status)
const session = (status: number, app = APP): HttpScriptStep =>
  answer('POST', sessionsUrl(app), status)

type Channels = Readonly<Record<string, (args: unknown[]) => unknown>>

/** One recorded case. */
interface Case {
  /** `<area>--<fn>--<variant>` */
  id: string
  entry: string
  /** The rig's options; `platform` is always `darwin`. */
  rig?: Omit<SessionRigOptions, 'platform'>
  input?: Record<string, unknown>
  http?: readonly HttpScriptStep[]
  rust?: Channels
  /** Seeds stores and the profile, before the record starts. */
  prepare?: (rig: SessionRig) => void
  /** Makes the calls under test and answers what the entry returned. */
  run: (rig: SessionRig) => Promise<unknown>
  replyNote: string
  /** The members called in place of the boot code that is not imported. */
  via?: string
}

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

const deps = (rig: SessionRig) => rig.profile.deps

const setPresence = (rig: SessionRig): Promise<void> =>
  gogPresence.setPresence(deps(rig))

const deletePresence = (rig: SessionRig, force?: boolean): Promise<void> =>
  gogPresence.deletePresence(deps(rig), force)

/** Notes the timers left on the fake clock: 1 is the armed presence keep-alive. */
const noteKeepAlive = (rig: SessionRig): void =>
  rig.step(`keepalive pending=${rig.profile.clock.pendingCount()}`)

type SettingsWriter = { setSetting(key: string, value: unknown): void }
const setSetting = (rig: SessionRig, key: string, value: unknown): void =>
  (deps(rig).config as unknown as SettingsWriter).setSetting(key, value)

const queueOf = (rig: SessionRig) => deps(rig).stores.gog.playtimeSyncQueue
const GALAXY_USER = '<GALAXY_USER_ID>'

interface QueuedSession {
  appName: string
  session_date: number
  time: number
}
const QUEUED = (app = APP, at = 1797000000, time = 3): QueuedSession => ({
  appName: app,
  session_date: at,
  time
})

/** What is left in the queue (and whether the lock is held) after a case, so an unchanged queue is still pinned. */
const queueState = (rig: SessionRig) => ({
  queue: queueOf(rig).get(GALAXY_USER, []),
  lock: queueOf(rig).has('lock')
})

const seedQueue = (rig: SessionRig, items: QueuedSession[]): void =>
  queueOf(rig).set(GALAXY_USER, items)

const play = (rig: SessionRig, end: Date = SESSION_END): Promise<void> =>
  rig.profile.game(APP).updateGOGPlaytime(SESSION_START, end)

const ACHIEVEMENTS: GOGAchievement[] = [
  {
    achievement_id: '1',
    achievement_key: 'FIRST_STEP',
    visible: true,
    name: 'First step',
    description: 'Start the game',
    image_url_unlocked: 'https://images.gog.invalid/a1.png',
    image_url_locked: 'https://images.gog.invalid/a1_locked.png',
    rarity: 98.5,
    date_unlocked: '2026-12-01T10:00:00+0000',
    rarity_level_description: 'Common',
    rarity_level_slug: 'common'
  } as GOGAchievement,
  {
    achievement_id: '2',
    achievement_key: 'SECOND_STEP',
    visible: true,
    name: 'Second step',
    description: 'Keep playing',
    image_url_unlocked: 'https://images.gog.invalid/a2.png',
    image_url_locked: 'https://images.gog.invalid/a2_locked.png',
    rarity: 12.25,
    date_unlocked: null,
    rarity_level_description: 'Rare',
    rarity_level_slug: 'rare'
  } as GOGAchievement
]

const fetchAchievements = (rig: SessionRig, lang?: string) =>
  lang === undefined
    ? rig.profile.game(APP).getAchievements()
    : rig.profile.game(APP).getAchievements(lang)

const achievementStore = (rig: SessionRig) =>
  deps(rig).stores.gog.achievementStore

/** A presence guard case of `setPresence`: the rig's options say why nothing is posted. */
const setGuard = (
  variant: string,
  rig: Case['rig'],
  replyNote = NOTE_NONE
): Case => ({
  id: `presence--set--guard-${variant}`,
  entry: 'presence.setPresence',
  rig,
  input: { guard: variant },
  run: async (r) => {
    await setPresence(r)
    noteKeepAlive(r)
    return null
  },
  replyNote
})

/**
 * A guard case of `deletePresence`: the keep-alive is armed by a first `setPresence`, then `change` makes the guard true, and
 * the delete still clears the timer while the DELETE is not sent.
 */
const deleteGuard = (
  variant: string,
  change: (rig: SessionRig) => void
): Case => ({
  id: `presence--delete--guard-${variant}`,
  entry: 'presence.deletePresence',
  input: { guard: variant },
  http: [post(204)],
  run: async (r) => {
    await setPresence(r)
    noteKeepAlive(r)
    change(r)
    await deletePresence(r)
    noteKeepAlive(r)
    return null
  },
  replyNote: NOTE_HTTP
})

// ---------------------------------------------------------------------------------------------
// presence--
// ---------------------------------------------------------------------------------------------

const PRESENCE_CASES: Case[] = [
  {
    id: 'presence--set--204-without-game',
    entry: 'presence.setPresence',
    http: [post(204)],
    run: async (r) => {
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--set--204-with-game',
    entry: 'presence.setPresence',
    input: { currentGame: APP },
    http: [post(204)],
    run: async (r) => {
      gogPresence.setCurrentGame(deps(r), APP)
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--set--200',
    entry: 'presence.setPresence',
    http: [post(200)],
    run: async (r) => {
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  setGuard('disable-presence', { settings: { disableGOGPresence: true } }),
  setGuard('disable-playtime-sync', {
    settings: { disablePlaytimeSync: true }
  }),
  setGuard('logged-out', { signedIn: false }),
  setGuard('offline', { online: false }),
  setGuard('no-credentials', { creds: 'none' }, NOTE_FAIL),
  {
    id: 'presence--set--failure-500',
    entry: 'presence.setPresence',
    http: [post(500)],
    run: async (r) => {
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--set--failure-network',
    entry: 'presence.setPresence',
    http: [networkError('POST', PRESENCE_URL)],
    run: async (r) => {
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  // --- the keep-alive ---------------------------------------------------------------------------
  {
    id: 'presence--keepalive--armed-once',
    entry: 'presence.setPresence',
    input: { sets: 2 },
    http: [post(204), post(204)],
    run: async (r) => {
      await setPresence(r)
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--keepalive--tick',
    entry: 'presence.setPresence',
    input: { advance: [299_999, 1] },
    http: [post(204), post(204)],
    run: async (r) => {
      await setPresence(r)
      await r.advance(299_999)
      await r.advance(1)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--keepalive--tick-offline',
    entry: 'presence.setPresence',
    input: { advance: [300_000], offlineBeforeTick: true },
    http: [post(204)],
    run: async (r) => {
      await setPresence(r)
      r.setOnline(false)
      await r.advance(300_000)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--keepalive--rearm-after-delete',
    entry: 'presence.setPresence',
    input: { sequence: ['set', 'delete', 'set', 'advance 300000'] },
    http: [post(204), del(204), post(204), post(204)],
    run: async (r) => {
      await setPresence(r)
      await deletePresence(r)
      noteKeepAlive(r)
      await setPresence(r)
      noteKeepAlive(r)
      await r.advance(300_000)
      return null
    },
    replyNote: NOTE_HTTP
  },
  // --- delete -----------------------------------------------------------------------------------
  {
    id: 'presence--delete--quit',
    entry: 'presence.deletePresence',
    http: [post(204), del(204)],
    run: async (r) => {
      await setPresence(r)
      noteKeepAlive(r)
      await deletePresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--delete--not-armed',
    entry: 'presence.deletePresence',
    http: [del(204)],
    run: async (r) => {
      await deletePresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--delete--force-past-disabled',
    entry: 'presence.deletePresence',
    input: { force: true },
    rig: { settings: { disableGOGPresence: true } },
    http: [del(204)],
    run: async (r) => {
      await deletePresence(r, true)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--delete--failure',
    entry: 'presence.deletePresence',
    http: [post(204), del(500)],
    run: async (r) => {
      await setPresence(r)
      await deletePresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  deleteGuard('disable-playtime-sync', (r) =>
    setSetting(r, 'disablePlaytimeSync', true)
  ),
  deleteGuard('disable-presence', (r) =>
    setSetting(r, 'disableGOGPresence', true)
  ),
  deleteGuard('logged-out', (r) =>
    deps(r).stores.gog.configStore.set('isLoggedIn', false)
  ),
  deleteGuard('offline', (r) => r.setOnline(false)),
  {
    ...deleteGuard('no-credentials', (r) => r.dropCredentials()),
    replyNote: `${NOTE_HTTP}; ${NOTE_FAIL}`
  },
  // --- the settings listener and the launch hooks ---------------------------------------------------
  {
    id: 'presence--setting--disable-on',
    entry: 'presence.deletePresence',
    input: { setting: { disableGOGPresence: true } },
    via: 'the settingChanged listener of the boot: deletePresence(deps, true)',
    http: [post(204), del(204)],
    run: async (r) => {
      await setPresence(r)
      setSetting(r, 'disableGOGPresence', true)
      await deletePresence(r, true)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--setting--disable-off',
    entry: 'presence.setPresence',
    input: { setting: { disableGOGPresence: false } },
    via: 'the settingChanged listener of the boot: setPresence(deps)',
    rig: { settings: { disableGOGPresence: true } },
    http: [post(204)],
    run: async (r) => {
      setSetting(r, 'disableGOGPresence', false)
      await setPresence(r)
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--hook--set-game',
    entry: 'buildLaunchHooks.gog.setPresence',
    input: { appName: APP },
    http: [post(204)],
    run: async (r) => {
      await buildOracleLaunchHooks(deps(r)).gog.setPresence?.(APP)
      noteKeepAlive(r)
      return { currentGame: deps(r).gogRuntime.presence.getCurrentGame() }
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--hook--clear-game',
    entry: 'buildLaunchHooks.gog.clearPresence',
    http: [post(204), post(204)],
    run: async (r) => {
      await buildOracleLaunchHooks(deps(r)).gog.setPresence?.(APP)
      await buildOracleLaunchHooks(deps(r)).gog.clearPresence?.()
      noteKeepAlive(r)
      return { currentGame: deps(r).gogRuntime.presence.getCurrentGame() }
    },
    replyNote: NOTE_HTTP
  },
  // --- the boot ------------------------------------------------------------------------------------
  {
    id: 'presence--boot--when-online',
    entry: 'setGogPresenceWhenOnline',
    via: 'setGogPresenceWhenOnline(deps), as the boot calls it',
    http: [post(204)],
    run: async (r) => {
      setGogPresenceWhenOnline(deps(r))
      await r.settle()
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  },
  {
    id: 'presence--boot--offline-then-online',
    entry: 'setGogPresenceWhenOnline',
    via: 'setGogPresenceWhenOnline(deps), as the boot calls it',
    rig: { online: false },
    http: [post(204)],
    run: async (r) => {
      setGogPresenceWhenOnline(deps(r))
      await r.settle()
      noteKeepAlive(r)
      r.setOnline(true)
      await r.settle()
      noteKeepAlive(r)
      return null
    },
    replyNote: NOTE_HTTP
  }
]

// ---------------------------------------------------------------------------------------------
// playtime--
// ---------------------------------------------------------------------------------------------

const updateCase = (
  variant: string,
  body: Partial<Case> & Pick<Case, 'replyNote'>,
  end: Date = SESSION_END
): Case => ({
  id: `playtime--update--${variant}`,
  entry: 'GOGGame.updateGOGPlaytime',
  run: async (r) => {
    await play(r, end)
    return null
  },
  ...body,
  input: {
    appName: APP,
    start: SESSION_START.toISOString(),
    end: end.toISOString(),
    ...body.input
  }
})

const drainCase = (
  variant: string,
  body: Partial<Case> & Pick<Case, 'replyNote'>
): Case => ({
  id: `playtime--drain--${variant}`,
  entry: 'GOGLibraryManager.syncQueuedPlaytime',
  run: async (r) => {
    await r.profile.gog.syncQueuedPlaytime()
    return queueState(r)
  },
  ...body
})

const getCase = (
  variant: string,
  body: Partial<Case> & Pick<Case, 'replyNote'>
): Case => ({
  id: `playtime--get--${variant}`,
  entry: 'GOGGame.getGOGPlaytime',
  input: { appName: APP },
  run: (r) => r.profile.game(APP).getGOGPlaytime(),
  ...body
})

const PLAYTIME_CASES: Case[] = [
  updateCase('under-a-minute', { replyNote: NOTE_NONE }, SESSION_SHORT_END),
  updateCase('no-user-data', {
    rig: { signedIn: false },
    replyNote: NOTE_NONE
  }),
  updateCase('offline', {
    rig: { online: false },
    replyNote: NOTE_NONE
  }),
  updateCase('201', { http: [session(201)], replyNote: NOTE_HTTP }),
  updateCase('non-201', { http: [session(200)], replyNote: NOTE_HTTP }),
  updateCase('http-500', { http: [session(500)], replyNote: NOTE_HTTP }),
  updateCase('network-error', {
    http: [networkError('POST', sessionsUrl(APP))],
    replyNote: NOTE_HTTP
  }),
  updateCase('no-credentials', {
    rig: { creds: 'none' },
    replyNote: NOTE_FAIL
  }),
  updateCase('appended', {
    prepare: (r) => seedQueue(r, [QUEUED(OTHER_APP)]),
    http: [session(500)],
    input: { alreadyQueued: [QUEUED(OTHER_APP)] },
    replyNote: NOTE_HTTP
  }),
  // --- the queue drain ------------------------------------------------------------------------------
  drainCase('lock-held', {
    prepare: (r) => {
      seedQueue(r, [QUEUED()])
      queueOf(r).set('lock', [])
    },
    input: { queue: [QUEUED()], lock: true },
    replyNote: NOTE_NONE
  }),
  drainCase('no-user-data', {
    rig: { signedIn: false },
    replyNote: NOTE_NONE
  }),
  drainCase('empty', { replyNote: NOTE_NONE }),
  drainCase('all-posted', {
    prepare: (r) =>
      seedQueue(r, [QUEUED(APP, 1797000000), QUEUED(OTHER_APP, 1797000600, 5)]),
    input: {
      queue: [QUEUED(APP, 1797000000), QUEUED(OTHER_APP, 1797000600, 5)]
    },
    http: [session(201), session(201, OTHER_APP)],
    replyNote: NOTE_HTTP
  }),
  drainCase('partial', {
    prepare: (r) =>
      seedQueue(r, [QUEUED(APP, 1797000000), QUEUED(OTHER_APP, 1797000600, 5)]),
    input: {
      queue: [QUEUED(APP, 1797000000), QUEUED(OTHER_APP, 1797000600, 5)]
    },
    http: [session(201), session(500, OTHER_APP)],
    replyNote: NOTE_HTTP
  }),
  drainCase('offline-flicker', {
    prepare: (r) => seedQueue(r, [QUEUED()]),
    input: {
      queue: [QUEUED()],
      quirk:
        'e: the connection drops for the loop check only: the session is pushed to failed and still posted'
    },
    http: [session(201)],
    run: async (r) => {
      r.flickerOffline()
      await r.profile.gog.syncQueuedPlaytime()
      return queueState(r)
    },
    replyNote: NOTE_HTTP
  }),
  drainCase('offline-throughout', {
    rig: { online: false },
    prepare: (r) => seedQueue(r, [QUEUED(), QUEUED(OTHER_APP, 1797000600, 5)]),
    input: {
      queue: [QUEUED(), QUEUED(OTHER_APP, 1797000600, 5)],
      quirk: 'e: offline throughout, each session is pushed to failed twice'
    },
    replyNote: NOTE_NONE
  }),
  drainCase('throw', {
    prepare: (r) => seedQueue(r, [QUEUED(), QUEUED(OTHER_APP, 1797000600, 5)]),
    input: {
      queue: [QUEUED(), QUEUED(OTHER_APP, 1797000600, 5)],
      scripted: 'the first postPlaytimeSession rejects'
    },
    run: async (r) => {
      const spy = jest
        .spyOn(r.profile.gog, 'postPlaytimeSession')
        .mockRejectedValueOnce(new Error('scripted post failure'))
      try {
        await r.profile.gog.syncQueuedPlaytime()
        return queueState(r)
      } finally {
        spy.mockRestore()
        r.step(`state ${JSON.stringify(queueState(r))}`)
      }
    },
    replyNote: 'a scripted rejection of the post (D-05)'
  }),
  drainCase('stranded-lock-boot-clear', {
    entry: 'clearStrandedPlaytimeSyncLock',
    via: 'clearStrandedPlaytimeSyncLock({ playtimeSyncQueue }), as the boot calls it',
    prepare: (r) => {
      seedQueue(r, [QUEUED()])
      queueOf(r).set('lock', [])
    },
    input: { queue: [QUEUED()], lock: true },
    run: (r) => {
      clearStrandedPlaytimeSyncLock({ playtimeSyncQueue: queueOf(r) })
      return Promise.resolve(queueState(r))
    },
    replyNote: NOTE_NONE
  }),
  drainCase('sync-when-online', {
    entry: 'syncQueuedPlaytimeWhenOnline',
    via: 'syncQueuedPlaytimeWhenOnline(deps), as the boot calls it',
    prepare: (r) => seedQueue(r, [QUEUED()]),
    input: { queue: [QUEUED()] },
    http: [session(201)],
    run: async (r) => {
      const { deps: d } = r.profile
      syncQueuedPlaytimeWhenOnline({
        managers: { library: d.libraryManagers },
        config: d.config,
        onlineMonitor: d.onlineMonitor
      })
      await r.settle()
      return queueState(r)
    },
    replyNote: NOTE_HTTP
  }),
  drainCase('sync-when-online-disabled', {
    entry: 'syncQueuedPlaytimeWhenOnline',
    via: 'syncQueuedPlaytimeWhenOnline(deps), as the boot calls it',
    rig: { settings: { disablePlaytimeSync: true } },
    prepare: (r) => seedQueue(r, [QUEUED()]),
    input: { queue: [QUEUED()] },
    run: async (r) => {
      const { deps: d } = r.profile
      syncQueuedPlaytimeWhenOnline({
        managers: { library: d.libraryManagers },
        config: d.config,
        onlineMonitor: d.onlineMonitor
      })
      await r.settle()
      return queueState(r)
    },
    replyNote: NOTE_NONE
  }),
  // --- the total played -------------------------------------------------------------------------------
  getCase('offline', { rig: { online: false }, replyNote: NOTE_NONE }),
  getCase('no-credentials', { rig: { creds: 'none' }, replyNote: NOTE_FAIL }),
  getCase('no-user-data', { rig: { signedIn: false }, replyNote: NOTE_NONE }),
  getCase('time-sum', {
    http: [
      answer('GET', sessionsUrl(APP), 200, JSON.stringify({ time_sum: 1234 }))
    ],
    replyNote: NOTE_HTTP
  }),
  getCase('none', {
    http: [answer('GET', sessionsUrl(APP), 200, JSON.stringify({}))],
    replyNote: NOTE_HTTP
  }),
  getCase('failure-500', {
    http: [answer('GET', sessionsUrl(APP), 500)],
    replyNote: NOTE_HTTP
  }),
  getCase('failure-network', {
    http: [networkError('GET', sessionsUrl(APP))],
    replyNote: NOTE_HTTP
  })
]

// ---------------------------------------------------------------------------------------------
// achievements--
// ---------------------------------------------------------------------------------------------

const achievementsOf = (items?: unknown): HttpScriptStep =>
  answer(
    'GET',
    achievementsUrl(APP),
    200,
    JSON.stringify(items === undefined ? {} : { items })
  )

const ACHIEVEMENT_CASES: Case[] = [
  {
    id: 'achievements--fetch--cached',
    entry: 'GOGGame.getAchievements',
    prepare: (r) => achievementStore(r).set(APP, ACHIEVEMENTS),
    input: { appName: APP, cached: true },
    run: (r) => fetchAchievements(r),
    replyNote: NOTE_NONE
  },
  {
    id: 'achievements--fetch--logged-out',
    entry: 'GOGGame.getAchievements',
    rig: { signedIn: false },
    input: { appName: APP },
    run: (r) => fetchAchievements(r),
    replyNote: NOTE_NONE
  },
  {
    id: 'achievements--fetch--no-credentials',
    entry: 'GOGGame.getAchievements',
    rig: { creds: 'none' },
    input: { appName: APP },
    run: (r) => fetchAchievements(r),
    replyNote: NOTE_FAIL
  },
  {
    id: 'achievements--fetch--default-language',
    entry: 'GOGGame.getAchievements',
    input: { appName: APP },
    http: [achievementsOf(ACHIEVEMENTS)],
    run: (r) => fetchAchievements(r),
    replyNote: NOTE_HTTP
  },
  {
    id: 'achievements--fetch--given-language',
    entry: 'GOGGame.getAchievements',
    input: { appName: APP, lang: 'de-DE' },
    http: [achievementsOf(ACHIEVEMENTS)],
    run: (r) => fetchAchievements(r, 'de-DE'),
    replyNote: NOTE_HTTP
  },
  {
    id: 'achievements--fetch--no-items',
    entry: 'GOGGame.getAchievements',
    input: { appName: APP },
    http: [achievementsOf()],
    run: (r) => fetchAchievements(r),
    replyNote: NOTE_HTTP
  },
  {
    id: 'achievements--fetch--failure',
    entry: 'GOGGame.getAchievements',
    input: { appName: APP },
    http: [answer('GET', achievementsUrl(APP), 500)],
    run: (r) => fetchAchievements(r),
    replyNote: NOTE_HTTP
  },
  {
    id: 'achievements--clear--one',
    entry: 'clearAchievementCache',
    input: { appName: APP, cached: [APP, OTHER_APP] },
    prepare: (r) => {
      achievementStore(r).set(APP, ACHIEVEMENTS)
      achievementStore(r).set(OTHER_APP, ACHIEVEMENTS.slice(0, 1))
    },
    run: (r) => {
      legacyClearAchievementCache({ stores: deps(r).stores }, APP)
      return Promise.resolve(null)
    },
    replyNote: NOTE_NONE
  },
  {
    id: 'achievements--clear--all',
    entry: 'clearCache',
    input: { library: 'gog', cached: [APP, OTHER_APP] },
    rust: { [RUST_INFO_WIKI_CACHE_CLEAR]: () => null },
    prepare: (r) => {
      achievementStore(r).set(APP, ACHIEVEMENTS)
      achievementStore(r).set(OTHER_APP, ACHIEVEMENTS.slice(0, 1))
    },
    run: async (r) => {
      await legacyClearCache(deps(r), 'gog')
      return null
    },
    replyNote:
      'the wiki cache clear is a scripted Rust channel answering null (D-05)'
  }
]

const CASES: Case[] = [
  ...PRESENCE_CASES,
  ...PLAYTIME_CASES,
  ...ACHIEVEMENT_CASES
]

// ---------------------------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------------------------

async function recordCase(c: Case): Promise<void> {
  await withGogSessionRig(
    async (rig) => {
      const { profile } = rig
      const axiosCalls: unknown[] = []
      const original = axiosClient.get.bind(axiosClient)
      const get = jest.spyOn(axiosClient, 'get')
      get.mockImplementation(((
        url: string,
        config?: { headers?: Record<string, unknown> }
      ) => {
        const headers = Object.fromEntries(
          Object.entries(config?.headers ?? {}).map(([name, value]) => [
            name,
            name.toLowerCase() === 'authorization' ? 'REDACTED' : value
          ])
        )
        axiosCalls.push({ url: profile.normalise(url), headers })
        return original(url, config as never)
      }) as never)
      try {
        if (c.rust) profile.scriptRust(c.rust)
        c.prepare?.(rig)
        profile.scriptHttp(c.http ?? [])
        rig.mark()
        const outcome = await rig.outcome(() => c.run(rig))
        await rig.settle()
        profile.http.expectAllConsumed()
        const body = rig.golden({
          family: FAMILY,
          id: c.id,
          platform: 'darwin',
          entry: c.entry,
          input: {
            ...(c.input ?? {}),
            seed: {
              signedIn: c.rig?.signedIn ?? true,
              online: c.rig?.online ?? true,
              credentials: c.rig?.creds ?? 'cached',
              settings: c.rig?.settings ?? {}
            },
            ...(c.via ? { via: c.via } : {})
          },
          outcome,
          replyNote: c.replyNote,
          extra: {
            keepAlivePending: profile.clock.pendingCount(),
            axiosCalls
          }
        })
        writeOrCompareGolden(FAMILY, c.id, body)
      } finally {
        get.mockRestore()
        profile.deps.gogRuntime.presence.clearKeepAlive()
      }
    },
    { ...c.rig, platform: 'darwin' }
  )
}

describe('golden/presence_playtime: what the TypeScript posts and keeps', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    await recordCase(c)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(FAMILY, ids, PRESENCE_PLAYTIME_FLOOR)
    assertManifest(FAMILY, ids, PRESENCE_PLAYTIME_FLOOR)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(FAMILY, PRESENCE_PLAYTIME_FLOOR)
  })

  it('every case id is <area>--<fn>--<variant> in a known area', () => {
    for (const c of CASES) {
      const [area, fn, variant] = c.id.split('--')
      expect(['presence', 'playtime', 'achievements']).toContain(area)
      expect(fn).toBeTruthy()
      expect(variant).toBeTruthy()
    }
  })
})
