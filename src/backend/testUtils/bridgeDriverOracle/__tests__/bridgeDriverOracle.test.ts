/**
 * The recorder of the 98.3 bridge driver goldens (98.3-01): see `../harness.ts`. No `jest.mock`; every collaborator is
 * injected. `GAMELIB_WRITE_BRIDGE_DRIVER_GOLDEN=1` writes the goldens, a plain run compares.
 */
import { ENGINE_PINS } from 'backend/enginewine/twin'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  writeOrCompareGolden
} from 'backend/testUtils/goldenIo'
import {
  installBottleOrBridge,
  removeDemotedNativeOrphan
} from 'backend/storeManagers/steam/bottleInstallRoute'
import {
  driveBridgeUpdate,
  driveBridgeVerify
} from 'backend/storeManagers/steam/bridgeMaintenanceDriver'
import {
  registerSteamDownloadHandOff,
  type HandOffCollaborators
} from 'backend/storeManagers/steam/downloadHandOff'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import type { InstallArgs } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import type { EnginePin } from 'common/types/engine'
import {
  RUST_DOWNLOADS_RUN_SETTLED,
  RUST_ENGINE_BOTTLE_PREPARE,
  RUST_ENGINE_CANCEL,
  RUST_ENGINE_DECIDE_CREATION,
  RUST_ENGINE_DECIDE_LAUNCH,
  RUST_ENGINE_FALLBACK_ENSURE,
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_STEAMBRIDGE_BOTTLE_DISCARD,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL,
  RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
  RUST_STEAMBRIDGE_DRM_PREFETCH,
  RUST_STEAMBRIDGE_INSTALL,
  RUST_STEAMBRIDGE_INSTALL_FINISH,
  RUST_STEAMBRIDGE_SESSION_PHASE,
  RUST_STEAMBRIDGE_UPDATE,
  RUST_STEAMBRIDGE_VERIFY,
  RUST_STEAMINSTALL_CANCEL,
  RUST_STEAMLIB_BRIDGE_FAILED,
  RUST_STEAMLIB_UNINSTALL_OBSERVE,
  RUST_STEAMPOLL_ACF_READ_STATE,
  RUST_STEAMPOLL_ACF_REMOVE_COPY
} from 'common/types/sidecarTransport'
import {
  APP_ID,
  goldenOptions,
  withDriverRig,
  type DriverRig,
  type DriverRigOptions,
  type GoldenCase
} from '../harness'

// ---------------------------------------------------------------------------------------------
// The scripted Rust side
// ---------------------------------------------------------------------------------------------

const BOTTLE = `GameLibSteamBridge-${APP_ID}`
const CX_BIN =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

const PIN: EnginePin = {
  id: 'wine-staging-fixture',
  label: 'Wine-Staging fixture',
  wine: {
    version: '11.0',
    url: 'https://example.invalid/wine.tar.xz',
    size: 1,
    sha256: '0'.repeat(64),
    archiveName: 'wine.tar.xz'
  },
  dxvk: {
    version: '1.0',
    url: 'https://example.invalid/dxvk.tar.gz',
    size: 1,
    sha256: '0'.repeat(64),
    archiveName: 'dxvk.tar.gz'
  }
}

const ENGINE = {
  wineBin: '/engine/bin/wine64',
  wineserverBin: '/engine/bin/wineserver',
  label: 'Wine-Staging',
  version: '11.0',
  dxvk: null
}

const CROSSOVER_SELECTION = {
  kind: 'crossover',
  reason: 'cx-healthy',
  crossoverBuild: '26.0',
  binDir: CX_BIN
}

const PINNED_SELECTION = {
  kind: 'pinned',
  pinId: PIN.id,
  reason: 'cx-missing',
  ...ENGINE
}

const HEALTHY = {
  kind: 'healthy',
  binDir: CX_BIN,
  build: '26.0',
  trialDaysRemaining: null
}

function launchUse(overrides: Record<string, unknown> = {}) {
  return {
    kind: 'use',
    selection: CROSSOVER_SELECTION,
    preflight: HEALTHY,
    pin: null,
    needsDownload: false,
    override: 'automatic',
    logLines: [],
    ...overrides
  }
}

const CREATE_CROSSOVER = {
  decision: {
    kind: 'crossover',
    createTimeoutMs: 120000,
    probed: true,
    build: '26.0'
  },
  createCapMs: 120000
}

const CREATE_PINNED = {
  decision: { kind: 'pinned', reason: 'cx-missing', pin: PIN },
  createCapMs: 120000
}

const CROSSOVER_SETTINGS = {
  live: false,
  settings: {
    wineVersion: {
      type: 'crossover',
      bin: `${CX_BIN}/wine`,
      name: 'CrossOver'
    },
    wineCrossoverBottle: BOTTLE
  }
}

const DONE = { result: { status: 'done' }, drmPrefetch: null }
const ABORTED = { result: { status: 'abort' }, drmPrefetch: null }
const INSTALL_ERROR = {
  result: { status: 'error', error: 'The depot download failed.' },
  drmPrefetch: null
}
const STEAMSTUB = {
  result: { status: 'done' },
  drmPrefetch: { drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
}

/** The answers of a bridge install that goes well; a case re-scripts what it is about. */
function scriptHappy(rig: DriverRig): void {
  rig.script(RUST_STEAMBRIDGE_SESSION_PHASE, {
    phase: null,
    launching: false
  })
  rig.script(RUST_ENGINE_DECIDE_LAUNCH, launchUse())
  rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_CROSSOVER)
  rig.script(RUST_ENGINE_BOTTLE_PREPARE, { ok: true, changed: false })
  rig.script(RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS, CROSSOVER_SETTINGS)
  rig.script(RUST_ENGINE_FALLBACK_ENSURE, { ok: true, engine: ENGINE })
  rig.script(RUST_ENGINE_CANCEL, true)
  rig.script(RUST_STEAMBRIDGE_BOTTLE_PROVISION, {
    status: 'done',
    createdHere: true
  })
  rig.script(RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL, { cancelled: true })
  rig.script(RUST_STEAMBRIDGE_BOTTLE_DISCARD, { removed: true })
  rig.script(RUST_STEAMBRIDGE_INSTALL, DONE)
  rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: true })
  rig.script(RUST_STEAMBRIDGE_DRM_PREFETCH, { status: 'ok' })
  rig.script(RUST_STEAMINSTALL_CANCEL, { cancelled: true })
  rig.script(RUST_STEAMLIB_BRIDGE_FAILED, {})
}

/** A reply that fires the queue's cancel for the app while the call is in flight, then answers `reply`. */
function cancelDuring(rig: DriverRig, reply: unknown): () => unknown {
  return () => {
    rig.deps.aborts.call(APP_ID)
    return reply
  }
}

const rejects = (message: string) => () => {
  throw new Error(message)
}

