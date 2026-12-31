import { useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import {
  faClock,
  faEyeSlash,
  faHourglassHalf,
  faMagnifyingGlass,
  faRightToBracket,
  faTriangleExclamation,
  faWrench,
  faXmark
} from '@fortawesome/free-solid-svg-icons'
import type { IconDefinition } from '@fortawesome/free-solid-svg-icons'

import { useEngineState } from 'frontend/state/EngineState'
import { useSteamRequestNotice } from 'frontend/state/SteamRequestNotice'
import { liveLaunchWithoutSteamSetting } from 'frontend/state/launchWithoutSteamSetting'
import { bridgeBottlePath } from 'frontend/screens/Game/GamePage/actions/bridgeBottle'
import { useSuppressStoreEmbedWhile } from 'frontend/components/UI/NavShell/StoreEmbedSuppressionContext'
import {
  renderNoticeSlot,
  useNoticePhaseFallback
} from 'frontend/components/UI/NoticeStack/noticeSlot'
import type { NoticePhase } from 'frontend/components/UI/NoticeStack/noticeSlot'
import './index.scss'

type Reason = 'cx-missing' | 'cx-expired' | 'cx-broken'
interface Shown {
  reason: Reason
  seq: number
  phase: NoticePhase
}

type OverlayStepId =
  | 'steam-dylibs'
  | 'shim'
  | 'crossover-detect'
  | 'clone'
  | 'resign'
  | 'env'
interface ShownOverlay {
  step: OverlayStepId
  seq: number
  phase: NoticePhase
}

interface ShownExit {
  seq: number
  phase: NoticePhase
}

interface ShownDeadline {
  title: string
  seconds: number
  seq: number
  phase: NoticePhase
}

type RequestKind =
  | 'install-not-started'
  | 'uninstall-not-started'
  | 'uninstall-refused-running'
  | 'uninstall-steam-error'
  | 'uninstall-check-failed'
  | 'verify-helper-failed'
  | 'uninstall-refused-unverified'
  | 'uninstall-refused-installing'
  | 'uninstall-refused-bottle-contents'
  | 'uninstall-refused-unfinished'
  | 'uninstall-failed'
  | 'uninstall-bottle-left'
  | 'uninstall-bottle-kept'
  | 'adopt-restart-game-running'
  | 'adopt-restart-busy'
  | 'adopt-restart-quit-timeout'
  | 'direct-launch-failed'
  | 'direct-launch-needs-steam'
  | 'direct-launch-exit-steam-took-over'
  | 'stop-not-permitted'
  | 'launch-steam-updating'
  | 'launch-steam-other-account'
  | 'launch-not-started'
  | 'bridge-wait-steam-not-running'
  | 'bridge-wait-steam-not-signed-in'
const REQUEST_KINDS: readonly string[] = [
  'install-not-started',
  'uninstall-not-started',
  'uninstall-refused-running',
  'uninstall-steam-error',
  'uninstall-check-failed',
  'verify-helper-failed',
  'uninstall-refused-unverified',
  'uninstall-refused-installing',
  'uninstall-refused-bottle-contents',
  'uninstall-refused-unfinished',
  'uninstall-failed',
  'uninstall-bottle-left',
  'uninstall-bottle-kept',
  'adopt-restart-game-running',
  'adopt-restart-busy',
  'adopt-restart-quit-timeout',
  'direct-launch-failed',
  'direct-launch-needs-steam',
  'direct-launch-exit-steam-took-over',
  'stop-not-permitted',
  'launch-steam-updating',
  'launch-steam-other-account',
  'launch-not-started',
  'bridge-wait-steam-not-running',
  'bridge-wait-steam-not-signed-in'
]
// debug bridged-launch-steam-signed-out: the bridged Play hold. These two kinds
// are PERSISTENT -- no 8 s auto-hide and no countdown hairline, like
// ReadOnlyStoresNotice (D-15) -- because they stay for as long as the backend
// holds the launch (up to a minute). They leave on the backend's
// `bridge-wait-end` for the same appId, on dismiss, or when another request
// notice replaces them.
const isBridgeWaitKind = (k: RequestKind): boolean =>
  k === 'bridge-wait-steam-not-running' ||
  k === 'bridge-wait-steam-not-signed-in'
interface ShownRequest {
  kind: RequestKind
  appId: string
  title: string
  launchWithoutSteam?: boolean
  /** 90.5 D-12: for the took-over kind, whether GameLib confirmed turning Launch without Steam off */
  turnedOff?: boolean
  /** 90.5 IN-06: the Undo write failed, so the notice now says to turn the setting on by hand */
  undoFailed?: boolean
  code?: number
  /** quick 261230-l5r: the bridge bottle that stayed */
  bottle?: string
  seq: number
  phase: NoticePhase
}
// quick 261230-l5r: a bottle notice is persistent too. It is the only place
// that says the bottle is still there, so it leaves on dismiss or replacement only.
const isBottleKind = (k: RequestKind): boolean =>
  k === 'uninstall-bottle-left' || k === 'uninstall-bottle-kept'
const isPersistentKind = (k: RequestKind): boolean =>
  isBridgeWaitKind(k) || isBottleKind(k)

const AUTO_HIDE_MS = 8000
const TOAST_CLASS = 'steamEngineLaunchNotice'
const TOAST_OVERLAY = `${TOAST_CLASS}--overlay`
const TOAST_PAUSED = `${TOAST_CLASS}--paused`
const TOAST_WAITING = `${TOAST_CLASS}--waiting`

const REASON_ICON: Record<Reason, IconDefinition> = {
  'cx-expired': faClock,
  'cx-broken': faWrench,
  'cx-missing': faMagnifyingGlass
}

// Mirrors the backend's OVERLAY_STEP_TEXT (a test guards drift); the frontend
// must not import backend at runtime.
// i18n-gate-exempt: each entry's `key`/`en` pair is consumed through
// `t(OVERLAY_STEP_KEYS[step].key, OVERLAY_STEP_KEYS[step].en)` in the overlay
// toast below; `en` is the i18n defaultValue, not rendered text.
export const OVERLAY_STEP_KEYS: Record<
  OverlayStepId,
  { key: string; en: string }
> = {
  'steam-dylibs': {
    key: 'steam.overlay.step.steamDylibs',
    en: "Mac Steam's overlay files were not found."
  },
  shim: {
    key: 'steam.overlay.step.shim',
    en: "GameLib's overlay helper is missing from this build."
  },
  'crossover-detect': {
    key: 'steam.overlay.step.crossoverDetect',
    en: 'CrossOver could not be found.'
  },
  clone: {
    key: 'steam.overlay.step.clone',
    en: 'The overlay copy of CrossOver could not be prepared.'
  },
  resign: {
    key: 'steam.overlay.step.resign',
    en: 'The overlay copy of CrossOver could not be signed.'
  },
  env: {
    key: 'steam.overlay.step.env',
    en: 'An overlay path contains a character GameLib cannot pass to the game.'
  }
}

const isOverlayStep = (s: unknown): s is OverlayStepId =>
  typeof s === 'string' &&
  Object.prototype.hasOwnProperty.call(OVERLAY_STEP_KEYS, s)

const gameLibInFront = (): boolean =>
  document.visibilityState === 'visible' && document.hasFocus()

const isReason = (r: unknown): r is Reason =>
  r === 'cx-missing' || r === 'cx-expired' || r === 'cx-broken'

// D-06 and 59-UAT G6: a launch that drops to the built-in engine is announced
// inside the app, so it does not depend on a system notification (which
// `tauri dev` never delivers and a packaged build may have turned off).
// Non-blocking and dismissible, like every notice in the stack. It reads only the
// engine state store, fed by the backend's engineStateChanged push;
// `launchNotice` is non-null only in the push from recordLaunchDecision, so a
// page re-fetch (launchNotice null) never re-shows it. T-59-72: only the
// three closed reason values map to catalogue strings.
// Quick 261105-ast: a third stream shows the overlay early-exit notice
// (exitNotice), which used to be a modal dialog. Same rules: once per seq,
// frozen until GameLib is in front, catalogue strings only (T-ast-01).
// Quick 261106-pvk: a fourth stream shows "Steam never started your install /
// uninstall" (SteamRequestNotice store, fed by the steamRequestNotice push),
// which used to be a system notification that could land on another monitor.
// Same rules: once per seq, frozen until GameLib is in front, catalogue
// strings chosen by the closed `kind` only (T-pvk-01). Quick 261120-8hb's
// launch-without-Steam failure and needs-Steam notices ride this request stream.
// So does the bridged Play's persistent "Waiting for Steam" notice (debug
// bridged-launch-steam-signed-out): it has no countdown and is retracted by the
// backend's `bridge-wait-end` push.
// 61-27 (WR-02): a fifth stream shows the launch-deadline notice ("couldn't
// confirm the game started"), which used to raise the main window with a modal
// over a running game. Same rules: once per seq, frozen until GameLib is in
// front, catalogue strings only, the title rendered as React text.
// Sketch 006 variant A. Every exit goes through a leaving phase so the store
// embed stays suppressed until the notice is actually removed (L3).
export default function SteamEngineLaunchNotice() {
  const { t } = useTranslation('gamelib')
  const byGame = useEngineState((s) => s.byGame)
  const lastSeq = useRef(0)
  const lastOverlaySeq = useRef(0)
  const lastExitSeq = useRef(0)
  const lastDeadlineSeq = useRef(0)
  const latestRequest = useSteamRequestNotice((s) => s.latest)
  const lastRequestSeq = useRef(0)
  const [shownRequest, setShownRequest] = useState<ShownRequest | null>(null)
  const [hoveredRequest, setHoveredRequest] = useState(false)
  const [waitingRequest, setWaitingRequest] = useState(false)
  const remainingRequest = useRef(AUTO_HIDE_MS)
  const pendingRequest = useRef<ShownRequest | null>(null)
  const shownRequestRef = useRef<ShownRequest | null>(null)
  shownRequestRef.current = shownRequest
  const [shown, setShown] = useState<Shown | null>(null)
  const [shownOverlay, setShownOverlay] = useState<ShownOverlay | null>(null)
  const [shownExit, setShownExit] = useState<ShownExit | null>(null)
  const [hoveredExit, setHoveredExit] = useState(false)
  const [waitingExit, setWaitingExit] = useState(false)
  const remainingExit = useRef(AUTO_HIDE_MS)
  const pendingExit = useRef<ShownExit | null>(null)
  const shownExitRef = useRef<ShownExit | null>(null)
  shownExitRef.current = shownExit
  const [shownDeadline, setShownDeadline] = useState<ShownDeadline | null>(null)
  const [hoveredDeadline, setHoveredDeadline] = useState(false)
  const [waitingDeadline, setWaitingDeadline] = useState(false)
  const remainingDeadline = useRef(AUTO_HIDE_MS)
  const pendingDeadline = useRef<ShownDeadline | null>(null)
  const shownDeadlineRef = useRef<ShownDeadline | null>(null)
  shownDeadlineRef.current = shownDeadline
  const [hovered, setHovered] = useState(false)
  const [hoveredOverlay, setHoveredOverlay] = useState(false)
  const [waiting, setWaiting] = useState(false)
  const remaining = useRef(AUTO_HIDE_MS)
  const remainingOverlay = useRef(AUTO_HIDE_MS)
  const pending = useRef<Shown | null>(null)
  const pendingOverlay = useRef<ShownOverlay | null>(null)
  const shownRef = useRef<Shown | null>(null)
  const shownOverlayRef = useRef<ShownOverlay | null>(null)
  shownRef.current = shown
  shownOverlayRef.current = shownOverlay

  // Removal: promote a replacement that arrived mid-exit, else clear.
  const finish = () => {
    const p = pending.current
    pending.current = null
    if (p) {
      remaining.current = AUTO_HIDE_MS
      setHovered(false)
      setShown({ ...p, phase: 'in' })
    } else {
      setShown(null)
    }
  }
  const finishOverlay = () => {
    const p = pendingOverlay.current
    pendingOverlay.current = null
    if (p) {
      remainingOverlay.current = AUTO_HIDE_MS
      setHoveredOverlay(false)
      setWaiting(!gameLibInFront())
      setShownOverlay({ ...p, phase: 'in' })
    } else {
      setShownOverlay(null)
    }
  }

  const finishExit = () => {
    const p = pendingExit.current
    pendingExit.current = null
    if (p) {
      remainingExit.current = AUTO_HIDE_MS
      setHoveredExit(false)
      setWaitingExit(!gameLibInFront())
      setShownExit({ ...p, phase: 'in' })
    } else {
      setShownExit(null)
    }
  }

  const finishDeadline = () => {
    const p = pendingDeadline.current
    pendingDeadline.current = null
    if (p) {
      remainingDeadline.current = AUTO_HIDE_MS
      setHoveredDeadline(false)
      setWaitingDeadline(!gameLibInFront())
      setShownDeadline({ ...p, phase: 'in' })
    } else {
      setShownDeadline(null)
    }
  }

  const finishRequest = () => {
    const p = pendingRequest.current
    pendingRequest.current = null
    if (p) {
      remainingRequest.current = AUTO_HIDE_MS
      setHoveredRequest(false)
      setWaitingRequest(!gameLibInFront())
      setShownRequest({ ...p, phase: 'in' })
    } else {
      setShownRequest(null)
    }
  }

  useEffect(() => {
    let newest: Shown | null = null
    for (const state of Object.values(byGame)) {
      const n = state.launchNotice
      if (!n || !isReason(n.reason) || typeof n.seq !== 'number') continue
      if (n.seq > lastSeq.current && (!newest || n.seq > newest.seq)) {
        newest = { reason: n.reason, seq: n.seq, phase: 'in' }
      }
    }
    if (!newest) return
    lastSeq.current = newest.seq
    const cur = shownRef.current
    if (!cur) {
      remaining.current = AUTO_HIDE_MS
      setHovered(false)
      setShown(newest)
    } else {
      pending.current = newest
      if (cur.phase === 'in') setShown({ ...cur, phase: 'leaving' })
    }
  }, [byGame])

  // Phase 60 G4: overlay failures. A separate seq stream, same push.
  useEffect(() => {
    let newest: ShownOverlay | null = null
    for (const state of Object.values(byGame)) {
      const n = state.overlayNotice
      if (!n || !isOverlayStep(n.step) || typeof n.seq !== 'number') continue
      if (n.seq > lastOverlaySeq.current && (!newest || n.seq > newest.seq)) {
        newest = { step: n.step, seq: n.seq, phase: 'in' }
      }
    }
    if (!newest) return
    lastOverlaySeq.current = newest.seq
    const cur = shownOverlayRef.current
    if (!cur) {
      remainingOverlay.current = AUTO_HIDE_MS
      setHoveredOverlay(false)
      setWaiting(!gameLibInFront())
      setShownOverlay(newest)
    } else {
      pendingOverlay.current = newest
      if (cur.phase === 'in') setShownOverlay({ ...cur, phase: 'leaving' })
    }
  }, [byGame])

  // Quick 261105-ast: overlay early exit. A third seq stream, same push.
  useEffect(() => {
    let newest: ShownExit | null = null
    for (const state of Object.values(byGame)) {
      const n = state.exitNotice
      if (!n || typeof n.seq !== 'number') continue
      if (n.seq > lastExitSeq.current && (!newest || n.seq > newest.seq)) {
        newest = { seq: n.seq, phase: 'in' }
      }
    }
    if (!newest) return
    lastExitSeq.current = newest.seq
    const cur = shownExitRef.current
    if (!cur) {
      remainingExit.current = AUTO_HIDE_MS
      setHoveredExit(false)
      setWaitingExit(!gameLibInFront())
      setShownExit(newest)
    } else {
      pendingExit.current = newest
      if (cur.phase === 'in') setShownExit({ ...cur, phase: 'leaving' })
    }
  }, [byGame])

  // 61-27 (WR-02): launch deadline. A fifth seq stream, same push.
  useEffect(() => {
    let newest: ShownDeadline | null = null
    for (const state of Object.values(byGame)) {
      const n = state.deadlineNotice
      if (
        !n ||
        typeof n.seq !== 'number' ||
        typeof n.title !== 'string' ||
        typeof n.seconds !== 'number'
      ) {
        continue
      }
      if (n.seq > lastDeadlineSeq.current && (!newest || n.seq > newest.seq)) {
        newest = { title: n.title, seconds: n.seconds, seq: n.seq, phase: 'in' }
      }
    }
    if (!newest) return
    lastDeadlineSeq.current = newest.seq
    const cur = shownDeadlineRef.current
    if (!cur) {
      remainingDeadline.current = AUTO_HIDE_MS
      setHoveredDeadline(false)
      setWaitingDeadline(!gameLibInFront())
      setShownDeadline(newest)
    } else {
      pendingDeadline.current = newest
      if (cur.phase === 'in') setShownDeadline({ ...cur, phase: 'leaving' })
    }
  }, [byGame])

  // Quick 261106-pvk: Steam never picked up a delegated request. A fourth seq
  // stream, fed by its own push rather than the engine state. Also carries
  // quick 261107-td5's uninstall refusals (running / Steam error / check failed) and
  // quick 261108-anw's failed-delete notice.
  useEffect(() => {
    const n = latestRequest
    if (!n || typeof n.seq !== 'number' || n.seq <= lastRequestSeq.current) {
      return
    }
    if (n.kind === 'bridge-wait-end') {
      // The retraction shows nothing. It ends the wait notice for the same game,
      // whether on screen or queued behind a leaving one; anything else stays.
      lastRequestSeq.current = n.seq
      const queued = pendingRequest.current
      if (queued && isBridgeWaitKind(queued.kind) && queued.appId === n.appId) {
        pendingRequest.current = null
      }
      const cur = shownRequestRef.current
      if (
        cur &&
        isBridgeWaitKind(cur.kind) &&
        cur.appId === n.appId &&
        cur.phase === 'in'
      ) {
        setShownRequest({ ...cur, phase: 'leaving' })
      }
      return
    }
    if (!REQUEST_KINDS.includes(n.kind)) return
    lastRequestSeq.current = n.seq
    const next: ShownRequest = {
      kind: n.kind,
      appId: n.appId,
      title: typeof n.title === 'string' ? n.title : '',
      ...(n.launchWithoutSteam === true ? { launchWithoutSteam: true } : {}),
      ...(typeof n.code === 'number' ? { code: n.code } : {}),
      ...(typeof n.bottle === 'string' ? { bottle: n.bottle } : {}),
      ...(n.kind === 'direct-launch-exit-steam-took-over'
        ? { turnedOff: n.turnedOff === true }
        : {}),
      seq: n.seq,
      phase: 'in'
    }
    const cur = shownRequestRef.current
    if (!cur) {
      remainingRequest.current = AUTO_HIDE_MS
      setHoveredRequest(false)
      setWaitingRequest(!gameLibInFront())
      setShownRequest(next)
    } else {
      pendingRequest.current = next
      if (cur.phase === 'in') setShownRequest({ ...cur, phase: 'leaving' })
    }
  }, [latestRequest])

  // The user is usually in Steam when this fires: freeze the countdown until
  // GameLib is visible and focused so they still see it on return.
  useEffect(() => {
    if (!shownRequest || !waitingRequest) return
    const check = () => {
      if (gameLibInFront()) setWaitingRequest(false)
    }
    window.addEventListener('focus', check)
    document.addEventListener('visibilitychange', check)
    check()
    return () => {
      window.removeEventListener('focus', check)
      document.removeEventListener('visibilitychange', check)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed on seq/phase like the sibling streams
  }, [shownRequest?.seq, waitingRequest])

  // The exit notice no longer raises the window, so GameLib may still be
  // behind: freeze the countdown until it is visible and focused.
  useEffect(() => {
    if (!shownExit || !waitingExit) return
    const check = () => {
      if (gameLibInFront()) setWaitingExit(false)
    }
    window.addEventListener('focus', check)
    document.addEventListener('visibilitychange', check)
    check()
    return () => {
      window.removeEventListener('focus', check)
      document.removeEventListener('visibilitychange', check)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed on seq/phase like the sibling streams
  }, [shownExit?.seq, waitingExit])

  // The deadline notice never raises the window: freeze until GameLib is in front.
  useEffect(() => {
    if (!shownDeadline || !waitingDeadline) return
    const check = () => {
      if (gameLibInFront()) setWaitingDeadline(false)
    }
    window.addEventListener('focus', check)
    document.addEventListener('visibilitychange', check)
    check()
    return () => {
      window.removeEventListener('focus', check)
      document.removeEventListener('visibilitychange', check)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed on seq/phase like the sibling streams
  }, [shownDeadline?.seq, waitingDeadline])

  // The overlay notice fires as the game comes to the front, so its countdown
  // starts only once GameLib is visible and focused. One-way latch per notice.
  useEffect(() => {
    if (!shownOverlay || !waiting) return
    const check = () => {
      if (gameLibInFront()) setWaiting(false)
    }
    window.addEventListener('focus', check)
    document.addEventListener('visibilitychange', check)
    check()
    return () => {
      window.removeEventListener('focus', check)
      document.removeEventListener('visibilitychange', check)
    }
  }, [shownOverlay?.seq, waiting])

  // Pausable auto-hide: the single source of truth for the countdown. The CSS
  // bar is display-only and paused from the same state through modifiers.
  const engineSeq = shown?.seq
  const enginePhase = shown?.phase
  useEffect(() => {
    if (!shown || shown.phase !== 'in' || hovered) return
    const startedAt = Date.now()
    const id = setTimeout(
      () => setShown({ ...shown, phase: 'leaving' }),
      remaining.current
    )
    return () => {
      clearTimeout(id)
      remaining.current = Math.max(
        0,
        remaining.current - (Date.now() - startedAt)
      )
    }
  }, [engineSeq, enginePhase, hovered])

  const overlaySeq = shownOverlay?.seq
  const overlayPhase = shownOverlay?.phase
  useEffect(() => {
    if (!shownOverlay || shownOverlay.phase !== 'in') return
    if (hoveredOverlay || waiting) return
    const startedAt = Date.now()
    const id = setTimeout(
      () => setShownOverlay({ ...shownOverlay, phase: 'leaving' }),
      remainingOverlay.current
    )
    return () => {
      clearTimeout(id)
      remainingOverlay.current = Math.max(
        0,
        remainingOverlay.current - (Date.now() - startedAt)
      )
    }
  }, [overlaySeq, overlayPhase, hoveredOverlay, waiting])

  const exitSeq = shownExit?.seq
  const exitPhase = shownExit?.phase
  useEffect(() => {
    if (!shownExit || shownExit.phase !== 'in') return
    if (hoveredExit || waitingExit) return
    const startedAt = Date.now()
    const id = setTimeout(
      () => setShownExit({ ...shownExit, phase: 'leaving' }),
      remainingExit.current
    )
    return () => {
      clearTimeout(id)
      remainingExit.current = Math.max(
        0,
        remainingExit.current - (Date.now() - startedAt)
      )
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed on seq/phase like the sibling streams
  }, [exitSeq, exitPhase, hoveredExit, waitingExit])

  const deadlineSeq = shownDeadline?.seq
  const deadlinePhase = shownDeadline?.phase
  useEffect(() => {
    if (!shownDeadline || shownDeadline.phase !== 'in') return
    if (hoveredDeadline || waitingDeadline) return
    const startedAt = Date.now()
    const id = setTimeout(
      () => setShownDeadline({ ...shownDeadline, phase: 'leaving' }),
      remainingDeadline.current
    )
    return () => {
      clearTimeout(id)
      remainingDeadline.current = Math.max(
        0,
        remainingDeadline.current - (Date.now() - startedAt)
      )
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed on seq/phase like the sibling streams
  }, [deadlineSeq, deadlinePhase, hoveredDeadline, waitingDeadline])

  const requestSeq = shownRequest?.seq
  const requestPhase = shownRequest?.phase
  useEffect(() => {
    if (!shownRequest || shownRequest.phase !== 'in') return
    if (isPersistentKind(shownRequest.kind)) return
    if (hoveredRequest || waitingRequest) return
    const startedAt = Date.now()
    const id = setTimeout(
      () => setShownRequest({ ...shownRequest, phase: 'leaving' }),
      remainingRequest.current
    )
    return () => {
      clearTimeout(id)
      remainingRequest.current = Math.max(
        0,
        remainingRequest.current - (Date.now() - startedAt)
      )
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed on seq/phase like the sibling streams
  }, [requestSeq, requestPhase, hoveredRequest, waitingRequest])

  // Phase fallbacks (T-vvz-02): never get stuck if animationend is lost.
  useNoticePhaseFallback(
    shown?.phase ?? null,
    engineSeq,
    () => shown && setShown({ ...shown, phase: 'collapsing' }),
    finish
  )
  useNoticePhaseFallback(
    shownOverlay?.phase ?? null,
    overlaySeq,
    () =>
      shownOverlay && setShownOverlay({ ...shownOverlay, phase: 'collapsing' }),
    finishOverlay
  )
  useNoticePhaseFallback(
    shownExit?.phase ?? null,
    exitSeq,
    () => shownExit && setShownExit({ ...shownExit, phase: 'collapsing' }),
    finishExit
  )
  useNoticePhaseFallback(
    shownDeadline?.phase ?? null,
    deadlineSeq,
    () =>
      shownDeadline &&
      setShownDeadline({ ...shownDeadline, phase: 'collapsing' }),
    finishDeadline
  )
  useNoticePhaseFallback(
    shownRequest?.phase ?? null,
    requestSeq,
    () =>
      shownRequest && setShownRequest({ ...shownRequest, phase: 'collapsing' }),
    finishRequest
  )

  // The native store embed would cover the notice, as for every notice in the stack.
  useSuppressStoreEmbedWhile(
    shown !== null ||
      shownOverlay !== null ||
      shownExit !== null ||
      shownDeadline !== null ||
      shownRequest !== null
  )

  if (!shown && !shownOverlay && !shownExit && !shownDeadline && !shownRequest)
    return null

  // A plain (non-hook) helper: one slot + toast.
  const renderSlot = (o: {
    slotKey: string
    seq: number
    phase: NoticePhase
    overlay: boolean
    paused: boolean
    waiting: boolean
    /** No auto-hide, so no countdown hairline. */
    persistent?: boolean
    icon: IconDefinition
    title: string
    body: string
    /** An optional button before dismiss, in the shared notice-stack action style. */
    action?: { label: string; onClick: () => void }
    setHover: (v: boolean) => void
    beginLeave: () => void
    toCollapsing: () => void
    remove: () => void
  }) => {
    const toastClassName = [
      TOAST_CLASS,
      o.overlay ? TOAST_OVERLAY : '',
      o.paused ? TOAST_PAUSED : '',
      o.waiting ? TOAST_WAITING : ''
    ]
      .filter(Boolean)
      .join(' ')
    return renderNoticeSlot({
      slotKey: o.slotKey,
      toastKey: o.seq,
      phase: o.phase,
      toastClassName,
      onMouseEnter: () => o.setHover(true),
      onMouseLeave: () => o.setHover(false),
      toCollapsing: o.toCollapsing,
      remove: o.remove,
      children: (
        <>
          <FontAwesomeIcon
            icon={o.icon}
            className="noticeStackIcon steamEngineLaunchNoticeIcon"
          />
          <span className="noticeStackText steamEngineLaunchNoticeText">
            <span className="noticeStackTitle steamEngineLaunchNoticeTitle">
              {o.title}
            </span>{' '}
            <span className="noticeStackBody steamEngineLaunchNoticeBody">
              {o.body}
            </span>
          </span>
          {o.action && (
            <button
              className="noticeStackAction steamEngineLaunchNoticeAction"
              onClick={() => {
                if (o.phase === 'in') o.action?.onClick()
              }}
            >
              {o.action.label}
            </button>
          )}
          <button
            className="noticeStackDismiss steamEngineLaunchNoticeDismiss"
            aria-label={t('steam.engine.notice.dismiss', 'Dismiss')}
            onClick={() => {
              if (o.phase === 'in') o.beginLeave()
            }}
          >
            <FontAwesomeIcon icon={faXmark} />
          </button>
          {!o.persistent && (
            <span
              className="steamEngineLaunchNoticeBar"
              aria-hidden="true"
              style={{ animationDuration: `${AUTO_HIDE_MS}ms` }}
            />
          )}
        </>
      )
    })
  }

  const requestGame = shownRequest
    ? shownRequest.title || t('steam.requestNotice.fallbackTitle', 'Steam')
    : ''
  const requestBody = (req: ShownRequest, game: string): string => {
    switch (req.kind) {
      case 'install-not-started':
        return t(
          'steam.install.notStarted',
          "Steam didn't start the install. Make sure Steam is signed in, then try again."
        )
      case 'uninstall-not-started':
        return t(
          'steam.uninstall.notStarted',
          "Steam didn't uninstall {{game}}. If you cancelled, nothing was changed. Otherwise, make sure Steam is signed in, then try again.",
          { game }
        )
      case 'uninstall-refused-running':
        return t(
          'steam.uninstall.gameRunning',
          '{{game}} is running. Quit it, then uninstall again.',
          { game }
        )
      case 'uninstall-steam-error':
        return t(
          'steam.uninstall.steamError',
          "Steam couldn't uninstall {{game}} (error {{code}}).",
          { game, code: req.code }
        )
      case 'uninstall-check-failed':
        return t(
          'steam.uninstall.checkFailed',
          "Couldn't check whether {{game}} is running, so it was not uninstalled. Try again.",
          { game }
        )
      case 'uninstall-refused-installing':
        return t(
          'steam.uninstall.refusedInstalling',
          'Another operation is running for {{game}}, so it was not uninstalled. Try again when that finishes.',
          { game }
        )
      case 'uninstall-refused-bottle-contents':
        return t(
          'steam.uninstall.refusedBottleContents',
          "The Steam bridge install of {{game}} was not removed. GameLib found something new in its bottle, or couldn't check all of it. Uninstall again to see what it found.",
          { game }
        )
      case 'uninstall-refused-unfinished':
        return t(
          'steam.uninstall.refusedUnfinished',
          '{{game}} has an unfinished download or update, so it was not uninstalled. Finish it first, then uninstall again.',
          { game }
        )
      case 'uninstall-refused-unverified':
        return t(
          'steam.uninstall.refusedUnverified',
          "GameLib couldn't confirm {{game}}'s install folder is safe to remove, so nothing was deleted.",
          { game }
        )
      case 'verify-helper-failed':
        return t(
          'steam.verify.helperFailed',
          "GameLib's Steam helper failed while verifying {{game}}, so Steam was asked to verify it instead.",
          { game }
        )
      case 'uninstall-failed':
        return t(
          'steam.uninstall.failed',
          "Couldn't finish uninstalling {{game}}. Some files may remain; try uninstalling again.",
          { game }
        )
      // The path follows as plain text: it is no part of a translation.
      case 'uninstall-bottle-left':
        return [
          t(
            'steam.uninstall.bottleLeft',
            'The bottle {{bottle}} of {{game}} could not be deleted. You can delete it yourself. It is here:',
            { bottle: req.bottle, game }
          ),
          bridgeBottlePath(req.bottle ?? '')
        ].join(' ')
      case 'uninstall-bottle-kept':
        return [
          t(
            'steam.uninstall.bottleKept',
            "GameLib kept the bottle {{bottle}} of {{game}}, because it holds something that was not in the list you confirmed, or GameLib couldn't check all of it. Look inside it here:",
            { bottle: req.bottle, game }
          ),
          bridgeBottlePath(req.bottle ?? '')
        ].join(' ')
      case 'adopt-restart-game-running':
        return t(
          'steam.adoptRestart.gameRunning',
          'Quit the game running in Steam, then try again to finish setting up {{game}}.',
          { game }
        )
      case 'adopt-restart-busy':
        return t(
          'steam.adoptRestart.busy',
          'Steam is busy with a GameLib sign-in. Try again in a moment.'
        )
      case 'adopt-restart-quit-timeout':
        return t(
          'steam.adoptRestart.quitTimeout',
          "Steam didn't quit, so {{game}} couldn't be set up. Quit Steam and try again.",
          { game }
        )
      case 'direct-launch-failed':
        return t(
          'steam.directLaunch.failed',
          'Could not launch {{game}} without Steam.',
          { game }
        )
      case 'direct-launch-needs-steam':
        return t(
          'steam.directLaunch.needsSteam',
          '{{game}} closed right after starting without Steam, so it probably needs the Steam app. If Launch without Steam is on for this game, turn it off in its settings: Run > Launch without Steam.',
          { game }
        )
      case 'direct-launch-exit-steam-took-over':
        // 90.5 D-12 case (a): Steam already started the game; GameLib turned the setting off.
        if (req.undoFailed) {
          return t(
            'steam.directLaunch.tookOver.undoFailed',
            "GameLib couldn't turn Launch without Steam back on for {{game}}. Turn it on in its settings: Run > Launch without Steam.",
            { game }
          )
        }
        return req.turnedOff
          ? t(
              'steam.directLaunch.tookOver.body',
              'Steam started {{game}}, so Launch without Steam is now off for this game.',
              { game }
            )
          : t(
              'steam.directLaunch.tookOver.failed',
              "Steam started {{game}}, but GameLib couldn't turn off Launch without Steam for it. Turn it off in its settings: Run > Launch without Steam.",
              { game }
            )
      case 'stop-not-permitted':
        return t(
          'steam.stop.notPermitted',
          "{{game}} is still running. GameLib isn't allowed to stop it, so quit it from the game itself.",
          { game }
        )
      case 'launch-steam-updating':
        return t(
          'steam.launch.updating',
          'Steam is updating {{game}}. Press Play when the update finishes.',
          { game }
        )
      case 'launch-steam-other-account':
        return t(
          'steam.launch.otherAccount',
          "{{game}} doesn't seem to have started: Steam is signed in to a different account than GameLib. Switch accounts in Steam, then press Play again.",
          { game }
        )
      case 'launch-not-started':
        return t(
          'steam.launch.notStarted',
          "{{game}} doesn't seem to have started. Check Steam for a message, then press Play again.",
          { game }
        )
      case 'bridge-wait-steam-not-running':
        return t(
          'steam.bridge.waiting.notRunning',
          'Starting Steam. The game will launch once Steam has signed in.'
        )
      case 'bridge-wait-steam-not-signed-in':
        return t(
          'steam.bridge.waiting.signingIn',
          'Waiting for Steam to finish signing in. The game will launch once it has.'
        )
    }
  }

  // 90.5 D-12 case (a): the took-over notice's Undo. Starts the leave, then writes the setting on.
  const undoTookOver = () => {
    if (!shownRequest) return
    const appId = shownRequest.appId
    setShownRequest({ ...shownRequest, phase: 'leaving' })
    const logFailure = () => {
      window.api.logError(
        `Undo could not turn Launch without Steam back on for app ${appId}`
      )
      // The notice left on the click, so say what happened (IN-06): the setting is still off. Fixed
      // copy and the title only. It queues behind a notice still leaving, as a newer push does.
      const failed: ShownRequest = {
        kind: 'direct-launch-exit-steam-took-over',
        appId,
        title: shownRequest.title,
        turnedOff: false,
        undoFailed: true,
        seq: shownRequest.seq,
        phase: 'in'
      }
      if (shownRequestRef.current) {
        pendingRequest.current = failed
      } else {
        remainingRequest.current = AUTO_HIDE_MS
        setHoveredRequest(false)
        setWaitingRequest(!gameLibInFront())
        setShownRequest(failed)
      }
    }
    const undo = liveLaunchWithoutSteamSetting.set(shownRequest.appId, true)
    undo
      .then((ok) => {
        if (!ok) logFailure()
      })
      .catch(logFailure)
  }

  const requestNode = shownRequest
    ? renderSlot({
        slotKey: 'request',
        seq: shownRequest.seq,
        phase: shownRequest.phase,
        overlay: false,
        paused: hoveredRequest,
        waiting: waitingRequest,
        persistent: isPersistentKind(shownRequest.kind),
        icon:
          isBridgeWaitKind(shownRequest.kind) ||
          shownRequest.kind === 'launch-steam-updating'
            ? faHourglassHalf
            : shownRequest.kind.startsWith('direct-launch-') ||
                shownRequest.kind === 'launch-not-started' ||
                isBottleKind(shownRequest.kind)
              ? faTriangleExclamation
              : faRightToBracket,
        title: isBridgeWaitKind(shownRequest.kind)
          ? t('steam.bridge.waiting.title', 'Waiting for Steam')
          : requestGame,
        body: requestBody(shownRequest, requestGame),
        // Phase 81 D-05: the backend's direct-launch verdict decided whether the button shows;
        // the click re-derives it, so a stale flag can never launch an ineligible game.
        ...(shownRequest.kind.startsWith('adopt-restart-') &&
        shownRequest.launchWithoutSteam
          ? {
              action: {
                label: t(
                  'steam.adoptRestart.launchWithoutSteam',
                  'Launch without Steam'
                ),
                onClick: () => {
                  void window.api.steamLaunchWithoutSteamOnce(
                    shownRequest.appId
                  )
                  setShownRequest({ ...shownRequest, phase: 'leaving' })
                }
              }
            }
          : {}),
        // 90.5 D-12 case (a), T-90.5-45: Undo writes Launch without Steam back on for the
        // notice's own game, on a click only. A failed Undo leaves the setting off (the game
        // runs through Steam) and logs the app id alone: no title, no error text.
        ...(shownRequest.kind === 'direct-launch-exit-steam-took-over' &&
        shownRequest.turnedOff
          ? {
              action: {
                label: t('steam.directLaunch.tookOver.undo', 'Undo'),
                onClick: undoTookOver
              }
            }
          : {}),
        setHover: setHoveredRequest,
        beginLeave: () =>
          setShownRequest({ ...shownRequest, phase: 'leaving' }),
        toCollapsing: () =>
          setShownRequest({ ...shownRequest, phase: 'collapsing' }),
        remove: finishRequest
      })
    : null

  const exitNode = shownExit
    ? renderSlot({
        slotKey: 'exit',
        seq: shownExit.seq,
        phase: shownExit.phase,
        overlay: true,
        paused: hoveredExit,
        waiting: waitingExit,
        icon: faTriangleExclamation,
        title: t('steam.overlay.exit.title', 'Game closed soon after starting'),
        body: t(
          'steam.overlay.exit.body',
          "The game exited within 30 seconds with the Steam overlay on. If this is a crash and keeps happening, try turning the overlay off in this game's settings: Run > Steam overlay."
        ),
        setHover: setHoveredExit,
        beginLeave: () => setShownExit({ ...shownExit, phase: 'leaving' }),
        toCollapsing: () => setShownExit({ ...shownExit, phase: 'collapsing' }),
        remove: finishExit
      })
    : null

  const deadlineNode = shownDeadline
    ? renderSlot({
        slotKey: 'deadline',
        seq: shownDeadline.seq,
        phase: shownDeadline.phase,
        overlay: false,
        paused: hoveredDeadline,
        waiting: waitingDeadline,
        icon: faTriangleExclamation,
        title: t(
          'steam.engine.notDetected.title',
          "Couldn't confirm the game started"
        ),
        body: t(
          'steam.engine.notDetected.body',
          "GameLib couldn't confirm that {{title}} started within {{seconds}} seconds. It has not been stopped. If it is stuck, stop it from its game page and check the launch log (Settings > Logs).",
          { title: shownDeadline.title, seconds: shownDeadline.seconds }
        ),
        setHover: setHoveredDeadline,
        beginLeave: () =>
          setShownDeadline({ ...shownDeadline, phase: 'leaving' }),
        toCollapsing: () =>
          setShownDeadline({ ...shownDeadline, phase: 'collapsing' }),
        remove: finishDeadline
      })
    : null

  const overlayNode = shownOverlay
    ? renderSlot({
        slotKey: 'overlay',
        seq: shownOverlay.seq,
        phase: shownOverlay.phase,
        overlay: true,
        paused: hoveredOverlay,
        waiting,
        icon: faEyeSlash,
        title: t('steam.overlay.toast.title', 'Steam overlay unavailable'),
        body: t(
          'steam.overlay.toast.body',
          '{{step}} The game is launching without the Steam overlay.',
          {
            step: t(
              OVERLAY_STEP_KEYS[shownOverlay.step].key,
              OVERLAY_STEP_KEYS[shownOverlay.step].en
            )
          }
        ),
        setHover: setHoveredOverlay,
        beginLeave: () =>
          setShownOverlay({ ...shownOverlay, phase: 'leaving' }),
        toCollapsing: () =>
          setShownOverlay({ ...shownOverlay, phase: 'collapsing' }),
        remove: finishOverlay
      })
    : null

  let engineNode = null
  if (shown) {
    const title =
      shown.reason === 'cx-expired'
        ? t('steam.engine.toast.title.cxExpired', 'CrossOver trial expired')
        : shown.reason === 'cx-broken'
          ? t('steam.engine.toast.title.cxBroken', "CrossOver isn't working")
          : t('steam.engine.toast.title.cxMissing', 'CrossOver not found')
    engineNode = renderSlot({
      slotKey: 'engine',
      seq: shown.seq,
      phase: shown.phase,
      overlay: false,
      paused: hovered,
      waiting: false,
      icon: REASON_ICON[shown.reason],
      title,
      body: t(
        'steam.engine.toast.body',
        'Using the built-in engine for this launch.'
      ),
      setHover: setHovered,
      beginLeave: () => setShown({ ...shown, phase: 'leaving' }),
      toCollapsing: () => setShown({ ...shown, phase: 'collapsing' }),
      remove: finish
    })
  }

  // The slots go straight into NoticeStack's region (no wrapper node).
  return (
    <>
      {requestNode}
      {exitNode}
      {deadlineNode}
      {overlayNode}
      {engineNode}
    </>
  )
}
