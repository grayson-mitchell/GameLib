import './index.css'

import { useEffect, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Navigate, useNavigate } from 'react-router-dom'
import { FontAwesomeIcon } from '@fortawesome/react-fontawesome'
import { faSyncAlt } from '@fortawesome/free-solid-svg-icons'
import { MenuItem, SelectChangeEvent } from '@mui/material'
import classNames from 'classnames'

import {
  useEpicAccount,
  useGogAccount,
  useHumbleAccount,
  useSteamAccount
} from 'frontend/state/accountHooks'
import useUiState from 'frontend/state/uiState'
import { useMinimumSpin } from 'frontend/hooks/useMinimumSpin'
import WarningMessage from 'frontend/components/UI/WarningMessage'
import SearchBar from 'frontend/components/UI/SearchBar'
import SelectField from 'frontend/components/UI/SelectField'
import ToggleSwitch from 'frontend/components/UI/ToggleSwitch'
import { useHumbleRefreshFailedNotice } from 'frontend/state/HumbleRefreshFailedNotice'
import {
  humbleLoginPath,
  steamLoginPath,
  gogLoginPath,
  epicLoginPath
} from 'frontend/screens/Login'

import { ClaimAnnotation, HumbleKey } from 'common/types/humble'
import {
  compareWaiting,
  matchesKeySearch,
  isGiftable,
  WAITING_STATES,
  REDEEMABLE_ONLY_STATES
} from 'common/humble/viewFilters'
import { GENERIC_KEY_PLATFORM } from 'common/humble/genericKeyPlatform'
import { getUrgencyTier } from 'common/humble/urgencyBadge'
import {
  getGameLibLoginStore,
  HumbleGameLibLoginStore,
  isKeylessKeyType
} from 'common/humble/keyTypePresentation'
import HumbleKeyRow from './components/HumbleKeyRow'
import HumbleClaimWizard from './components/HumbleClaimWizard'
import { formatSyncAge } from './syncAge'

type SortOption = 'expiring' | 'alphabetical'

// D-43-02: static, well-known deep link to Humble's Choice picks page — same
// static-literal discipline as Spares' old GIFT_URL (D-57/A1, T-13-07): never
// interpolate a per-key value into this string. There is no per-key
// evidenced choice URL to link to instead — `classify.ts` reads
// `rawProduct.choice_url` only as an existence gate when synthesising the
// UNPICKED pseudo-entry, it never persists the value onto `HumbleKey` — so a
// per-order deep link would require a backend/classifier change, out of this
// plan's scope (same category as D-43-05's deferred "Most recent" sort gap).
const HUMBLE_CHOICE_URL = 'https://www.humblebundle.com/subscription/home'

// REQ-43-24 / D-43-11 candidate B: every keyless key_type (`isKeylessKeyType`
// -- `gog_keyless`, `epic_keyless`, `origin_keyless`) has no code to reveal --
// Humble grants each one straight to the linked store account server-side --
// so the claim destination is Humble's own keys page in the Phase 40
// embedded browser, never GameLib's own store connection and never the
// system browser. The embed destination itself was measured live for
// `gog_keyless` only (D-43-11); routing `epic_keyless`/`origin_keyless`
// through the same URL rests on the structural fact recorded in the
// `gog_keyless` direct-redeem note above `KNOWN_GAME_KEY_TYPES` in
// `classify.ts` (all three share the identical no-key-code shape) and on
// `humbleKeysEmbedPath()` targeting Humble's own platform-agnostic keys
// page rather than a store-specific endpoint -- not on a second probe
// (260925-kt4 D1).
const HUMBLE_KEYS_URL = 'https://www.humblebundle.com/home/keys'