// ---------------------------------------------------------------------------------------------
// bridge_install
// ---------------------------------------------------------------------------------------------

/** Who sent the run's one `done`: the Rust finish (with the one toast), the Rust op, or neither. */
type RustOwner = 'finish' | 'op' | 'none'

interface InstallCase {
  id: string
  /** The app's own bottle exists before the run; default true. */
  ready?: boolean
  forced?: boolean
  appId?: string
  rig?: DriverRigOptions
  arrange?: (rig: DriverRig) => void
  /** How many installs of the app are started together; default 1. */
  runs?: number
  /** The `done` frames the driver itself sends, and who else owns the terminal frames. */
  terminal: { driverDone: number; rust: RustOwner }
}

const OWNED_BY_FINISH = { driverDone: 0, rust: 'finish' as const }
const OWNED_BY_OP = { driverDone: 0, rust: 'op' as const }
const BY_DRIVER = { driverDone: 1, rust: 'none' as const }
const BY_NOBODY = { driverDone: 0, rust: 'none' as const }

const METADATA = { title: 'Oracle Game', mac_arch: '64' }

const refusal = (reason: string): InstallCase => ({
  id: `lease-refused-${reason}`,
  arrange: (rig) => rig.refuseLease(reason),
  terminal: BY_NOBODY
})

const fallbackOn = (errorCode: string, id: string): InstallCase => ({
  id,
  ready: false,
  arrange: (rig) =>
    rig.script(
      RUST_STEAMBRIDGE_BOTTLE_PROVISION,
      { status: 'error', errorCode, error: 'CrossOver could not create it' },
      { status: 'done', createdHere: true }
    ),
  terminal: OWNED_BY_FINISH
})

