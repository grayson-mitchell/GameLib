import type { IpcRendererEvent } from 'common/types/hostTypes'
import { create } from 'zustand'
import { Runner } from 'common/types'
import type {
  SteamBottleFirstRun,
  SteamBottleResumeInstall
} from 'common/types/steam'
import { hasCapability } from 'common/storeCapabilities'

// quick 261223-ujg: the setup phase lives here, not in the wizard component, so the page button,
// the stacked notice and the one-shot install resume all read ONE answer. `consent` is the modal
// Dialog; `provisioning`, `ready` and `error` are the stacked notice.
export type SteamBottleSetupPhase =
  | 'consent'
  | 'provisioning'
  | 'ready'
  | 'error'

interface SteamBottleSetupState {
  isOpen: boolean
  appName?: string
  phase: SteamBottleSetupPhase
  error?: string
  // Where the backend says the setup stands (quick 261230-bsh). Kept into 'ready', whose text depends
  // on whether Steam was signed in.
  firstRun?: SteamBottleFirstRun
  // The install that triggered Setup and is replayed once the bottle is ready. Absent for a Play-
  // or uninstall-triggered Setup (their frames carry none).
  resumeInstall?: SteamBottleResumeInstall
  open: (appName: string, resumeInstall?: SteamBottleResumeInstall) => void
  close: () => void
  setPhase: (phase: SteamBottleSetupPhase) => void
  setError: (error?: string) => void
  setFirstRun: (firstRun?: SteamBottleFirstRun) => void
  // 'provisioning' -> 'ready', once. Returns the session for the caller to act on, or null when
  // there is nothing to mark (closed, or not provisioning): a late poll tick is then a no-op.
  markReady: () => {
    appName: string
    resumeInstall?: SteamBottleResumeInstall
  } | null
}

// Phase 17 (17-06), D-07: single global store driving the guided
// bottle-setup surface. Opened EXCLUSIVELY in response to the backend
// `steamBottleSetupRequired` push (see `handleSteamBottleSetupRequiredSignal`
// below, wired up once in the old GlobalState class) — never by a frontend eligibility
// check on raw `gameInfo.is_mac_native`. D-11-safe eligibility (platformsCaptured
// -aware) lives entirely in the backend's `isBottleEligible`; the frontend
// only reflects that decision.
export const useSteamBottleSetup = create<SteamBottleSetupState>()(
  (set, get) => ({
    isOpen: false,
    appName: undefined,
    phase: 'consent',
    error: undefined,
    firstRun: undefined,
    resumeInstall: undefined,
    open: (appName, resumeInstall) => {
      const current = get()
      if (current.isOpen && current.appName === appName) {
        // The backend emits this frame from several sites while a session is up: a repeat for the
        // same game keeps the phase, and keeps a pending resume unless the frame brings a new one.
        if (resumeInstall) set({ resumeInstall })
        return
      }
      set({
        isOpen: true,
        appName,
        phase: 'consent',
        error: undefined,
        firstRun: undefined,
        resumeInstall
      })
    },
    // C-20: `phase` must never describe an operation nobody is observing, so closing resets it,
    // and drops the pending install (C-17: a walked-away session never dispatches an install).
    close: () =>
      set({
        isOpen: false,
        phase: 'consent',
        error: undefined,
        firstRun: undefined,
        resumeInstall: undefined
      }),
    setPhase: (phase) => set({ phase }),
    setError: (error) => set({ error }),
    setFirstRun: (firstRun) => set({ firstRun }),
    markReady: () => {
      const { isOpen, appName, phase, resumeInstall } = get()
      if (!isOpen || !appName || phase !== 'provisioning') return null
      set({ phase: 'ready' })
      return { appName, resumeInstall }
    }
  })
)

// quick 261230-bsh: `provisioned` turns true as soon as the installer is done, while Steam still updates itself and
// waits for a sign-in. The setup is over when that first run ended, or when the backend knows of none.
export const isSteamBottleSetupFinished = (status: {
  provisioned: boolean
  firstRun?: SteamBottleFirstRun
}): boolean =>
  status.provisioned &&
  (!status.firstRun ||
    status.firstRun.phase === 'done' ||
    status.firstRun.phase === 'skipped')

const normaliseResume = (
  raw: unknown
): SteamBottleResumeInstall | undefined => {
  if (typeof raw !== 'object' || raw === null) return undefined
  const { forceWindowsViaBottle, optInDlc } = raw as {
    forceWindowsViaBottle?: unknown
    optInDlc?: unknown
  }
  return {
    forceWindowsViaBottle: forceWindowsViaBottle === true,
    optInDlc: Array.isArray(optInDlc)
      ? optInDlc.filter((id): id is string => typeof id === 'string')
      : []
  }
}

// Extracted as a standalone, directly-testable function (rather than an
// inline arrow registered in the old GlobalState class) so unit tests can simulate the
// backend signal firing without mounting the GlobalState class component —
// this project's frontend jest config has no jsdom (see jest.config.js
// docstring), so class-component instantiation/mounting isn't feasible here.
export const handleSteamBottleSetupRequiredSignal = (
  _e: IpcRendererEvent,
  {
    appName,
    resumeInstall
  }: { appName: string; resumeInstall?: SteamBottleResumeInstall }
): void => {
  useSteamBottleSetup.getState().open(appName, normaliseResume(resumeInstall))
}

// Phase 17 (17-11), GAP 3 gap-closure: the single source-of-truth predicate
// for "is a guided bottle-setup surface active for THIS game right now" —
// consumed by the game page (MainButton/GameStatus, via GameContext's
// is.settingUpBottle). Exported as one pure function (rather than
// re-deriving the condition on each consumer) so the button and the
// setup surface cannot desync. quick 261223-ujg: only the consent and
// provisioning phases count; once the bottle is ready (or setup stopped with an
// error) the page button returns to normal and the stacked notice carries the rest.
export const isSteamBottleSetupActiveFor = (
  state: { isOpen: boolean; appName?: string; phase: SteamBottleSetupPhase },
  appName: string,
  runner: Runner
): boolean => {
  return (
    state.isOpen &&
    state.appName === appName &&
    (state.phase === 'consent' || state.phase === 'provisioning') &&
    hasCapability(runner, 'usesBottleRuntime')
  )
}