/**
 * The `/store-page?store-url=` deep link (D-34/D-35) -- the ONE supported way
 * to point the Phase 40 embed at a URL that has no `/store/<key>` route of its
 * own. The host route resolves the URL against `STORE_EMBED_ORIGINS`, reuses
 * that store's identity, and hands the embed to `useStoreEmbedHost`, which
 * owns its bounds, visibility and scroll sync for the whole route lifetime.
 *
 * WHY THIS IS A NAVIGATION AND NOT A `storeEmbedOpen` CALL: quick task
 * `260925-gnp`. `HumbleKeyRow` previously called `window.api.storeEmbedOpen()`
 * itself, from inside a row, while this route was still mounted -- so the
 * embed opened with no host and no slot, nothing sized or showed it, and the
 * button read as completely dead (`43-UAT.md` item 8, `major`). A second
 * opener cannot be made correct by giving it a better rectangle; it has to
 * stop being a second opener.
 */
function humbleKeysEmbedPath(): string {
  return `/store-page?store-url=${encodeURIComponent(HUMBLE_KEYS_URL)}`
}

// D-43-12/D-43-13: the one GameLib route that connects each login store.
// Exhaustive Record — `pnpm codecheck` fails if `HumbleGameLibLoginStore`
// ever grows a fourth member without a matching route here.
function loginPathForStore(store: HumbleGameLibLoginStore): string {
  const paths: Record<HumbleGameLibLoginStore, string> = {
    steam: steamLoginPath,
    gog: gogLoginPath,
    epic: epicLoginPath
  }
  return paths[store]
}