const INSTALL_CASES: InstallCase[] = [
  // the bottle is in place
  { id: 'ready-installs', terminal: OWNED_BY_FINISH },
  {
    id: 'ready-installs-on-built-in-engine',
    arrange: (rig) =>
      rig.script(
        RUST_ENGINE_DECIDE_LAUNCH,
        launchUse({ selection: PINNED_SELECTION, preflight: null })
      ),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'ready-installs-after-engine-download',
    arrange: (rig) =>
      rig.script(
        RUST_ENGINE_DECIDE_LAUNCH,
        launchUse({
          selection: PINNED_SELECTION,
          preflight: null,
          pin: PIN,
          needsDownload: true
        })
      ),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'ready-restores-dxvk-from-the-pin',
    arrange: (rig) =>
      rig.script(
        RUST_ENGINE_BOTTLE_PREPARE,
        {
          ok: false,
          reason: 'dxvk-failed',
          detail: 'no DXVK source to restore from'
        },
        { ok: true, changed: true }
      ),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'ready-dxvk-failure-on-built-in-engine-goes-on',
    arrange: (rig) => {
      rig.script(
        RUST_ENGINE_DECIDE_LAUNCH,
        launchUse({ selection: PINNED_SELECTION, preflight: null })
      )
      rig.script(RUST_ENGINE_BOTTLE_PREPARE, {
        ok: false,
        reason: 'dxvk-failed',
        detail: 'copy failed'
      })
    },
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'ready-steamstub-prefetches',
    arrange: (rig) => rig.script(RUST_STEAMBRIDGE_INSTALL, STEAMSTUB),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'ready-prefetch-error-is-logged',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, STEAMSTUB)
      rig.script(RUST_STEAMBRIDGE_DRM_PREFETCH, {
        status: 'error',
        step: 'valve-client',
        cause: 'offline'
      })
    },
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'ready-prefetch-rejection-is-logged',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, STEAMSTUB)
      rig.script(
        RUST_STEAMBRIDGE_DRM_PREFETCH,
        rejects('steambridge:not-ready')
      )
    },
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'finish-not-confirmed-is-logged',
    arrange: (rig) =>
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false }),
    terminal: BY_NOBODY
  },
  {
    id: 'forced-windows-marks-the-verdict',
    forced: true,
    arrange: (rig) => rig.seedMetadata(METADATA),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'forced-windows-error-marks-nothing',
    forced: true,
    arrange: (rig) => {
      rig.seedMetadata(METADATA)
      rig.script(RUST_STEAMBRIDGE_INSTALL, INSTALL_ERROR)
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: OWNED_BY_OP
  },
  {
    id: 'forced-windows-deferred-marks-nothing',
    forced: true,
    arrange: (rig) => {
      rig.seedMetadata(METADATA)
      rig.script(RUST_STEAMBRIDGE_INSTALL, {
        result: { status: 'done', deferredToSetup: true },
        drmPrefetch: null
      })
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: BY_NOBODY
  },
  {
    id: 'forced-windows-without-metadata-marks-nothing',
    forced: true,
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'non-numeric-app-id-is-refused',
    appId: 'not-numeric',
    terminal: BY_NOBODY
  },

  // each lease refusal
  refusal('not-signed-in'),
  refusal('token-absent'),
  refusal('token-unreadable'),
  refusal('logon-rejected'),
  refusal('client-not-ready'),
  refusal('shutting-down'),

  // each redist-settings skip
  {
    id: 'skip-engine-unavailable',
    arrange: (rig) =>
      rig.script(RUST_ENGINE_DECIDE_LAUNCH, {
        kind: 'unavailable',
        override: 'automatic',
        detail: 'no engine on this Mac'
      }),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'skip-reason-is-capped',
    arrange: (rig) =>
      rig.script(RUST_ENGINE_DECIDE_LAUNCH, {
        kind: 'unavailable',
        override: 'automatic',
        detail: 'x'.repeat(600)
      }),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'skip-engine-download-failed',
    arrange: (rig) => {
      rig.script(
        RUST_ENGINE_DECIDE_LAUNCH,
        launchUse({
          selection: PINNED_SELECTION,
          preflight: null,
          pin: PIN,
          needsDownload: true
        })
      )
      rig.script(RUST_ENGINE_FALLBACK_ENSURE, {
        ok: false,
        aborted: false,
        reason: 'download-failed',
        error: 'offline'
      })
    },
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'skip-bottle-prepare-failed',
    arrange: (rig) =>
      rig.script(RUST_ENGINE_BOTTLE_PREPARE, {
        ok: false,
        reason: 'switch-failed',
        detail: 'the engine could not be switched'
      }),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'skip-dxvk-restore-failed-on-crossover',
    arrange: (rig) =>
      rig.script(RUST_ENGINE_BOTTLE_PREPARE, {
        ok: false,
        reason: 'dxvk-failed',
        detail: 'copy failed'
      }),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'skip-crossover-settings-unavailable',
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
        rejects('steambridge:not-ready')
      ),
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'skip-engine-decision-threw',
    arrange: (rig) =>
      rig.script(RUST_ENGINE_DECIDE_LAUNCH, rejects('engine:not-ready')),
    terminal: OWNED_BY_FINISH
  },

  // the removal facts
  {
    id: 'census-unreadable',
    rig: { libraryUnreadable: true },
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'removal-facts-unreadable',
    rig: { removalFactsUnreadable: true },
    terminal: OWNED_BY_FINISH
  },

  // the op's own answers
  {
    id: 'install-error',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, INSTALL_ERROR)
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: OWNED_BY_OP
  },
  {
    id: 'op-refused-shutting-down',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, rejects('steambridge:shutting-down'))
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: BY_DRIVER
  },
  {
    id: 'op-refused-not-ready',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, rejects('steambridge:not-ready'))
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: BY_DRIVER
  },
  {
    id: 'op-panics',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, rejects('steambridge_install:panic'))
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: OWNED_BY_OP
  },

  // the bottle is missing
  {
    id: 'creates-a-crossover-bottle',
    ready: false,
    terminal: OWNED_BY_FINISH
  },
  {
    id: 'creates-a-built-in-engine-bottle',
    ready: false,
    arrange: (rig) => rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_PINNED),
    terminal: OWNED_BY_FINISH
  },
  fallbackOn(
    'crossover-create-timeout',
    'crossover-create-timeout-falls-back-to-built-in'
  ),
  fallbackOn(
    'crossover-create-failed',
    'crossover-create-failure-falls-back-to-built-in'
  ),
  fallbackOn('crossover-missing', 'crossover-missing-falls-back-to-built-in'),
  {
    id: 'built-in-engine-download-fails',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_PINNED)
      rig.script(RUST_ENGINE_FALLBACK_ENSURE, {
        ok: false,
        aborted: false,
        reason: 'download-failed',
        error: 'offline'
      })
    },
    terminal: BY_NOBODY
  },
  {
    id: 'built-in-engine-reply-unreadable',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_PINNED)
      rig.script(RUST_ENGINE_FALLBACK_ENSURE, rejects('engine:not-ready'))
    },
    terminal: BY_DRIVER
  },
  {
    id: 'fallback-engine-download-fails',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_BOTTLE_PROVISION, {
        status: 'error',
        errorCode: 'crossover-create-failed',
        error: 'CrossOver could not create it'
      })
      rig.script(RUST_ENGINE_FALLBACK_ENSURE, {
        ok: false,
        aborted: false,
        reason: 'download-failed',
        error: 'offline'
      })
    },
    terminal: BY_NOBODY
  },
  {
    id: 'provision-failure-asks-for-setup',
    ready: false,
    arrange: (rig) =>
      rig.script(RUST_STEAMBRIDGE_BOTTLE_PROVISION, {
        status: 'error',
        error: 'disk full'
      }),
    terminal: BY_DRIVER
  },
  {
    id: 'provision-failure-of-a-forced-install-asks-for-setup',
    ready: false,
    forced: true,
    arrange: (rig) => {
      rig.seedMetadata(METADATA)
      rig.script(RUST_STEAMBRIDGE_BOTTLE_PROVISION, {
        status: 'error',
        error: 'disk full'
      })
    },
    terminal: BY_DRIVER
  },
  {
    id: 'fallback-provision-failure-asks-for-setup',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        {
          status: 'error',
          errorCode: 'crossover-missing',
          error: 'CrossOver is not installed'
        },
        { status: 'error', error: 'disk full' }
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'provision-call-rejected-asks-for-setup',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        rejects('steambridge:not-ready')
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'creation-decision-failure-throws',
    ready: false,
    arrange: (rig) =>
      rig.script(RUST_ENGINE_DECIDE_CREATION, rejects('engine:not-ready')),
    terminal: BY_DRIVER
  },

  // a cancel before, during and after provisioning
  {
    id: 'abort-before-provisioning',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_ENGINE_DECIDE_CREATION,
        cancelDuring(rig, CREATE_CROSSOVER)
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'abort-during-engine-download',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_PINNED)
      rig.script(
        RUST_ENGINE_FALLBACK_ENSURE,
        cancelDuring(rig, {
          ok: false,
          aborted: true,
          reason: 'aborted',
          error: 'aborted'
        })
      )
    },
    terminal: BY_NOBODY
  },
  {
    id: 'abort-after-engine-download',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_PINNED)
      rig.script(
        RUST_ENGINE_FALLBACK_ENSURE,
        cancelDuring(rig, { ok: true, engine: ENGINE })
      )
    },
    terminal: BY_DRIVER
  },
  {
    id: 'abort-during-provisioning',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        cancelDuring(rig, {
          status: 'error',
          errorCode: 'provision-aborted',
          error: 'aborted'
        })
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'abort-during-built-in-provisioning',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_ENGINE_DECIDE_CREATION, CREATE_PINNED)
      rig.script(
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        cancelDuring(rig, {
          status: 'error',
          errorCode: 'provision-aborted',
          error: 'aborted'
        })
      )
    },
    terminal: BY_DRIVER
  },
  {
    id: 'abort-after-provisioning-discards-the-new-bottle',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        cancelDuring(rig, { status: 'done', createdHere: true })
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'abort-after-provisioning-keeps-an-existing-bottle',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BOTTLE_PROVISION,
        cancelDuring(rig, { status: 'done', createdHere: false })
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'abort-while-reading-settings',
    ready: false,
    arrange: (rig) =>
      rig.script(
        RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
        cancelDuring(rig, CROSSOVER_SETTINGS)
      ),
    terminal: BY_DRIVER
  },
  {
    id: 'abort-during-install',
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, cancelDuring(rig, ABORTED))
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: OWNED_BY_OP
  },
  {
    id: 'abort-during-install-of-a-new-bottle',
    ready: false,
    arrange: (rig) => {
      rig.script(RUST_STEAMBRIDGE_INSTALL, cancelDuring(rig, ABORTED))
      rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
    },
    terminal: OWNED_BY_OP
  },
  {
    id: 'queue-signal-is-reused-while-provisioning',
    ready: false,
    arrange: (rig) => {
      const queued = rig.deps.aborts.create(APP_ID)
      rig.script(RUST_STEAMBRIDGE_BOTTLE_PROVISION, () => {
        queued.abort()
        return {
          status: 'error',
          errorCode: 'provision-aborted',
          error: 'aborted'
        }
      })
    },
    terminal: BY_DRIVER
  },
  {
    id: 'stale-aborted-signal-is-replaced',
    ready: false,
    arrange: (rig) => {
      rig.deps.aborts.create(APP_ID).abort()
    },
    terminal: OWNED_BY_FINISH
  },

  // the joined flight
  { id: 'second-install-joins-the-first', runs: 2, terminal: OWNED_BY_FINISH },
  {
    id: 'install-waits-for-a-run-tearing-down',
    arrange: (rig) => {
      const flights = rig.deps.steamSession.gameSession.nativeInstallsInFlight
      flights.set(APP_ID, {
        aborted: true,
        promise: new Promise((resolve) => setImmediate(resolve)).then(() => {
          rig.note('prior_run_settled', [])
          flights.delete(APP_ID)
          return { status: 'abort' as const }
        })
      })
    },
    terminal: OWNED_BY_FINISH
  }
]

