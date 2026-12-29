import { useContext, useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { GameInfo } from 'common/types'
import type { SteamOptInDlcEntry, SteamOptInDlcInfo } from 'common/types/steam'
import { size, updateGame } from 'frontend/helpers'
import GameContext from '../../../GameContext'
import type {
  InstallActionGate,
  InstallActionId
} from '../../actions/installActionGates'
import { reportRowActionFailure } from '../../actions/rowAction'
import { gateReasonText } from './gateReasonText'
import { SwitchRow } from './SwitchRow'

interface Props {
  gameInfo: GameInfo
  gates: Record<InstallActionId, InstallActionGate>
}

/** How long a queued change may show no busy status before it is checked anyway. */
const UNSEEN_CHANGE_MS = 10_000

/** The one change in flight: which DLC, the state it should reach, and how far it has got. */
interface Pending {
  appId: string
  want: boolean
  seenBusy: boolean
  /** Set once the update is queued. */
  dispatched: boolean
  /** Which dispatch this is, so that a late answer to an earlier one leaves it alone. */
  token: object
}

/** A change its row still reports: not checked (`unconfirmed`), or known not to have been made. */
interface Failure {
  want: boolean
  unconfirmed: boolean
}

type Failures = ReadonlyMap<string, Failure>

/**
 * Judges every open change against one read, `changed` included: those the answer shows are
 * dropped, every other one is now a known failure.
 */
function notReached(
  failures: Failures,
  changed: { appId: string; want: boolean },
  answer: SteamOptInDlcInfo
): Failures {
  const wanted = new Map(
    [...failures].map(([appId, failure]) => [appId, failure.want])
  )
  wanted.set(changed.appId, changed.want)
  const left = new Map<string, Failure>()
  for (const [appId, want] of wanted) {
    const row = answer.entries.find((e) => e.appId === appId)
    if (row?.installed !== want) {
      left.set(appId, { want, unconfirmed: false })
    }
  }
  return left
}

/**
 * Quick 261122-rgi (D-01, D-02, D-03): the "Optional content" group of the Install tab, one switch
 * row per owned opt-in Steam DLC (a DLC whose depots carry `config.optionaldlc`).
 *
 * Switching a row on queues an update that downloads that DLC's depots into the existing install;
 * switching it off queues an update that deletes them (D-02). The switch shows the backend's
 * `installed` answer alone (D-03: installed depots are the record, there is no store or setting),
 * so it flips only once the game is idle again and a re-read agrees. Only a bridge install is
 * changed by GameLib (Phase 74: the delta updater is for bridge games); on a Steam-registered or
 * bottled-Steam copy the rows are read-only with a reason pointing at Steam (D-04). A row whose
 * ownership is unknown is still offered (D-05): the depot ownership gate refuses an unowned DLC
 * and the re-read then shows the failure inline.
 *
 * A change queues an update that writes the install folder, so a switch and its Retry wait for
 * whatever else has the install, a running game included, and give that reason (D-11).
 *
 * A re-read that answers nothing leaves the last answer on screen and marks that DLC unconfirmed:
 * its row says so, its Retry only reads again, and until a read answers its wanted state goes into
 * every update. The last answer is stale for it, and an update deletes whatever it is not sent.
 * A change that was queued but never showed a busy status is re-read after `UNSEEN_CHANGE_MS`.
 *
 * Not on `useRowAction`: its busy state ends with the call, and here the call only queues the
 * update.
 *
 * The group renders only when a row applies. The raw error reaches the log only.
 */
const OptInDlcRows = ({ gameInfo, gates }: Props) => {
  const { t } = useTranslation('gamelib')
  const { app_name: appName, runner } = gameInfo
  const gate = gates.optInDlc
  const { is } = useContext(GameContext)
  const gameBusy = Boolean(is.updating || is.queued || is.installing)

  const [info, setInfo] = useState<SteamOptInDlcInfo | null>(null)
  const [pending, setPending] = useState<Pending | null>(null)
  const [failed, setFailed] = useState<Failures>(new Map())

  const applies = gates.optInDlc.show

  useEffect(() => {
    setInfo(null)
    setPending(null)
    setFailed(new Map())
    if (!applies) return
    let cancelled = false
    window.api
      .getSteamOptInDlc(appName)
      .then((answer) => {
        if (!cancelled) setInfo(answer)
      })
      .catch((error: unknown) => {
        reportRowActionFailure({
          action: 'getSteamOptInDlc',
          appName,
          error
        })
      })
    return () => {
      cancelled = true
    }
  }, [appName, applies])

  // The change is done when the game has been seen busy and is idle again: re-read, and report
  // every change the answer does not show.
  useEffect(() => {
    if (!pending) return
    if (gameBusy && !pending.seenBusy) {
      setPending((p) => p && { ...p, seenBusy: true })
      return
    }
    if (gameBusy || !pending.seenBusy) return
    const { appId, want } = pending
    let cancelled = false
    const couldNotCheck = (error: unknown) => {
      setFailed((f) => new Map(f).set(appId, { want, unconfirmed: true }))
      setPending(null)
      reportRowActionFailure({ action: 'getSteamOptInDlc', appName, error })
    }
    window.api
      .getSteamOptInDlc(appName)
      .then((answer) => {
        if (cancelled) return
        if (!answer) {
          couldNotCheck(new Error(`no answer while checking DLC ${appId}`))
          return
        }
        const left = notReached(failed, { appId, want }, answer)
        setInfo(answer)
        setFailed(left)
        setPending(null)
        for (const [id, failure] of left) {
          // A failure already known was logged when it became one.
          if (id !== appId && !failed.get(id)?.unconfirmed) continue
          reportRowActionFailure({
            action: 'changeOptInDlc',
            appName,
            error: new Error(
              `DLC ${id} did not reach installed=${failure.want}`
            )
          })
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) couldNotCheck(error)
      })
    return () => {
      cancelled = true
    }
  }, [pending, gameBusy, appName, failed])

  // A queued change can finish, or be dropped, without a busy status ever being seen here.
  useEffect(() => {
    if (!pending?.dispatched || pending.seenBusy) return
    const timer = setTimeout(
      () => setPending((p) => p && { ...p, seenBusy: true }),
      UNSEEN_CHANGE_MS
    )
    return () => clearTimeout(timer)
  }, [pending])

  if (!applies || !info) return null
  const shown = info.entries.filter((e) => e.owned !== false)
  if (shown.length === 0) return null

  const change = (entry: SteamOptInDlcEntry, want: boolean) => {
    // Defence in depth: the row is inert for a Steam-managed copy or a closed gate, and so is
    // this.
    if (info.manage !== 'gamelib' || gate.disabled) return
    const { appId } = entry
    // The update keeps exactly what it is sent, and `installed` is stale for an unchecked DLC.
    const desired = info.entries
      .filter((e) => {
        if (e.appId === appId) return false
        const open = failed.get(e.appId)
        return open?.unconfirmed ? open.want : e.installed
      })
      .map((e) => e.appId)
    if (want) desired.push(appId)
    // An unchecked DLC stays unchecked if this dispatch is rejected, so only a read drops it.
    setFailed((f) => {
      if (f.get(appId)?.unconfirmed) return f
      const next = new Map(f)
      next.delete(appId)
      return next
    })
    const token = {}
    setPending({ appId, want, seenBusy: false, dispatched: false, token })
    updateGame({
      appName,
      runner,
      gameInfo,
      steamOptInDlc: desired
    })
      .then(() => {
        setPending((p) =>
          p?.token === token && !p.seenBusy ? { ...p, dispatched: true } : p
        )
      })
      .catch((error: unknown) => {
        setPending((p) => (p?.token === token ? null : p))
        setFailed((f) =>
          f.get(appId)?.unconfirmed
            ? f
            : new Map(f).set(appId, { want, unconfirmed: false })
        )
        reportRowActionFailure({
          action: 'changeOptInDlc',
          appName,
          error: new Error(`DLC ${appId} was not queued: ${String(error)}`)
        })
      })
  }

  // Reads again without queuing anything: the change counts as seen, so the effect above reads.
  const recheck = (appId: string, want: boolean) => {
    if (gate.disabled) return
    setPending({
      appId,
      want,
      seenBusy: true,
      dispatched: true,
      token: {}
    })
  }

  const steamManaged = info.manage !== 'gamelib'
  const busyText = t(
    'gamepage.installTab.optInDlc.busy',
    'Wait for the current download or update to finish.'
  )
  // Why a row that is not the one being changed is held. `busyText` covers the gap between a
  // change being sent and its status arriving.
  const heldReason = gate.reason ? gateReasonText(gate.reason, t) : busyText

  return (
    <section className="installGroup">
      <h3 className="installGroup__title">
        {t('gamepage.installTab.optInDlc.title', 'Optional content')}
      </h3>
      <p className="installNote">
        {t(
          'gamepage.installTab.optInDlc.note',
          'Turning one on downloads it. Turning it off removes its files.'
        )}
      </p>
      {shown.map((entry) => {
        const isPending = pending?.appId === entry.appId
        const rowFailed = isPending ? undefined : failed.get(entry.appId)
        const disabled =
          steamManaged || (!isPending && (pending !== null || gate.disabled))
        const disabledReason = steamManaged
          ? t(
              'gamepage.installTab.optInDlc.steamManaged',
              "Steam manages this copy. Turn optional content on or off in Steam: the game's Properties → DLC."
            )
          : heldReason
        return (
          <SwitchRow
            key={entry.appId}
            id={`installTabOptInDlc-${entry.appId}`}
            label={entry.name}
            description={entry.bytes > 0 ? size(entry.bytes) : undefined}
            checked={entry.installed}
            busy={isPending}
            busyLabel={
              pending?.want
                ? t('gamepage.installTab.switch.adding', 'Adding…')
                : t('gamepage.installTab.switch.removing', 'Removing…')
            }
            disabled={disabled}
            disabledReason={disabledReason}
            failure={
              rowFailed
                ? {
                    message: rowFailed.unconfirmed
                      ? t(
                          'gamepage.installTab.optInDlc.unconfirmed',
                          "Couldn't check whether {{name}} changed. Details are in the log.",
                          { name: entry.name }
                        )
                      : t(
                          'gamepage.installTab.optInDlc.failed',
                          "Couldn't change {{name}}. Details are in the log.",
                          { name: entry.name }
                        ),
                    retryLabel: t('gamepage.installTab.retry', 'Retry'),
                    retryDisabled: disabled,
                    retryDisabledReason: disabled ? disabledReason : undefined,
                    onRetry: () =>
                      rowFailed.unconfirmed
                        ? recheck(entry.appId, rowFailed.want)
                        : change(entry, rowFailed.want)
                  }
                : undefined
            }
            onToggle={() => change(entry, !entry.installed)}
          />
        )
      })}
    </section>
  )
}

export default OptInDlcRows