// Unified Humble Keys screen (Phase 43): one leaf route (`/humble-keys`)
// rendering a single flat, searchable, sortable list — replacing the old
// three-tab shell (Keys waiting / Giftable spares / All keys) + <Outlet/>
// this file used to render above. The three tabs' list-membership
// predicates are retired: what used to decide WHICH LIST a key appeared in
// is now per-row KEY-column state, resolved entirely inside HumbleKeyRow's
// 8-scenario resolver. This file renders every key once, filtered by the
// search box and (optionally) to actionable/"waiting" states only, sorted
// by one of two comparators (D-43-05/D-43-06). The three annotation/gift/
// settle lifecycles that used to live in Waiting/Spares/All respectively
// are merged into ONE lifecycle here, carrying forward the Waiting tab's
// mountedRef + keySetIdentity discipline (260823-n5b) rather than the All
// tab's weaker mount-only variant.
export default function HumbleKeys() {
  const { t } = useTranslation()
  const { t: tGamelib, i18n } = useTranslation('gamelib')
  const humble = useHumbleAccount()
  const steam = useSteamAccount()
  const gog = useGogAccount()
  const epic = useEpicAccount()
  const showDialogModal = useUiState((s) => s.showDialogModal)
  const navigate = useNavigate()

  const [cooldownUntil, setCooldownUntil] = useState<number | undefined>(
    undefined
  )
  const [progress, setProgress] = useState<{
    done: number
    total: number
  } | null>(null)

  // WR-02 (14-REVIEW re-review): component-lifetime mounted flag shared by
  // every refreshAnnotations() call site (not just the mount effect's old
  // per-effect `cancelled` local) so a late IPC resolution after the user
  // navigates away never calls setAnnotations/setOverrides on an unmounted
  // component. A stable mutable box via useState — object identity survives
  // re-renders exactly like a ref, and the mount effect's cleanup is the
  // single writer that flips it.
  const [mountedRef] = useState({ current: true })

  // 98.5-29: true while a Refresh the person pressed is waiting for its sync's answer, so a
  // second press that joins the same sync does not raise a second notice. A stable box, like
  // `mountedRef` above: it is never state, so a render never depends on it.
  const [refreshAwaiting] = useState({ current: false })

  const [annotations, setAnnotations] = useState<
    Record<string, ClaimAnnotation>
  >({})
  // WR-04 (14-REVIEW): machineName->overriddenAt map — an overridden key
  // (D-42 "Not the same game") recomputes to unowned, so the reversal
  // affordance renders keyed off the override record (the fuzzy/owned flags
  // were cleared by the override itself).
  const [overrides, setOverrides] = useState<Record<string, number>>({})

  // Gift lifecycle (from Spares/index.tsx): gifted-at annotations, fetched
  // mount-only — this map has no claim-flow mutation inside this component
  // that would require a keySetIdentity-keyed refetch the way the claim
  // annotations map does.
  const [giftedMap, setGiftedMap] = useState<Record<string, number>>({})

  // Controls state (D-43-07): nothing here persists — no localStorage, no
  // lifted route state, no URL param. The checkbox initialises to `true`
  // (D-43-09); "Expiring soonest" is the locked default sort (D-43-06).
  const [query, setQuery] = useState('')
  const [sortOption, setSortOption] = useState<SortOption>('expiring')
  const [redeemableOnly, setRedeemableOnly] = useState(true)

  // Quick task 260823-n5b: a stable identity for the KEY SET, not the array
  // reference. `humble.keys` is replaced wholesale on every
  // `humbleKeysUpdated` push, so depending on the reference would refetch on
  // every unrelated push; depending on `.length` alone would miss a
  // same-size swap. The composite is the SAME `${gamekey}:${machineName}`
  // the annotations map is keyed by, so "the set changed" and "the map
  // needs refetching" are the same question.
  //
  // Deliberately derived from `humble?.keys` ONLY. `refreshAnnotations`
  // writes `annotations` AND `overrides`, so keying this off either would be
  // an infinite refetch loop.
  const keySetIdentity = useMemo(
    () =>
      (humble?.keys ?? [])
        .map((k) => `${k.gamekey}:${k.machineName}`)
        .sort()
        .join('|'),
    [humble?.keys]
  )

  // Cooldown lives in humbleSyncStore (D-33), not the context slice — fetch
  // it directly on mount and again whenever a sync just finished.
  useEffect(() => {
    void window.api
      .humbleGetSyncState()
      .then((state) => setCooldownUntil(state.cooldownUntil))
  }, [])

  useEffect(() => {
    const removeListener = window.api.handleHumbleSyncProgress((_e, p) => {
      setProgress(p)
    })
    return () => removeListener()
  }, [])

  // Refetch on sync end AND on a syncError change: a denied sync now pushes
  // its fresh syncError via humbleSyncStateChanged (live-UAT round 2), and
  // the cooldown gate below needs the matching cooldownUntil from the store.
  useEffect(() => {
    if (!humble?.syncing) {
      void window.api
        .humbleGetSyncState()
        .then((state) => setCooldownUntil(state.cooldownUntil))
      setProgress(null)
    }
  }, [humble?.syncing, humble?.syncError])

  // WR-06: `inCooldown` is computed from Date.now() at render time, and
  // during a denial cooldown no sync events arrive to trigger a re-render —
  // on an idle Keys screen the refresh button stayed disabled (with a frozen
  // remaining-minutes tooltip) past the cooldown's actual expiry. Arm a
  // timer to clear the local cooldown state exactly when it elapses.
  useEffect(() => {
    if (!cooldownUntil || cooldownUntil <= Date.now()) {
      return
    }
    const id = setTimeout(
      () => setCooldownUntil(undefined),
      cooldownUntil - Date.now()
    )
    return () => clearTimeout(id)
  }, [cooldownUntil])

  // Lifecycle ONLY — this effect must keep its empty dependency array.
  //
  // `mountedRef` is a COMPONENT-LIFETIME flag (WR-02) that every
  // `refreshAnnotations` call site checks before setState. Adding
  // dependencies here would run this cleanup on every change, permanently
  // latching `mountedRef.current = false` and silently killing all future
  // annotation updates -- a worse and much less visible version of the very
  // defect 260823-n5b fixes. The fetch therefore lives in its own effect
  // below.
  useEffect(() => {
    return () => {
      mountedRef.current = false
    }
  }, [])

  // Quick task 260823-n5b: refetch whenever the key set changes, NOT only at
  // mount. Runs on the first render too, so the previous mount-time fetch is
  // preserved with no double-fetch.
  useEffect(() => {
    refreshAnnotations()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [keySetIdentity])

  // D-67/Plan 03: per-key reveal/redeem annotations + the gifted-at map,
  // mirrored mount-time fetch pattern (Spares' original giftedMap effect).
  useEffect(() => {
    let cancelled = false
    void window.api.humbleGetGiftedAt().then((map) => {
      if (!cancelled) {
        setGiftedMap(map)
      }
    })
    return () => {
      cancelled = true
    }
  }, [])

  // Quick task 261123-bbi: the Refresh button spins for max(1 s from the
  // click, end of the sync). Declared above the route-guard early return
  // (Rules of Hooks). `humbleSync()` is fire-and-forget, so `syncing` alone
  // can stay false for an instant sync.
  const { spinning: refreshSpinning, onClickStart: startRefreshSpin } =
    useMinimumSpin(!!humble?.syncing)

  // D-20: route guard — a disconnected user never sees this page rendered
  // disconnected; deep links / back-button bounce to the login route.
  if (!humble?.isLoggedIn) {
    return <Navigate to={humbleLoginPath} replace />
  }

  // WR-02: both fetches carry a .catch — an IPC rejection (renderer channel
  // torn down, backend error) must never escape as an unhandled promise
  // rejection. Annotations are advisory display state, so the honest
  // recovery is keeping the last-known map; `humble.keys` (the authoritative
  // state) still updates via the humbleKeysUpdated push.
  function refreshAnnotations() {
    window.api
      .humbleGetClaimAnnotations()
      .then((map) => {
        if (mountedRef.current) {
          setAnnotations(map)
        }
      })
      .catch(() => {
        // Keep the last-known annotations map — advisory only.
      })
    window.api
      .humbleGetOwnershipOverrides()
      .then((map) => {
        if (mountedRef.current) {
          setOverrides(map)
        }
      })
      .catch(() => {
        // Keep the last-known overrides map — advisory only.
      })
  }

  function closeWizard() {
    showDialogModal({ showDialog: false })
    // The wizard's onDone fires on EVERY exit path (dismiss-without-reveal,
    // successful reveal, mark-redeemed, sync-now) — refetching
    // unconditionally is a single cheap IPC call and guarantees no exit
    // path is missed, rather than threading an outcome flag back through
    // every wizard step.
    refreshAnnotations()
  }

  // D-65: one stateful wizard mount per open, entryMode drives where it
  // starts (D-66: 'finish' resumes at the post-reveal step, never
  // re-reveals).
  function openWizard(
    key: HumbleKey,
    entryMode: 'claim' | 'finish',
    priorRefusalAt: number | null = null
  ) {
    showDialogModal({
      showDialog: true,
      // 260823-op3: a Steam key is activated in one click, so the dialog
      // chrome says so; every other platform still runs the reveal-and-claim
      // choreography the original title describes.
      title:
        key.platform === 'steam'
          ? tGamelib(
              'gamelib:humbleKeys.activateWizardTitle',
              'Activate this key'
            )
          : tGamelib('gamelib:humbleKeys.claimWizardTitle', 'Claim this key'),
      message:
        entryMode === 'finish' ? (
          <HumbleClaimWizard
            humbleKey={key}
            entryMode="finish"
            onDone={closeWizard}
            priorRefusalAt={priorRefusalAt}
          />
        ) : (
          <HumbleClaimWizard
            humbleKey={key}
            entryMode="claim"
            onDone={closeWizard}
            priorRefusalAt={priorRefusalAt}
          />
        ),
      buttons: []
    })
  }

  // D-58: every gift action is gated behind this confirmation dialog, every
  // time — no "don't ask again" checkbox, no auto-gift, no bulk action.
  function openGiftDialog(key: HumbleKey) {
    showDialogModal({
      showDialog: true,
      title: tGamelib('gamelib:humbleKeys.giftConfirmTitle', 'Gift this key?'),
      message: tGamelib(
        'gamelib:humbleKeys.giftConfirmBody',
        "Anyone with this link can claim the key — once redeemed, it's gone for good. You'll finish gifting it on Humble's own site."
      ),
      buttons: [
        {
          text: t('button.cancel', 'Cancel'),
          // MessageBoxModal closes the dialog before onClick runs (WR-01).
          onClick: () => undefined
        },
        {
          text: tGamelib('gamelib:humbleKeys.giftConfirmAction', 'Open Humble'),
          onClick: () => {
            void window.api.humbleRecordGiftLinkOpened(key.machineName)
            window.api.openExternalUrl('https://www.humblebundle.com/home/keys')
            setGiftedMap((prev) => ({
              ...prev,
              [key.machineName]: Date.now()
            }))
            // MessageBoxModal already closed this dialog; a second close dropped
            // the next queued dialog (WR-01).
          }
        }
      ]
    })
  }

  // D-42-01/D-42-06: resolves the settle-undo affordance for a key, or
  // undefined when it does not apply. Gated EXPLICITLY on
  // `redeemedSource === 'ownership-exact'` — never on `redeemedAt` alone,
  // and never via a `!== 'user'` inversion. A missing stored `source` reads
  // as `'user'` (every pre-Phase-42 record was written by the explicit
  // "Mark as redeemed" action), so an inversion would put a second Undo on
  // every legacy explicitly-marked key.
  function settleActionFor(key: HumbleKey) {
    const annotation = annotations[`${key.gamekey}:${key.machineName}`]
    if (annotation?.redeemedSource !== 'ownership-exact') {
      return undefined
    }
    if (annotation.redeemedAt === undefined) {
      return undefined
    }
    return {
      settledAt: annotation.redeemedAt,
      onUndoSettle: () =>
        void window.api
          .humbleUndoRedeemed({
            gamekey: key.gamekey,
            machineName: key.machineName
          })
          .then(() => refreshAnnotations())
          .catch(() => refreshAnnotations())
    }
  }

  function isStoreLoginConnected(store: HumbleGameLibLoginStore): boolean {
    const connected: Record<HumbleGameLibLoginStore, boolean> = {
      steam: !!steam.username,
      gog: !!gog.username,
      epic: !!epic.username
    }
    return connected[store]
  }

  // D-53's Keys-waiting membership predicate, reused here as the per-row
  // gate for the claim affordance (not for list membership — D-43-01 keeps
  // every key, including generic-platform ones, as an ordinary list member;
  // this only decides whether THIS row gets a claim/undo-redeem button).
  // REDEEMED is included: every REDEEMED key is a local, undoable overlay
  // (14-07 gap closure) whose "Redeemed {{date}}" + Undo row must keep
  // rendering here even while the checkbox hides it from the filtered view.
  function hasClaimEligibleState(key: HumbleKey): boolean {
    return WAITING_STATES.has(key.state) || key.state === 'REDEEMED'
  }

  function renderKeyRow(key: HumbleKey) {
    const composite = `${key.gamekey}:${key.machineName}`
    const annotation = annotations[composite]

    const claimAction =
      !key.ownedElsewhere &&
      key.platform !== GENERIC_KEY_PLATFORM &&
      hasClaimEligibleState(key)
        ? {
            revealedAt: annotation?.revealedAt ?? null,
            redeemedAt: annotation?.redeemedAt ?? null,
            // Pitfall C: default to false (not resolved) when the
            // annotations fetch hasn't landed yet, so no wizard opens
            // against a key whose keyindex status is still unknown.
            keyindexResolved: annotation?.keyindexResolved ?? false,
            // REQ-43-24: every keyless key_type (`isKeylessKeyType`) claims
            // in Humble's own embedded keys page, every keyed platform in
            // the reveal wizard (260925-kt4 widens this from `gog_keyless`
            // alone). The fork lives HERE, not in `HumbleKeyRow`, for two
            // reasons: this component already holds `useNavigate` (and
            // already navigates for the sibling login case below), and
            // `HumbleKeyRow` is deliberately hook-free -- its suite invokes
            // it as a plain function with no Router context and says so in
            // writing. Threading the destination as a callback matches how
            // `settleAction` was threaded in 43-06.
            onClaim: isKeylessKeyType(key.platform)
              ? () => navigate(humbleKeysEmbedPath())
              : () =>
                  openWizard(key, 'claim', annotation?.revealRefusedAt ?? null),
            onFinish: () => openWizard(key, 'finish'),
            onUndoRedeem: () =>
              void window.api
                .humbleUndoRedeemed({
                  gamekey: key.gamekey,
                  machineName: key.machineName
                })
                .then(() => refreshAnnotations())
                .catch(() => refreshAnnotations())
          }
        : undefined

    // 260911-nyq: gated on `isGiftable` (may this key be given away at all),
    // NOT `isGiftableSpare` (is this key surplus to me). The spare test
    // requires `ownedElsewhere` and the claim gate above requires
    // `!ownedElsewhere`, so gating the affordance on the classification made
    // the UI-SPEC scenario-2 Claim+Gift pair unreachable for every key.
    const giftAction = isGiftable(key)
      ? {
          giftedAt: giftedMap[key.machineName] ?? null,
          onGift: () => openGiftDialog(key)
        }
      : undefined

    const loginStore = getGameLibLoginStore(key.platform)

    return (
      <HumbleKeyRow
        key={composite}
        humbleKey={key}
        urgencyTier={getUrgencyTier(key.state, key.expiration)}
        // WR-04: render the undo-override reversal wherever the overridden
        // key now appears — keyed off the override record, not the
        // (cleared) fuzzy/owned flags.
        undoOverride={overrides[key.machineName] !== undefined}
        claimAction={claimAction}
        giftAction={giftAction}
        settleAction={settleActionFor(key)}
        storeLoginConnected={
          loginStore === null ? undefined : isStoreLoginConnected(loginStore)
        }
        onLoginAndClaim={
          loginStore === null
            ? undefined
            : () => navigate(loginPathForStore(loginStore))
        }
        onPickOnHumble={
          key.state === 'UNPICKED'
            ? () => window.api.openExternalUrl(HUMBLE_CHOICE_URL)
            : undefined
        }
      />
    )
  }

  const keys = humble.keys ?? []

  const now = Date.now()
  const syncedAt = humble.syncedAt ?? null
  const relativeTime =
    syncedAt !== null
      ? formatSyncAge(now - syncedAt, tGamelib, i18n.language)
      : null

  const inCooldown =
    humble.syncError === 'denied' && !!cooldownUntil && cooldownUntil > now

  const showProgress = !!(humble.syncing && progress && progress.total > 1)

  const cooldownMinutes = cooldownUntil
    ? Math.max(1, Math.ceil((cooldownUntil - now) / 60000))
    : 0

  // 94-35 (user scope for the CR-01 gap): an expired session's sync sets no
  // `syncError` (sync.rs's SessionExpired arm, by design) and the global
  // expiry toast is shown once and can be dismissed, so the screen the user
  // is looking at must say why it is empty. The warning follows the flag, not
  // the toast. One message at a time: the sync-error banner yields to it.
  const showExpiredBanner = !!humble.expired
  const showBanner =
    !showExpiredBanner && !!humble.syncError && humble.syncError !== 'none'

  // D-43-21: search and the redeemable-only checkbox combine with AND.
  // D-43-10: search matches `key.title` only. D-43-06: "Expiring soonest"
  // (compareWaiting, dated-first/undated-alphabetical) is the default;
  // "Alphabetical" is the only other shipped option.
  //
  // 260911-t0p: this checkbox filters on REDEEMABLE_ONLY_STATES
  // ({UNPICKED, UNREVEALED}), not the WAITING_STATES set used above for
  // the claim gate and by selectKeysWaiting — a REVEALED key is
  // deliberately excluded here even though it is still a WAITING_STATES
  // member, superseding the original Phase 43 D-43-08 selection.
  const filteredKeys = keys
    .filter((key) => matchesKeySearch(key, query))
    .filter((key) => !redeemableOnly || REDEEMABLE_ONLY_STATES.has(key.state))
    .sort(
      sortOption === 'alphabetical'
        ? (a, b) => a.title.localeCompare(b.title)
        : compareWaiting
    )

  // Filtered-to-zero recovery (D-43-09/UI-SPEC "Empty States"): resets the
  // query to '' and the checkbox to `false` — NOT back to its `true`
  // default, since re-applying the default is what produced this state.
  function clearFilters() {
    setQuery('')
    setRedeemableOnly(false)
  }

  return (
    <div className="humbleKeysScreen">
      <div className="humbleKeysHeader">
        <div className="humbleKeysHeaderTop">
          <h4 className="humbleKeysTitle">
            {tGamelib('gamelib:humbleKeys.title', 'Humble Keys')}
          </h4>
          <SearchBar
            value={query}
            onInputChanged={setQuery}
            placeholder={tGamelib(
              'gamelib:humbleKeys.searchPlaceholder',
              'Search your keys'
            )}
          />
          <button
            className={classNames('humbleKeysRefreshButton', {
              spinning: refreshSpinning
            })}
            aria-label={tGamelib(
              'gamelib:humbleKeys.refresh',
              'Refresh Humble Keys'
            )}
            title={
              inCooldown
                ? tGamelib('gamelib:humbleKeys.cooldown', {
                    count: cooldownMinutes,
                    defaultValue:
                      'Temporarily unavailable — retry in {{count}} minutes',
                    defaultValue_one:
                      'Temporarily unavailable — retry in {{count}} minute'
                  })
                : tGamelib('gamelib:humbleKeys.refresh', 'Refresh Humble Keys')
            }
            disabled={humble.syncing || inCooldown}
            onClick={() => {
              startRefreshSpin()
              // 98.5-29 (gap G-98.5-18): the notice comes from the sync's own answer, not from the
              // store. A repeat failure leaves `syncing` and `syncError` exactly as they were (the
              // fetch fails before any progress push, and the boot-time sync already wrote
              // `network`), so an effect watching them never runs. The Rust handler answers when
              // the sync it started or joined has ended: anything but `ok`, or a rejected call, is a
              // failure the person asked for.
              if (refreshAwaiting.current) {
                void window.api.humbleSync().catch(() => undefined)
                return
              }
              refreshAwaiting.current = true
              const raise = () => {
                refreshAwaiting.current = false
                useHumbleRefreshFailedNotice.getState().show()
              }
              window.api.humbleSync().then(
                (answer) => {
                  if (answer?.status === 'ok') {
                    refreshAwaiting.current = false
                  } else {
                    raise()
                  }
                },
                () => raise()
              )
            }}
          >
            <FontAwesomeIcon
              icon={faSyncAlt}
              className={classNames({ 'fa-spin': refreshSpinning })}
            />
          </button>
        </div>
        {showProgress ? (
          <span className="humbleKeysSyncIndicator">
            <FontAwesomeIcon
              icon={faSyncAlt}
              className="humbleKeysSyncSpinner"
            />
            {tGamelib('gamelib:humbleKeys.syncing', {
              done: progress?.done ?? 0,
              count: progress?.total ?? 0,
              defaultValue: 'Syncing… {{done}}/{{count}} orders',
              defaultValue_one: 'Syncing… {{done}}/{{count}} order'
            })}
          </span>
        ) : (
          relativeTime !== null && (
            <span className="humbleKeysSyncIndicator">
              {tGamelib(
                'gamelib:humbleKeys.lastSynced',
                'Last synced {{time}} ago',
                {
                  time: relativeTime
                }
              )}
            </span>
          )
        )}
      </div>

      {showExpiredBanner && (
        <WarningMessage className="humbleExpiredBanner">
          <span>
            {tGamelib(
              'gamelib:library.signIn.expired',
              'Your {{store}} sign-in expired',
              { store: 'Humble Bundle' }
            )}
          </span>
          <button
            type="button"
            className="button is-footer"
            onClick={() => navigate(humbleLoginPath)}
          >
            {tGamelib('gamelib:library.signIn.reconnect', 'Reconnect')}
          </button>
        </WarningMessage>
      )}

      {showBanner && (
        <WarningMessage className="humbleSyncBanner">
          {humble.syncError === 'partial'
            ? tGamelib(
                'gamelib:humbleKeys.syncErrorPartial',
                "Couldn't finish refresh — showing the latest data available"
              )
            : tGamelib(
                'gamelib:humbleKeys.syncError',
                "Couldn't refresh — showing data from {{time}} ago",
                { time: relativeTime ?? '' }
              )}
        </WarningMessage>
      )}

      <div className="humbleKeysControlsRow">
        <SelectField
          htmlId="humbleKeysSortPicker"
          extraClass="humbleKeysSortPicker"
          label={tGamelib('gamelib:humbleKeys.sortLabel', 'Sort')}
          value={sortOption}
          onChange={(event: SelectChangeEvent) =>
            setSortOption(event.target.value as SortOption)
          }
        >
          <MenuItem value="expiring">
            {tGamelib(
              'gamelib:humbleKeys.sortExpiringSoonest',
              'Expiring soonest'
            )}
          </MenuItem>
          <MenuItem value="alphabetical">
            {tGamelib('gamelib:humbleKeys.sortAlphabetical', 'Alphabetical')}
          </MenuItem>
        </SelectField>
        <ToggleSwitch
          htmlId="humbleKeysRedeemableOnly"
          title={tGamelib(
            'gamelib:humbleKeys.redeemableOnly',
            'Redeemable keys only'
          )}
          value={redeemableOnly}
          handleChange={(event) => setRedeemableOnly(event.target.checked)}
        />
      </div>

      <div className="humbleKeysColumnHeader">
        <span>{tGamelib('gamelib:humbleKeys.columnType', 'Type')}</span>
        <span>{tGamelib('gamelib:humbleKeys.columnGame', 'Game')}</span>
        <span>{tGamelib('gamelib:humbleKeys.columnKey', 'Key')}</span>
      </div>

      {keys.length === 0 ? (
        <div className="humbleKeysEmptyState">
          <h5>
            {tGamelib('gamelib:humbleKeys.emptyHeading', 'No Humble keys yet')}
          </h5>
          <p>
            {tGamelib(
              'gamelib:humbleKeys.emptyBody',
              'Sync your Humble Bundle account to see your keys here.'
            )}
          </p>
        </div>
      ) : filteredKeys.length === 0 ? (
        <div className="humbleKeysFilteredEmptyState">
          <h5>
            {tGamelib(
              'gamelib:humbleKeys.filteredEmptyHeading',
              'No keys match'
            )}
          </h5>
          <p>
            {tGamelib(
              'gamelib:humbleKeys.filteredEmptyBody',
              'Try a different search, or turn off "Redeemable keys only."'
            )}
          </p>
          <button type="button" onClick={clearFilters}>
            {tGamelib(
              'gamelib:humbleKeys.clearFilters',
              'Clear search and filters'
            )}
          </button>
        </div>
      ) : (
        <ul className="humbleKeysFlatList">
          {filteredKeys.map((key) => renderKeyRow(key))}
        </ul>
      )}
    </div>
  )
}