const INSTALL_FLOOR = 60

function installArgs(forced: boolean): InstallArgs {
  return {
    path: '/Applications/Steam',
    platformToInstall: 'Windows',
    installDlcs: [],
    sdlList: [],
    installLanguage: 'en-US',
    ...(forced ? { steamForceWindowsViaBottle: true } : {})
  } as InstallArgs
}

/** Who sent the terminal frames, from what was recorded: never typed by hand. */
function terminalOf(
  rig: DriverRig,
  opChannel: string
): { driverDone: number; rust: RustOwner } {
  const finished = rig.rust.some(
    (e) =>
      e.channel === RUST_STEAMBRIDGE_INSTALL_FINISH &&
      (e.reply as { sent?: boolean } | undefined)?.sent === true
  )
  const answeredByOp = rig.rust.some((e) => {
    if (e.channel !== opChannel) return false
    const status = (e.reply as { result?: { status?: string } } | undefined)
      ?.result?.status
    return (
      e.reject === `${opChannel}:panic` ||
      (status !== undefined && status !== 'done')
    )
  })
  return {
    driverDone: rig.statusFrames('done'),
    rust: finished ? 'finish' : answeredByOp ? 'op' : 'none'
  }
}

async function recordInstall(spec: InstallCase): Promise<GoldenCase> {
  return withDriverRig(async (rig) => {
    const ready = spec.ready ?? true
    const forced = spec.forced ?? false
    scriptHappy(rig)
    if (ready) rig.seedReadyBottle()
    spec.arrange?.(rig)
    const handle = {
      ...rig.handle,
      appId: spec.appId ?? APP_ID
    } as unknown as SteamGameHandle
    const args = installArgs(forced)
    const runs = spec.runs ?? 1

    const answers = await Promise.all(
      Array.from({ length: runs }, () =>
        // The real `installBottleOrBridge`, which runs the real `installBridgeGame`.
        installBottleOrBridge(handle, args, {
          route: 'bridge',
          forceWindowsViaBottle: forced
        }).catch((error: unknown) => ({
          threw: error instanceof Error ? error.message : String(error)
        }))
      )
    )

    // Exactly one `done` per run, from one owner, and the one toast only where the Rust finish owns it.
    const terminal = terminalOf(rig, RUST_STEAMBRIDGE_INSTALL)
    expect(terminal).toEqual(spec.terminal)
    expect(rig.notifies).toEqual([])
    const finishCalls = rig.rust.filter(
      (e) => e.channel === RUST_STEAMBRIDGE_INSTALL_FINISH
    )
    expect(finishCalls.length).toBeLessThanOrEqual(1)

    const step = rig.step(
      'install',
      { args, forceWindowsViaBottle: forced, runs },
      {
        answers,
        metadataEntry: rig.metadataEntry(),
        terminal,
        warnings: [...rig.warnings],
        abortRegistered: rig.deps.aborts.has(APP_ID),
        inFlight:
          rig.deps.steamSession.gameSession.nativeInstallsInFlight.has(APP_ID)
      }
    )
    return rig.goldenCase(
      'bridge_install',
      spec.id,
      {
        appId: handle.appId,
        bottle: ready ? 'ready' : 'missing',
        currentPin: ENGINE_PINS.current.id
      },
      [step]
    )
  }, spec.rig)
}

describe('bridge_install goldens', () => {
  it.each(INSTALL_CASES.map((spec) => [spec.id, spec] as const))(
    '%s',
    async (id, spec) => {
      writeOrCompareGolden(
        'bridge_install',
        id,
        await recordInstall(spec),
        goldenOptions()
      )
    }
  )

  it('holds its floor', () => {
    const ids = INSTALL_CASES.map((spec) => spec.id)
    syncManifest('bridge_install', ids, INSTALL_FLOOR, goldenOptions())
    assertManifest('bridge_install', ids, INSTALL_FLOOR, goldenOptions())
    expectEmptyCasesToFail('bridge_install', INSTALL_FLOOR, goldenOptions())
  })
})

// ---------------------------------------------------------------------------------------------
// bridge_maintenance
// ---------------------------------------------------------------------------------------------

const tick = () => new Promise<void>((resolve) => setImmediate(resolve))

const VERIFIED = {
  outcome: 'verified',
  repaired: false,
  report: 'All files are intact.',
  drmPrefetch: null
}
const REFUSED = {
  outcome: 'error',
  error: 'The game cannot be verified now.',
  drmPrefetch: null
}
const DRM = { drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
const UPDATED = { result: { status: 'done' }, drmPrefetch: null }
const UPDATE_ERROR = {
  result: { status: 'error', error: 'The depot download failed.' },
  drmPrefetch: null
}

interface MaintenanceCase {
  id: string
  op: 'verify' | 'update'
  opts?: { unattended: boolean; optInDlc: string[] | null }
  appId?: string
  arrange?: (rig: DriverRig) => void
  runs?: number
  terminal: { driverDone: number; rust: RustOwner }
}

/** A run that already owns the app's in-flight slot. */
function holdSlot(rig: DriverRig, aborted: boolean): void {
  const flights = rig.deps.steamSession.gameSession.nativeInstallsInFlight
  flights.set(APP_ID, {
    aborted,
    promise: tick().then(() => {
      rig.note('prior_run_settled', [])
      if (aborted) flights.delete(APP_ID)
      return { status: aborted ? ('abort' as const) : ('done' as const) }
    })
  })
}

const running =
  (phase: string | null, launching: boolean) => (rig: DriverRig) =>
    rig.script(RUST_STEAMBRIDGE_SESSION_PHASE, { phase, launching })

const verifyAnswers = (reply: unknown) => (rig: DriverRig) =>
  rig.script(RUST_STEAMBRIDGE_VERIFY, reply)

const updateAnswers =
  (reply: unknown, sent = false) =>
  (rig: DriverRig) => {
    rig.script(RUST_STEAMBRIDGE_UPDATE, reply)
    rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent })
  }

const engineUnavailable = (rig: DriverRig) =>
  rig.script(RUST_ENGINE_DECIDE_LAUNCH, {
    kind: 'unavailable',
    override: 'automatic',
    detail: 'no engine on this Mac'
  })

const verify = (
  id: string,
  arrange?: (rig: DriverRig) => void
): MaintenanceCase => ({
  id: `verify--${id}`,
  op: 'verify',
  arrange,
  terminal: BY_NOBODY
})

const update = (
  id: string,
  terminal: MaintenanceCase['terminal'],
  arrange?: (rig: DriverRig) => void,
  opts: MaintenanceCase['opts'] = { unattended: false, optInDlc: null }
): MaintenanceCase => ({
  id: `update--${id}`,
  op: 'update',
  opts,
  arrange,
  terminal
})

