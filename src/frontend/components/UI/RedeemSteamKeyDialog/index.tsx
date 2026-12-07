import './index.css'

import { useEffect, useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { useTranslation } from 'react-i18next'

import { Dialog, DialogContent, DialogFooter, DialogHeader } from '../Dialog'
import TextInputField from '../TextInputField'
import useLibraryState from '../../../state/libraryState'
import useUiState from '../../../state/uiState'
import {
  normalizeKey,
  isObviouslyMalformed
} from 'frontend/helpers/steamKeyValidation'
import { fuzzyMatch, normalizeTitle } from 'common/matching/titleMatch'
import { RedeemErrorMessage, RedeemKeyOutcome } from 'common/types/steam'
import { GameInfo } from 'common/types'
import { redeemOutcomeCopy } from './copy'

export default function RedeemSteamKeyDialog() {
  // Phase 34.8-07 (REQ-34.8-12/-13): a `gamelib`-namespaced useTranslation()
  // call, passed into redeemOutcomeCopy() so it inherits a Suspense-resolved
  // `t` rather than a module-scope binding that could race i18next
  // initialisation. Same pattern as GameCard/index.tsx. 260901-ud5 bucket R:
  // every string in this file is fork-authored, so the second, default-
  // namespace `t` hook this component used to also hold is gone -- all call
  // sites now route through `tGamelib`.
  const { t: tGamelib } = useTranslation('gamelib')
  const navigate = useNavigate()
  const { showRedeemKeyDialog, handleRedeemKeyDialog } = useUiState.keys(
    'showRedeemKeyDialog',
    'handleRedeemKeyDialog'
  )
  const steamLibrary = useLibraryState((s) => s.steamLibrary)
  const refreshLibrary = useLibraryState((s) => s.refreshLibrary)

  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(false)
  const [outcome, setOutcome] = useState<RedeemKeyOutcome | null>(null)
  // Quick 261203-nwy: the cause an 'error' answer names, which picks its copy
  // (a sign-in prompt or the retry copy).
  const [errorMessage, setErrorMessage] = useState<
    RedeemErrorMessage | undefined
  >(undefined)
  const [packageName, setPackageName] = useState<string | undefined>(undefined)
  const [matchedGame, setMatchedGame] = useState<GameInfo | undefined>(
    undefined
  )

  // Resolve the "View in library" jump target once the outcome is a success
  // and the Steam library has been refreshed (Pitfall 3: packageList gives a
  // packageID -> name map, NOT AppIDs, so we title-match against the
  // freshly-refreshed steam.library instead). This effect deliberately
  // depends on `steamLibrary` so it re-runs once refreshLibrary's state
  // update actually lands, rather than racing a stale closure.
  useEffect(() => {
    if (outcome !== 'success' || !packageName) {
      setMatchedGame(undefined)
      return
    }
    const normalizedTarget = normalizeTitle(packageName)
    const match = (steamLibrary ?? []).find(
      (game) =>
        normalizeTitle(game.title) === normalizedTarget ||
        fuzzyMatch(packageName, game.title)
    )
    setMatchedGame(match)
  }, [outcome, packageName, steamLibrary])

  function resetAndClose() {
    setKey('')
    setBusy(false)
    setOutcome(null)
    setErrorMessage(undefined)
    setPackageName(undefined)
    setMatchedGame(undefined)
    handleRedeemKeyDialog(false)
  }

  async function onRedeem() {
    if (isObviouslyMalformed(key)) {
      // SPEC REQ3: malformed input never reaches the IPC call. Never log the
      // raw key here or anywhere else in this component (T-26-01).
      setOutcome('invalid')
      setErrorMessage(undefined)
      return
    }

    setBusy(true)
    try {
      const result = await window.api.redeemSteamKey({
        store: 'steam',
        key: normalizeKey(key)
      })

      setOutcome(result.outcome)
      setErrorMessage(result.message)

      if (result.outcome === 'success') {
        const firstPackageName = result.packageList
          ? Object.values(result.packageList)[0]
          : undefined
        setPackageName(firstPackageName)
        // NOT recomputeOwnership directly — reuse the existing refresh path
        // so the library, ownership, and any dependent UI stay consistent.
        await refreshLibrary({ library: 'steam', origin: 'redeem-steam-key' })
      }
    } catch {
      setOutcome('error')
      setErrorMessage(undefined)
    } finally {
      setBusy(false)
    }
  }

  function onViewInLibrary() {
    if (!matchedGame) return
    resetAndClose()
    navigate(`/gamepage/steam/${matchedGame.app_name}`, {
      state: { gameInfo: matchedGame }
    })
  }

  if (!showRedeemKeyDialog) return null

  const copy = outcome
    ? redeemOutcomeCopy(outcome, tGamelib, packageName, errorMessage)
    : null

  return (
    <Dialog onClose={resetAndClose} showCloseButton>
      <DialogHeader onClose={resetAndClose}>
        {tGamelib('redeemSteamKey.title', 'Redeem a Steam key')}
      </DialogHeader>
      <DialogContent>
        {outcome !== 'success' && (
          // 260922-7hg: the shared themed input, not a raw <input>. A bare
          // <input> here resolved against ZERO rules -- 260921-pec measured
          // every painted property byte-identical to a pristine input in a
          // stylesheet-free iframe -- so it rendered with browser defaults
          // inside an otherwise-themed dialog. TextInputField carries the
          // shipped `.textInputFieldWrapper input[type='text']` rule, so this
          // reuses a reviewed style rather than inventing one. No label: the
          // dialog header already names the task, and the placeholder is the
          // string that ships today.
          <TextInputField
            htmlId="redeem-steam-key-input"
            autoFocus
            disabled={busy}
            value={key}
            placeholder={tGamelib(
              'redeemSteamKey.placeholder',
              'Enter your Steam key'
            )}
            onChange={(newKey) => {
              setKey(newKey)
              // Clear a prior non-success outcome so the user can retry
              // inline without closing the dialog (D-06/D-08: stays open).
              if (outcome) setOutcome(null)
            }}
          />
        )}
        {copy && (
          <p
            className={
              copy.tone === 'success'
                ? 'redeemSteamKey__success'
                : 'redeemSteamKey__error'
            }
          >
            {copy.message}
          </p>
        )}
        {outcome === 'success' && matchedGame && (
          <button className="button is-secondary" onClick={onViewInLibrary}>
            {tGamelib('redeemSteamKey.viewInLibrary', 'View in library')}
          </button>
        )}
      </DialogContent>
      <DialogFooter>
        {outcome !== 'success' && (
          <button
            className="button is-primary"
            disabled={busy || key.trim().length === 0}
            onClick={onRedeem}
          >
            {busy
              ? tGamelib('redeemSteamKey.redeeming', 'Redeeming...')
              : tGamelib('redeemSteamKey.redeem', 'Redeem')}
          </button>
        )}
        <button className="button is-secondary" onClick={resetAndClose}>
          {tGamelib('button.close', 'Close')}
        </button>
      </DialogFooter>
    </Dialog>
  )
}
