import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { WineInstallation } from 'common/types'
import {
  isSteamBottleSetupFinished,
  useSteamBottleSetup
} from 'frontend/state/SteamBottleSetup'
import type { SteamBottleSetupPhase } from 'frontend/state/SteamBottleSetup'
import { handleSteamBottleProvisioned } from 'frontend/state/steamBottleResume'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader
} from 'frontend/components/UI/Dialog'
import WineSelector from 'frontend/screens/Library/components/InstallModal/WineSelector'
import { useAwaited } from 'frontend/hooks/useAwaited'
import {
  DEFAULT_STEAM_BOTTLE_NAME,
  resolveSteamBottleSeedEngine,
  resolveSubmittedBottleEngine
} from './steamBottleDefaults'
import './SteamBottleSetup.scss'

// quick 261223-ujg: the phase and the error live in the store (the page button, the stacked
// notice and the install resume read the same answer). Module scope keeps these two wrappers out of
// every effect's dependency array.
const setPhase = (phase: SteamBottleSetupPhase) =>
  useSteamBottleSetup.getState().setPhase(phase)
const setProvisionError = (error?: string) =>
  useSteamBottleSetup.getState().setError(error)

const STATUS_POLL_INTERVAL_MS = 3000

// 34.13 review C-20: ~10 minutes at STATUS_POLL_INTERVAL_MS with no news.
// Generous enough for a slow bottle, but finite — a permanently-erroring `steamBottleStatus` channel must terminate
// into the `error` phase (the only phase carrying a "Try again" button)
// instead of looping with a "this can take a while" banner forever.
const MAX_STATUS_POLL_ATTEMPTS = 200