const MAINTENANCE_CASES: MaintenanceCase[] = [
  verify('clean'),
  verify(
    'repaired',
    verifyAnswers({ ...VERIFIED, repaired: true, report: 'Repaired 2 files.' })
  ),
  verify(
    'cancelled',
    verifyAnswers({ outcome: 'cancelled', drmPrefetch: null })
  ),
  verify(
    'error',
    verifyAnswers({
      outcome: 'error',
      error: 'The repair failed.',
      drmPrefetch: null
    })
  ),
  verify('unreadable-reply', verifyAnswers({})),
  verify(
    'op-refused-not-ready',
    verifyAnswers(rejects('steambridge:not-ready'))
  ),
  verify(
    'op-refused-shutting-down',
    verifyAnswers(rejects('steambridge:shutting-down'))
  ),
  verify('cancelled-while-reading-settings', (rig) =>
    rig.script(
      RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
      cancelDuring(rig, CROSSOVER_SETTINGS)
    )
  ),
  verify('cancelled-during-the-op', (rig) =>
    rig.script(
      RUST_STEAMBRIDGE_VERIFY,
      cancelDuring(rig, { outcome: 'cancelled', drmPrefetch: null })
    )
  ),
  verify('game-running', (rig) => {
    running('running', false)(rig)
    verifyAnswers(REFUSED)(rig)
  }),
  verify('launch-head-in-flight', (rig) => {
    running(null, true)(rig)
    verifyAnswers(REFUSED)(rig)
  }),
  verify('session-phase-unreadable', (rig) => {
    rig.script(RUST_STEAMBRIDGE_SESSION_PHASE, rejects('steambridge:not-ready'))
    verifyAnswers(REFUSED)(rig)
  }),
  verify('install-in-flight', (rig) => {
    holdSlot(rig, false)
    verifyAnswers(REFUSED)(rig)
  }),
  verify('waits-for-a-run-tearing-down', (rig) => holdSlot(rig, true)),
  verify('queue-signal-is-reused', (rig) => {
    const queued = rig.deps.aborts.create(APP_ID)
    rig.script(RUST_STEAMBRIDGE_VERIFY, () => {
      queued.abort()
      return { outcome: 'cancelled', drmPrefetch: null }
    })
  }),
  verify('engine-unavailable', engineUnavailable),
  {
    id: 'verify--no-per-game-bottle',
    op: 'verify',
    appId: 'not-numeric',
    terminal: BY_NOBODY
  },
  verify('drm-prefetch', verifyAnswers({ ...VERIFIED, drmPrefetch: DRM })),
  verify(
    'drm-prefetch-after-cancel',
    verifyAnswers({ outcome: 'cancelled', drmPrefetch: DRM })
  ),
  verify(
    'drm-prefetch-after-error',
    verifyAnswers({
      outcome: 'error',
      error: 'The repair failed.',
      drmPrefetch: DRM
    })
  ),
  verify('drm-prefetch-error-is-logged', (rig) => {
    rig.script(RUST_STEAMBRIDGE_VERIFY, { ...VERIFIED, drmPrefetch: DRM })
    rig.script(RUST_STEAMBRIDGE_DRM_PREFETCH, {
      status: 'error',
      step: 'valve-client',
      cause: 'offline'
    })
  }),
  verify('drm-prefetch-rejection-is-logged', (rig) => {
    rig.script(RUST_STEAMBRIDGE_VERIFY, { ...VERIFIED, drmPrefetch: DRM })
    rig.script(RUST_STEAMBRIDGE_DRM_PREFETCH, rejects('steambridge:not-ready'))
  }),

  update('user', OWNED_BY_FINISH),
  update('unattended', OWNED_BY_FINISH, undefined, {
    unattended: true,
    optInDlc: null
  }),
  update('opt-in-dlc-is-never-unattended', OWNED_BY_FINISH, undefined, {
    unattended: true,
    optInDlc: ['731']
  }),
  update('game-running', OWNED_BY_FINISH, running('running', false)),
  update('session-phase-unreadable', OWNED_BY_FINISH, (rig) =>
    rig.script(RUST_STEAMBRIDGE_SESSION_PHASE, rejects('steambridge:not-ready'))
  ),
  update('joins-a-live-run', BY_NOBODY, (rig) => holdSlot(rig, false)),
  update('waits-for-a-run-tearing-down', OWNED_BY_FINISH, (rig) =>
    holdSlot(rig, true)
  ),
  { ...update('second-update-joins-the-first', OWNED_BY_FINISH), runs: 2 },
  update('cancelled-while-reading-settings', BY_DRIVER, (rig) =>
    rig.script(
      RUST_STEAMBRIDGE_BRIDGE_BOTTLE_SETTINGS,
      cancelDuring(rig, CROSSOVER_SETTINGS)
    )
  ),
  update('cancelled-during-the-op', OWNED_BY_OP, (rig) => {
    updateAnswers(cancelDuring(rig, ABORTED))(rig)
  }),
  update('queue-signal-is-reused-and-kept', OWNED_BY_OP, (rig) => {
    const queued = rig.deps.aborts.create(APP_ID)
    updateAnswers(() => {
      queued.abort()
      return ABORTED
    })(rig)
  }),
  update('error-result', OWNED_BY_OP, updateAnswers(UPDATE_ERROR)),
  update('unreadable-reply', BY_NOBODY, updateAnswers({})),
  update(
    'op-panics',
    OWNED_BY_OP,
    updateAnswers(rejects('steambridge_update:panic'))
  ),
  update(
    'op-refused-not-ready',
    BY_DRIVER,
    updateAnswers(rejects('steambridge:not-ready'))
  ),
  update(
    'op-refused-shutting-down',
    BY_DRIVER,
    updateAnswers(rejects('steambridge:shutting-down'))
  ),
  update('drm-prefetch', OWNED_BY_FINISH, (rig) =>
    rig.script(RUST_STEAMBRIDGE_UPDATE, { ...UPDATED, drmPrefetch: DRM })
  ),
  update('drm-prefetch-rejection-is-logged', OWNED_BY_FINISH, (rig) => {
    rig.script(RUST_STEAMBRIDGE_UPDATE, { ...UPDATED, drmPrefetch: DRM })
    rig.script(RUST_STEAMBRIDGE_DRM_PREFETCH, rejects('steambridge:not-ready'))
  }),
  update('finish-not-confirmed-is-logged', BY_NOBODY, (rig) =>
    rig.script(RUST_STEAMBRIDGE_INSTALL_FINISH, { sent: false })
  ),
  update('engine-unavailable', OWNED_BY_FINISH, engineUnavailable)
]

async function recordMaintenance(spec: MaintenanceCase): Promise<GoldenCase> {
  return withDriverRig(async (rig) => {
    scriptHappy(rig)
    rig.script(RUST_STEAMBRIDGE_VERIFY, VERIFIED)
    rig.script(RUST_STEAMBRIDGE_UPDATE, UPDATED)
    rig.seedReadyBottle()
    spec.arrange?.(rig)
    const handle = {
      ...rig.handle,
      appId: spec.appId ?? APP_ID
    } as unknown as SteamGameHandle
    const opts = spec.opts ?? { unattended: false, optInDlc: null }
    const runs = spec.runs ?? 1

    const answers = await Promise.all(
      Array.from({ length: runs }, () =>
        (spec.op === 'verify'
          ? driveBridgeVerify(handle)
          : driveBridgeUpdate(handle, opts)
        ).catch((error: unknown) => ({
          threw: error instanceof Error ? error.message : String(error)
        }))
      )
    )
    await tick()

    const terminal = terminalOf(
      rig,
      spec.op === 'verify' ? RUST_STEAMBRIDGE_VERIFY : RUST_STEAMBRIDGE_UPDATE
    )
    expect(terminal).toEqual(spec.terminal)
    expect(rig.notifies).toEqual([])

    const step = rig.step(
      spec.op,
      spec.op === 'verify' ? {} : { ...opts, runs },
      {
        answers,
        terminal,
        warnings: [...rig.warnings],
        abortRegistered: rig.deps.aborts.has(APP_ID),
        inFlight:
          rig.deps.steamSession.gameSession.nativeInstallsInFlight.has(APP_ID)
      }
    )
    return rig.goldenCase(
      'bridge_maintenance',
      spec.id,
      { appId: handle.appId, currentPin: ENGINE_PINS.current.id },
      [step]
    )
  })
}

// ---------------------------------------------------------------------------------------------
// queue_handoff
// ---------------------------------------------------------------------------------------------

type HandOffMode = 'router' | 'install' | 'update' | 'settle'

const RUN_TOKEN = 'run-1'

const ELEMENT = {
  params: {
    appName: APP_ID,
    runner: 'steam',
    path: "/Applications/Steam's",
    platformToInstall: 'Windows',
    installLanguage: 'en-US',
    sdlList: [''],
    installDlcs: []
  }
}

function handOffFrame(
  mode: HandOffMode,
  result: InstallResult,
  nativeOrphan: boolean
): Record<string, unknown> {
  const answer = {
    router: null,
    install: {
      route: 'bridge',
      forceWindowsViaBottle: false,
      nativeOrphan
    },
    update: { unattended: true, optInDlc: null },
    settle: { result }
  }[mode]
  return { runToken: RUN_TOKEN, mode, element: ELEMENT, answer }
}

interface HandOffCase {
  id: string
  mode: HandOffMode
  /** What the run's driver answers. */
  outcome: InstallResult['status'] | 'throws'
  /** The queue cancels the run while its driver is working. */
  cancel?: 'driver' | 'orphan-removal'
  nativeOrphan?: boolean
  stopThrows?: boolean
  settleRejects?: boolean
  gameThrows?: boolean
  settled: InstallResult['status']
  stopped: boolean
}

const handOff = (
  mode: HandOffMode,
  outcome: HandOffCase['outcome'],
  settled: InstallResult['status'],
  stopped: boolean,
  extra: Partial<HandOffCase> = {}
): HandOffCase => ({
  id: [mode, outcome, ...(extra.cancel ? ['cancelled'] : [])].join('-'),
  mode,
  outcome,
  settled,
  stopped,
  ...extra
})

const HAND_OFF_CASES: HandOffCase[] = [
  handOff('router', 'done', 'done', false),
  handOff('router', 'error', 'error', true),
  handOff('router', 'abort', 'abort', true),
  handOff('router', 'throws', 'error', true),
  handOff('router', 'done', 'done', true, { cancel: 'driver' }),
  handOff('router', 'error', 'abort', true, { cancel: 'driver' }),
  handOff('install', 'done', 'done', true),
  handOff('install', 'error', 'error', true),
  handOff('install', 'throws', 'error', true),
  handOff('install', 'done', 'done', true, { cancel: 'driver' }),
  handOff('install', 'error', 'abort', true, { cancel: 'driver' }),
  handOff('install', 'done', 'done', true, {
    id: 'install-removes-the-native-orphan-first',
    nativeOrphan: true
  }),
  handOff('install', 'done', 'abort', true, {
    id: 'install-cancelled-during-orphan-removal',
    nativeOrphan: true,
    cancel: 'orphan-removal'
  }),
  handOff('update', 'done', 'done', false),
  handOff('update', 'error', 'error', false),
  handOff('update', 'abort', 'abort', false),
  handOff('update', 'throws', 'error', false),
  handOff('update', 'done', 'done', true, { cancel: 'driver' }),
  handOff('update', 'error', 'abort', true, { cancel: 'driver' }),
  handOff('settle', 'done', 'done', false),
  handOff('settle', 'error', 'error', true),
  handOff('settle', 'abort', 'abort', true),
  handOff('settle', 'done', 'done', true, { cancel: 'driver' }),
  handOff('router', 'error', 'error', true, {
    id: 'stop-failure-is-logged',
    stopThrows: true
  }),
  handOff('router', 'done', 'error', false, {
    id: 'game-constructor-throws',
    gameThrows: true
  }),
  handOff('router', 'done', 'done', false, {
    id: 'settle-not-taken-is-logged',
    settleRejects: true
  })
]

/** The listeners, over an IPC that only remembers them. */
function listen(rig: DriverRig, collab: HandOffCollaborators) {
  const listeners = new Map<string, (...args: unknown[]) => void>()
  registerSteamDownloadHandOff(
    {
      on: (channel: string, listener: (...args: unknown[]) => void) => {
        listeners.set(channel, listener)
      }
    } as unknown as Parameters<typeof registerSteamDownloadHandOff>[0],
    {
      managerDeps: () => rig.deps,
      requestRustInvoke: rig.requestRustInvoke
    },
    collab
  )
  const send = (channel: string, frame: unknown) =>
    listeners.get(channel)!({}, frame)
  return {
    run: (frame: unknown) => send('downloadsBridgeRun', frame),
    cancel: (frame: unknown = { runToken: RUN_TOKEN }) =>
      send('downloadsBridgeCancel', frame)
  }
}

/** A cancel from the queue while a driver that registered its controller is working. */
function cancelARegisteredRun(rig: DriverRig, cancel: () => void): void {
  const signal = rig.deps.aborts.create(APP_ID).signal
  cancel()
  rig.note('abort_seen', [signal.aborted])
  rig.deps.aborts.delete(APP_ID)
}

interface HandOffScript {
  outcome: HandOffCase['outcome']
  during?: () => void | Promise<void>
  duringOrphanRemoval?: () => void
  stopThrows?: boolean
  gameThrows?: boolean
}