// Phase 17 (17-06), D-07/D-09: guided consent + engine-choice surface, opened
// exclusively by the global SteamBottleSetup store (which is itself only ever
// opened by the backend `steamBottleSetupRequired` signal — D-11-safe, see
// SteamBottleSetup.ts). This component renders ONLY the consent step: a
// blocking MUI Dialog (explicit confirmation is the whole point). Once the user
// confirms, it renders nothing: the store owns the phase, the stacked
// SteamBottleSetupNotice shows provisioning / ready / error in the shared
// bottom-right region (sketch 006), and this component's status poll hands the
// ready bottle to handleSteamBottleProvisioned, which resumes the install that
// triggered Setup (quick 261223-ujg).
const SteamBottleSetup = () => {
  const { t } = useTranslation('gamepage')
  const { t: tGamelib } = useTranslation('gamelib')
  const { isOpen, appName, phase, close } = useSteamBottleSetup()

  const [winePrefix, setWinePrefix] = useState('')
  const [wineVersion, setWineVersion] = useState<WineInstallation>()
  const [wineVersionList, setWineVersionList] = useState<WineInstallation[]>([])
  const [enginesFetched, setEnginesFetched] = useState(false)
  const [crossoverBottle, setCrossoverBottle] = useState('')
  // D-15 (34.13-09) read half: the wine engine persisted in
  // steamBottleConfigStore, surfaced via 34.13-07's isSteamBottleEligible
  // verdict. `undefined` legitimately means "nothing was ever persisted" —
  // kept as its OWN boolean settle flag below rather than inferred from this
  // being non-undefined, so "still loading" and "loaded, nothing persisted"
  // stay distinguishable.
  const [persistedWineVersion, setPersistedWineVersion] =
    useState<WineInstallation>()
  const [persistedLookupSettled, setPersistedLookupSettled] = useState(false)

  const pollRef = useRef<ReturnType<typeof setInterval>>()
  // C-20: attempt counter for the status poll's terminal bound. A ref, not
  // state — incrementing it must not re-render (and must not restart the
  // interval by changing the effect's dependency array).
  const attemptsRef = useRef(0)

  const globalConfig = useAwaited(() => window.api.requestAppSettings())

  // Reset all local wizard state whenever a NEW guided-setup session opens
  // (a different appName may trigger this after a previous session closed).
  useEffect(() => {
    if (!isOpen) return
    setPhase('consent')
    setProvisionError(undefined)
    // D-15 (34.13-09): also clear the seeded engine and its persisted-lookup
    // state. The seeding effect below latches on the first non-undefined
    // engine it sets (guarded by `wineVersion` itself) and never seeds
    // again — without this reset, a SECOND guided-setup session in the same
    // app run would keep the FIRST session's engine forever and never
    // consult the new session's persisted value (<verified_findings> item 3).
    setWineVersion(undefined)
    setPersistedWineVersion(undefined)
    setPersistedLookupSettled(false)
    // 34.13 review C-06: the engine list and its own settle flag must reset
    // too, and for the same reason. `enginesFetched` is the seeding effect's
    // guard against "seed before the engine list is known" -- but it is
    // already `true` on session 2 (session 1 set it and nothing cleared it),
    // so the guard is INERT there: the seed can fire the instant
    // `persistedLookupSettled` flips, computing its default against session
    // 1's STALE `wineVersionList`, before the re-issued getAlternativeWine()
    // resolves. If the user installed CrossOver between the two sessions,
    // the derived default is computed from a list that does not contain it
    // -- exactly the failure the guard was written for.
    setEnginesFetched(false)
    setWineVersionList([])
  }, [isOpen, appName])

  // D-03: fetch the available compatibility engines. `enginesFetched` gates the
  // seeding effect below so we only choose a default engine once the list is
  // known — otherwise a CrossOver engine that loads after globalConfig would be
  // missed (the seed runs once and is guarded by `wineVersion`).
  //
  // 34.13 review C-18: this effect MUST track the same session key as the
  // reset effect above (`[isOpen, appName]`), not a strict subset of it. The
  // reset clears `enginesFetched`/`wineVersionList`, and this is their ONLY
  // writer. Keyed on `[isOpen]` alone, an `appName` change with `isOpen`
  // already true — `open(appName)` is `set({ isOpen: true, appName })`, and
  // the backend emits `steamBottleSetupRequired` from three sites on both
  // install() and launch() while this deliberately-non-modal banner is up —
  // zeroed both and nothing ever refilled them. The seeding effect's
  // `!enginesFetched` guard then returned forever: `wineVersion` stayed
  // undefined (D-15's persisted engine never seeded), `WineSelector` got an
  // empty list so the engine field was disabled and the "no CrossOver engine
  // detected" notice showed to users who have one, and `handleConfirm`
  // submitted `wineVersion: undefined`.
  useEffect(() => {
    if (!isOpen) return
    let cancelled = false
    void window.api
      .getAlternativeWine()
      .then((list: WineInstallation[]) => {
        if (cancelled) return
        setWineVersionList(list)
        setEnginesFetched(true)
      })
      .catch(() => {
        // 34.13 review C-19, sibling instance: the same bare-`void` shape the
        // poll carried. A rejected engine list must still SETTLE, otherwise
        // the seeding effect's `!enginesFetched` guard wedges the wizard
        // forever (the C-18 failure mode, reached by a different route).
        if (cancelled) return
        setWineVersionList([])
        setEnginesFetched(true)
      })
    return () => {
      cancelled = true
    }
  }, [isOpen, appName])

  // D-15 (34.13-09) read half: fetch the persisted wine engine over 34.13-07's
  // real IPC channel, keyed on the session (isOpen + appName) rather than
  // useAwaited — useAwaited's [] dep list fires once at mount, before any
  // session exists, so it would fetch for the wrong game exactly once,
  // forever (<verified_findings> item 1). Mirrors the engine-fetch effect's
  // own cancelled-guard shape immediately above.
  useEffect(() => {
    if (!isOpen) return
    if (!appName) {
      // No game to look up yet — settle immediately so the seeding effect
      // below is never wedged waiting on a lookup that will never fire.
      setPersistedLookupSettled(true)
      return
    }
    let cancelled = false
    void window.api
      .isSteamBottleEligible(appName)
      .then((verdict) => {
        if (cancelled) return
        // Only wineVersion is consumed here: `eligible` is already the
        // reason the wizard is open (re-gating on it would be a frontend
        // re-derivation of an authority D-09 places in the backend), and
        // `bottleName` is 34.13-10's read-only concern, never this wizard's
        // (<verified_findings> item 5).
        setPersistedWineVersion(verdict.wineVersion)
        setPersistedLookupSettled(true)
      })
      .catch(() => {
        if (cancelled) return
        // Degrade to today's derived default rather than hang — every
        // terminal path (resolve, reject, skip) settles exactly once.
        setPersistedLookupSettled(true)
      })
    return () => {
      cancelled = true
    }
  }, [isOpen, appName])

  useEffect(() => {
    if (
      !globalConfig ||
      wineVersion ||
      !enginesFetched ||
      !persistedLookupSettled
    )
      return
    // D-15 (34.13-09): a persisted engine (read above) wins verbatim over the
    // CrossOver-preferring derivation — the seeding effect latches on the
    // FIRST non-undefined engine it sets (guard above, `wineVersion` itself),
    // so seeding before the persisted-lookup settles would make the derived
    // default PERMANENT and silently discard the user's earlier answer. The
    // CrossOver preference itself is unchanged: the bottle is created via
    // CrossOver's cxbottle (17-01/17-04), so CrossOver is the correct default
    // even when the user's global engine is plain Wine (17-06 UAT finding) —
    // resolveSteamBottleSeedEngine delegates to that exact derivation when
    // nothing is persisted.
    setWineVersion(
      resolveSteamBottleSeedEngine(
        persistedWineVersion,
        globalConfig.wineVersion,
        wineVersionList
      )
    )
    setWinePrefix(globalConfig.defaultWinePrefixDir)
    // ALWAYS the dedicated Steam bottle, never the user's shared GOG/Epic
    // bottle (globalConfig.wineCrossoverBottle) — the two must stay distinct
    // (17-02). Seeding the shared name here was the 17-06 UAT bug that would
    // have provisioned Steam into the shared bottle.
    setCrossoverBottle(DEFAULT_STEAM_BOTTLE_NAME)
  }, [
    globalConfig,
    wineVersion,
    enginesFetched,
    wineVersionList,
    persistedWineVersion,
    persistedLookupSettled
  ])

  // Background-task progress: poll steamBottleStatus while provisioning is
  // underway. steamBottleProvision answers once Steam is installed and started;
  // its self-update and sign-in go on after that and are only seen here (quick
  // 261230-bsh). When they end the poll hands
  // over to handleSteamBottleProvisioned (store phase -> 'ready', and the
  // deferred install resumes once); the phase leaving 'provisioning' tears this
  // effect down. The stacked notice owns what the user reads and dismisses
  // (quick 261223-ujg).
  //
  // 34.13 review C-05: keyed on `isOpen` as well as `phase`. This component
  // is mounted PERMANENTLY in App.tsx -- `isOpen: false` only makes it
  // `return null`, it never unmounts -- and `phase` is reset only by the
  // session effect above, which begins `if (!isOpen) return` and therefore
  // resets on OPEN, never on close. So clicking "Done" left `phase ===
  // 'provisioning'`, the effect did not re-run, its cleanup never fired, and
  // `steamBottleStatus()` kept being invoked every 3s for the remaining life
  // of the app. The interval only self-clears when `status.provisioned`
  // turns true, which never happens if the user cancelled the Steam
  // installer or the channel is erroring (the WR-03 `.catch` deliberately
  // keeps polling in that case).
  //
  // 34.13 review C-20: the C-05 fix scoped the poll's LIFETIME; it did not
  // BOUND it, despite `ff5ac9e8a`'s subject saying "bound". With the surface
  // open in `phase === 'provisioning'`, a `steamBottleStatus` channel that
  // rejects on every call polled forever: the banner read "Setting up Steam —
  // this can take a while on first run." indefinitely with no error, no "Try
  // again" (that button exists only in the `error` phase) and no way to tell
  // "slow" from "dead channel". The only terminal state reachable from
  // `provisioning` was `provisioned === true`. MAX_STATUS_POLL_ATTEMPTS now
  // terminates into the `error` phase, which is the one phase that offers a
  // retry.
  useEffect(() => {
    if (!isOpen || phase !== 'provisioning') {
      if (pollRef.current) {
        clearInterval(pollRef.current)
        pollRef.current = undefined
      }
      return
    }

    attemptsRef.current = 0

    const poll = () => {
      attemptsRef.current += 1
      if (attemptsRef.current > MAX_STATUS_POLL_ATTEMPTS) {
        if (pollRef.current) {
          clearInterval(pollRef.current)
          pollRef.current = undefined
        }
        setProvisionError(
          t(
            'gamelib:steam.bottle.statusPollTimeout',
            'GameLib stopped hearing back about the Steam bottle setup. It may still be running — check for a Steam installer window, then try again.'
          )
        )
        setPhase('error')
        return
      }
      void window.api
        .steamBottleStatus()
        .then((status) => {
          if (status.firstRun) {
            // The backend is following the setup and bounds it itself, also while it
            // waits for the user to sign in, so this answer is news, not silence.
            attemptsRef.current = 0
          }
          useSteamBottleSetup.getState().setFirstRun(status.firstRun)
          if (isSteamBottleSetupFinished(status)) {
            if (pollRef.current) {
              clearInterval(pollRef.current)
              pollRef.current = undefined
            }
            // Marks the store ready (once) and replays the install Setup
            // deferred. The phase leaving 'provisioning' tears this effect
            // down; a late tick after close() is a no-op in the store.
            handleSteamBottleProvisioned()
          }
        })
        .catch(() => {
          // 34.13 review WR-03: `void` alone silences the lint rule but
          // attaches NO rejection handler -- under the Tauri sidecar an
          // unported/erroring channel rejects, which produced an unhandled
          // rejection every STATUS_POLL_INTERVAL_MS for the whole
          // provisioning phase. A rejected status READ is not proof the
          // provisioning failed, so keep polling (the interval is still
          // armed) and let the next tick answer -- but never leave the
          // rejection unhandled. C-20 supplies the terminal the WR-03
          // decision deliberately withholds from any single tick: the
          // attempt bound above.
        })
    }
    poll()
    pollRef.current = setInterval(poll, STATUS_POLL_INTERVAL_MS)

    return () => {
      if (pollRef.current) {
        clearInterval(pollRef.current)
        pollRef.current = undefined
      }
    }
    // `t` is included because C-20's terminal branch reads the catalog.
    // react-i18next memoises `t` per namespace, so its identity changes only
    // on a language switch — which legitimately should restart the poll (and
    // its attempt counter) rather than leave a stale-language error queued.
  }, [isOpen, phase, t])

  if (!isOpen) {
    return null
  }

  const handleCancel = () => {
    close()
  }

  const handleConfirm = async () => {
    setPhase('provisioning')
    setProvisionError(undefined)
    try {
      // 34.13 review C-03: never forward an engine the dialog's OWN D-16
      // filter refuses to offer. A GPTK/plain-Wine engine can be armed here
      // without any user choice (the Phase-17 global fallback, or a
      // persisted correction), and since D-16 emptied `engineOptions` it is
      // invisible and unselectable while still being submitted to a
      // `cxbottle`-only provisioner. `undefined` lets `provisionBottle`
      // resolve CrossOver itself, and fail with errorCode 'crossover-missing'
      // if none is installed (GameLib never installs CrossOver).
      const result = await window.api.steamBottleProvision({
        bottleName: crossoverBottle || undefined,
        wineVersion: resolveSubmittedBottleEngine(wineVersion)
      })
      if (result.status === 'error') {
        setProvisionError(
          result.errorCode === 'crossover-missing'
            ? tGamelib(
                'gamelib:steam.install.crossoverRequired',
                'CrossOver is required to install Windows games on macOS. Install it from codeweavers.com, then try again.'
              )
            : result.error
        )
        setPhase('error')
      }
    } catch (error) {
      // 34.13 review C-02. WR-03 attached a `.catch` to the 3s status POLL
      // and stopped there, but the wedge WR-03 was filed for originates
      // here: `steamBottleProvision` is `ipcRenderer.invoke` under Electron
      // and the sidecar transport under Tauri, and BOTH reject on a backend
      // throw, a dead sidecar or a transport timeout. Unhandled, that left
      // `phase === 'provisioning'` forever -- the banner reading "Setting up
      // Steam - this can take a while on first run." with no error, no "Try
      // again" (that button only exists in the `error` phase) and the poll
      // still armed. Exactly the reported symptom.
      //
      // NOTE the asymmetry with the poll's `.catch` below, and it is
      // deliberate: a rejected status READ is merely an UNKNOWN verdict, so
      // that one keeps polling. A rejected PROVISION is a FAILED provision.
      setProvisionError(error instanceof Error ? error.message : String(error))
      setPhase('error')
    }
  }

  // quick 261223-ujg: the stacked SteamBottleSetupNotice owns provisioning, ready
  // and error; this component renders only the consent Dialog. Its buttons call
  // the store's close(), which resets the phase (C-20) and drops the pending
  // install (C-17).
  if (phase !== 'consent') {
    return null
  }

  return (
    <Dialog
      onClose={handleCancel}
      showCloseButton
      className="steamBottleSetupDialog"
    >
      <DialogHeader onClose={handleCancel}>
        {t('bottle.setup.title', 'Set up Steam for macOS')}
      </DialogHeader>
      <DialogContent>
        <p>
          {t(
            'bottle.setup.consent',
            'This game needs the Windows version of Steam, which does not run natively on macOS. GameLib will download and install a full Windows Steam client (several GB) inside a dedicated CrossOver/Wine bottle, one time only. Future installs and launches of Windows-only Steam games will reuse this bottle automatically.'
          )}
        </p>
        <p className="steamBottleSetupEngineLabel">
          <b>{t('bottle.setup.engine', 'Compatibility engine')}:</b>
        </p>
        <WineSelector
          appName={appName ?? 'steam-bottle'}
          runner="steam"
          winePrefix={winePrefix}
          setWinePrefix={setWinePrefix}
          wineVersion={wineVersion}
          setWineVersion={setWineVersion}
          wineVersionList={wineVersionList}
          crossoverBottle={crossoverBottle}
          setCrossoverBottle={setCrossoverBottle}
          sharedPrefixNote={t(
            'bottle.setup.sharedPrefixNote',
            'Reuses your global shared prefix/bottle instead of a dedicated one. Not recommended for Steam — the Windows Steam client should stay in its own dedicated GameLibSteam bottle.'
          )}
          // CR-01 (17-17): remove the shared-prefix escape hatch entirely on
          // the Steam setup path — the shared GameLib GOG/Epic bottle must
          // never be selectable for the dedicated Steam bottle. The Task 1
          // backend guard remains the authoritative stop; this removes the
          // reachable UI source that fed globalConfig.wineCrossoverBottle in.
          hideSharedPrefixToggle
          initiallyOpen
        />
      </DialogContent>
      <DialogFooter>
        {/* C-02: `void` on the JSX attribute so no promise floats off an
            event handler -- the try/catch inside handleConfirm makes it
            non-rejecting, and this states that intent at the call site. */}
        <button
          onClick={() => void handleConfirm()}
          className="button is-primary"
        >
          {t('bottle.setup.confirm', 'Set up Steam')}
        </button>
        <button onClick={handleCancel} className="button is-secondary outline">
          {t('bottle.setup.cancel', 'Not now')}
        </button>
      </DialogFooter>
    </Dialog>
  )
}

export default SteamBottleSetup