/** Collaborators that record what ran, in the order it ran, and answer what the case says. */
function collaborators(
  rig: DriverRig,
  script: HandOffScript
): HandOffCollaborators {
  const answer = async (
    name: string,
    args: unknown[]
  ): Promise<InstallResult> => {
    rig.note(name, args)
    await script.during?.()
    if (script.outcome === 'throws') throw new Error(`${name} failed`)
    return { status: script.outcome }
  }
  const game = (appId: string) => {
    if (script.gameThrows) throw new Error('no such game')
    return {
      appId,
      deps: rig.deps,
      install: (args: unknown) => answer('router_install', [args]),
      stop: (parent: boolean) => {
        rig.note('router_stop', [parent])
        return script.stopThrows
          ? Promise.reject(new Error('stop failed'))
          : Promise.resolve()
      }
    }
  }
  return {
    game,
    removeDemotedNativeOrphan: () => {
      rig.note('remove_demoted_native_orphan', [APP_ID])
      script.duringOrphanRemoval?.()
      return Promise.resolve()
    },
    installBottleOrBridge: (_game: unknown, args: unknown, routed: unknown) =>
      answer('install_bottle_or_bridge', [args, routed]),
    driveBridgeUpdate: (_game: unknown, opts: unknown) =>
      answer('drive_bridge_update', [opts]),
    settleInstallAnswer: (_game: unknown, routed: unknown) =>
      answer('settle_install_answer', [routed])
  } as unknown as HandOffCollaborators
}

/** The result the shell was handed, from the recorded call. */
function settledOf(rig: DriverRig): InstallResult | undefined {
  const calls = rig.rust.filter((e) => e.channel === RUST_DOWNLOADS_RUN_SETTLED)
  expect(calls.length).toBeLessThanOrEqual(1)
  return (calls[0]?.args[0] as { result: InstallResult } | undefined)?.result
}

const stopsOf = (rig: DriverRig) =>
  rig.rust.filter((e) => e.channel === 'router_stop').length

/** Scripts the settle call, and answers a promise that resolves once it was made and recorded. */
function settleSignal(rig: DriverRig, refuses = false): Promise<void> {
  return new Promise<void>((resolve) => {
    rig.script(RUST_DOWNLOADS_RUN_SETTLED, () => {
      setImmediate(resolve)
      if (refuses) throw new Error('downloads:unknown-run')
      return true
    })
  })
}

function handOffGolden(
  rig: DriverRig,
  caseId: string,
  op: string,
  input: unknown
): GoldenCase {
  const settled = settledOf(rig) ?? null
  const step = rig.step(op, input, {
    settled,
    warnings: [...rig.warnings]
  })
  return rig.goldenCase('queue_handoff', caseId, { appId: APP_ID }, [step])
}

async function recordHandOff(spec: HandOffCase): Promise<GoldenCase> {
  return withDriverRig(async (rig) => {
    let cancel: () => void = () => undefined
    const cancelNow = () => cancelARegisteredRun(rig, cancel)
    const ipc = listen(
      rig,
      collaborators(rig, {
        outcome: spec.outcome,
        during: spec.cancel === 'driver' ? cancelNow : undefined,
        duringOrphanRemoval:
          spec.cancel === 'orphan-removal' ? cancelNow : undefined,
        stopThrows: spec.stopThrows,
        gameThrows: spec.gameThrows
      })
    )
    cancel = () => ipc.cancel()
    const settled = settleSignal(rig, spec.settleRejects)
    const frame = handOffFrame(
      spec.mode,
      { status: spec.outcome === 'throws' ? 'error' : spec.outcome },
      spec.nativeOrphan ?? false
    )
    ipc.run(frame)
    await settled

    expect(settledOf(rig)?.status).toBe(spec.settled)
    expect(stopsOf(rig)).toBe(spec.stopped ? 1 : 0)
    return handOffGolden(rig, spec.id, spec.mode, {
      frame,
      cancel: spec.cancel ?? null
    })
  })
}

/** The listener's own edges, which no driver outcome reaches. */
const HAND_OFF_EDGES: [string, () => Promise<GoldenCase>][] = [
  [
    'bad-run-frame-is-dropped',
    () =>
      withDriverRig(async (rig) => {
        const ipc = listen(rig, collaborators(rig, { outcome: 'done' }))
        const frame = {
          ...handOffFrame('router', { status: 'done' }, false),
          extra: true
        }
        ipc.run(frame)
        await tick()
        expect(rig.rust).toEqual([])
        return handOffGolden(rig, 'bad-run-frame-is-dropped', 'router', {
          frame,
          cancel: null
        })
      })
  ],
  [
    'bad-cancel-frame-is-dropped',
    () =>
      withDriverRig(async (rig) => {
        const ipc = listen(rig, collaborators(rig, { outcome: 'done' }))
        const frame = { runToken: RUN_TOKEN, extra: true }
        ipc.cancel(frame)
        await tick()
        expect(rig.rust).toEqual([])
        return handOffGolden(rig, 'bad-cancel-frame-is-dropped', 'cancel', {
          frame
        })
      })
  ],
  [
    'cancel-of-an-unknown-run-is-ignored',
    () =>
      withDriverRig(async (rig) => {
        const ipc = listen(rig, collaborators(rig, { outcome: 'done' }))
        const signal = rig.deps.aborts.create(APP_ID).signal
        const frame = { runToken: 'run-unknown' }
        ipc.cancel(frame)
        await tick()
        expect(signal.aborted).toBe(false)
        rig.note('abort_seen', [signal.aborted])
        return handOffGolden(
          rig,
          'cancel-of-an-unknown-run-is-ignored',
          'cancel',
          { frame }
        )
      })
  ],
  [
    'late-controller-is-aborted-again',
    () =>
      withDriverRig(async (rig) => {
        let cancel: () => void = () => undefined
        const ipc = listen(
          rig,
          collaborators(rig, {
            outcome: 'abort',
            during: async () => {
              // Cancelled before any controller exists; the driver registers one afterwards.
              cancel()
              const signal = rig.deps.aborts.create(APP_ID).signal
              rig.note('abort_seen', [signal.aborted])
              await new Promise<void>((resolve) =>
                signal.addEventListener('abort', () => resolve(), {
                  once: true
                })
              )
              rig.note('abort_seen', [signal.aborted])
            }
          })
        )
        cancel = () => ipc.cancel()
        const settled = settleSignal(rig)
        const frame = handOffFrame('install', { status: 'abort' }, false)
        ipc.run(frame)
        await settled
        expect(settledOf(rig)?.status).toBe('abort')
        return handOffGolden(
          rig,
          'late-controller-is-aborted-again',
          'install',
          {
            frame,
            cancel: 'before-registration'
          }
        )
      })
  ]
]

// ---------------------------------------------------------------------------------------------
// native_orphan
// ---------------------------------------------------------------------------------------------

interface OrphanCase {
  id: string
  appleSilicon?: boolean
  /** The `mac_arch` of the metadata entry; `null` seeds none. */
  macArch?: '32' | '64' | null
  arrange?: (rig: DriverRig) => void
  /** The calls the cleanup must reach, so an early failure cannot record an empty case. */
  calls: string[]
}

const installedAt = (rig: DriverRig, ...segments: string[]) => ({
  state: 'installed',
  stateFlags: 4,
  installPath: [rig.home, 'Steam', 'steamapps', ...segments].join('/'),
  sizeOnDisk: '1024',
  buildid: '100'
})

const safety = (verdict: string, reason: string, otherKey?: string) => ({
  overall: verdict,
  items: [
    {
      id: 'copy',
      verdict,
      reason,
      ...(otherKey ? { otherKey } : {}),
      isLink: false,
      absent: false
    }
  ]
})

/** A Mac with an installed native copy whose removal goes well; a case re-scripts what it is about. */
function scriptOrphan(rig: DriverRig): void {
  rig.script(RUST_STEAMPOLL_ACF_READ_STATE, installedAt(rig, 'common', 'HOARD'))
  rig.script(RUST_SAFETY_CHECK_REMOVAL, safety('yes', 'ok'))
  rig.script(RUST_STEAMPOLL_ACF_REMOVE_COPY, {
    status: 'removed',
    manifestOnly: false
  })
  rig.script(RUST_STEAMLIB_UNINSTALL_OBSERVE, { rev: 1, entry: null })
}

const READ = [RUST_STEAMPOLL_ACF_READ_STATE]
const UNPLACED = [...READ, ...READ, RUST_STEAMLIB_UNINSTALL_OBSERVE]
const CHECKED = [...READ, ...READ, RUST_SAFETY_CHECK_REMOVAL]
const BLOCKED = [...CHECKED, RUST_STEAMLIB_UNINSTALL_OBSERVE]
const REMOVED = [
  ...CHECKED,
  RUST_STEAMPOLL_ACF_REMOVE_COPY,
  RUST_STEAMLIB_UNINSTALL_OBSERVE
]

const ORPHAN_CASES: OrphanCase[] = [
  { id: 'intel-host-keeps-its-copy', calls: [], appleSilicon: false },
  { id: 'no-metadata', calls: [], macArch: null },
  { id: 'mac-arch-is-not-32', calls: [], macArch: '64' },
  {
    id: 'native-not-installed',
    calls: READ,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_READ_STATE, { state: 'absent' })
  },
  {
    id: 'native-downloading',
    calls: READ,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_READ_STATE, {
        state: 'downloading',
        stateFlags: 1026,
        bytesDownloaded: 1,
        bytesToDownload: 2,
        bytesStaged: 0,
        bytesToStage: 2
      })
  },
  {
    id: 'native-state-unreadable',
    calls: READ,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_READ_STATE, rejects('steampoll:not-ready'))
  },
  { id: 'removal-done', calls: REMOVED },
  {
    id: 'removal-of-a-manifest-only',
    calls: REMOVED,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_REMOVE_COPY, {
        status: 'removed',
        manifestOnly: true
      })
  },
  {
    id: 'removal-refused-by-safety',
    calls: BLOCKED,
    arrange: (rig) =>
      rig.script(
        RUST_SAFETY_CHECK_REMOVAL,
        safety('no', 'nested-known-install', 'gog:other-title')
      )
  },
  {
    id: 'removal-refused-when-safety-does-not-answer',
    calls: BLOCKED,
    arrange: (rig) =>
      rig.script(RUST_SAFETY_CHECK_REMOVAL, rejects('safety:not-ready'))
  },
  {
    id: 'removal-refused-for-an-unplaceable-install-root',
    calls: UNPLACED,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_READ_STATE, installedAt(rig, 'HOARD'))
  },
  {
    id: 'removal-refused-by-rust',
    calls: REMOVED,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_REMOVE_COPY, {
        status: 'refused',
        reason: 'downloading'
      })
  },
  {
    id: 'removal-call-rejected',
    calls: REMOVED,
    arrange: (rig) =>
      rig.script(RUST_STEAMPOLL_ACF_REMOVE_COPY, rejects('steampoll:not-ready'))
  },
  {
    id: 'removal-throws-and-the-install-goes-on',
    calls: REMOVED,
    arrange: (rig) =>
      rig.script(RUST_STEAMLIB_UNINSTALL_OBSERVE, rejects('steamlib:not-ready'))
  }
]

async function recordOrphan(spec: OrphanCase): Promise<GoldenCase> {
  return withDriverRig(
    async (rig) => {
      scriptOrphan(rig)
      const macArch = spec.macArch === undefined ? '32' : spec.macArch
      if (macArch) rig.seedMetadata({ title: 'Oracle Game', mac_arch: macArch })
      spec.arrange?.(rig)
      // It never rejects: a failed cleanup is logged and the install goes on.
      await expect(
        removeDemotedNativeOrphan(rig.handle as unknown as SteamGameHandle)
      ).resolves.toBeUndefined()
      expect(rig.rust.map((e) => e.channel)).toEqual(spec.calls)
      const step = rig.step(
        'remove_demoted_native_orphan',
        { appleSilicon: spec.appleSilicon ?? true },
        { warnings: [...rig.warnings] }
      )
      return rig.goldenCase('native_orphan', spec.id, { appId: APP_ID }, [step])
    },
    { appleSilicon: spec.appleSilicon }
  )
}

// ---------------------------------------------------------------------------------------------
// The families
// ---------------------------------------------------------------------------------------------

const MAINTENANCE_FLOOR = 42
const HAND_OFF_FLOOR = 30
const ORPHAN_FLOOR = 14

const FAMILIES: [string, number, [string, () => Promise<GoldenCase>][]][] = [
  [
    'bridge_maintenance',
    MAINTENANCE_FLOOR,
    MAINTENANCE_CASES.map((spec) => [spec.id, () => recordMaintenance(spec)])
  ],
  [
    'queue_handoff',
    HAND_OFF_FLOOR,
    [
      ...HAND_OFF_CASES.map((spec): [string, () => Promise<GoldenCase>] => [
        spec.id,
        () => recordHandOff(spec)
      ]),
      ...HAND_OFF_EDGES
    ]
  ],
  [
    'native_orphan',
    ORPHAN_FLOOR,
    ORPHAN_CASES.map((spec) => [spec.id, () => recordOrphan(spec)])
  ]
]

describe.each(FAMILIES)('%s goldens', (family, floor, cases) => {
  it.each(cases)('%s', async (id, record) => {
    writeOrCompareGolden(family, id, await record(), goldenOptions())
  })

  it('holds its floor', () => {
    const ids = cases.map(([id]) => id)
    syncManifest(family, ids, floor, goldenOptions())
    assertManifest(family, ids, floor, goldenOptions())
    expectEmptyCasesToFail(family, floor, goldenOptions())
  })
})
