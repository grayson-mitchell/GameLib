// Dev-only hook for the live gate on todo
// 2026-11-05-humble-expiry-toast-overlaps-steam-notice-stack. Registered only
// under `import.meta.env.DEV` in index.tsx; a reload resets everything.
//
// It writes the same zustand stores the real backend pushes write, so the real
// components render with real CSS. This module must stay free of top-level side
// effects (and of `import.meta`, which jest cannot compile) so Rollup can drop
// it from production bundles.
import type { IpcRendererEvent } from 'common/types/hostTypes'
import type { SteamRequestNoticePayload } from 'common/types/steam'
import {
  handleReadOnlyStoresNoticeSignal,
  useReadOnlyStoresNotice
} from 'frontend/state/ReadOnlyStoresNotice'
import {
  handleRemovalRefusedNoticeSignal,
  useRemovalRefusedNotice
} from 'frontend/state/RemovalRefusedNotice'
import {
  DIRECT_EXIT_KINDS,
  useSteamDirectExitDialog
} from 'frontend/state/SteamDirectExitDialog'
import {
  createSteamRequestNoticeHandler,
  useSteamRequestNotice
} from 'frontend/state/SteamRequestNotice'
import type { LaunchWithoutSteamSetting } from 'frontend/state/launchWithoutSteamSetting'

export interface NoticePreviewApi {
  steam(kind?: SteamRequestNoticePayload['kind']): boolean
  readOnly(): boolean
  removal(): boolean
  both(): void
  all(): void
  clear(): void
}

declare global {
  interface Window {
    __gamelibNotices?: NoticePreviewApi
  }
}

// The fixture game title: data the backend would send, never translated. The one literal the i18n
// allowlist counts in this file, shared by every preview payload.
const FIXTURE_TITLE = 'Half-Life 2'

let previewSeq = 0

// 90.5 D-12 case (a), T-90.5-46: the took-over notice's handler turns Launch without Steam off for
// the game it names. The preview drives that handler over a dry setting that answers "landed" and
// writes nothing, so previewing it never touches a real game's setting.
const DRY_SETTING: LaunchWithoutSteamSetting = {
  set: () => Promise.resolve(true)
}

const READ_ONLY_INITIAL = { entries: [], visible: false, dismissed: false }

export function registerNoticePreview(
  target: { __gamelibNotices?: NoticePreviewApi } = window
): void {
  // Built here, not at the top level: this module keeps no top-level side effects.
  const previewHandler = createSteamRequestNoticeHandler(DRY_SETTING)
  const api: NoticePreviewApi = {
    steam(kind = 'install-not-started') {
      // Small integer, never Date.now(): real seqs are small Rust-counter
      // integers, and a timestamp would make the mounted notice's
      // lastRequestSeq ref drop every real notice until reload.
      previewSeq =
        Math.max(
          previewSeq,
          useSteamRequestNotice.getState().latest?.seq ?? 0,
          useSteamDirectExitDialog.getState().lastSeq
        ) + 1
      const payload: SteamRequestNoticePayload = {
        appId: '220',
        title: FIXTURE_TITLE,
        kind,
        ...(kind === 'uninstall-steam-error' ? { code: 2 } : {}),
        seq: previewSeq
      }
      // The real validator (through a handler over a dry setting), so the preview cannot bypass
      // T-pvk-01 and never writes a real game's setting.
      previewHandler({} as IpcRendererEvent, payload)
      // 90.5 D-12: the early-exit dialog's kinds (the offer to play and its retract) never reach
      // the toast (D-08); the answer is whether the dialog store took the push. A retract holds
      // nothing open, so it answers by its seq.
      // The took-over kind closes the game's dialog and advances its lastSeq, then publishes the
      // toast a microtask later (once the dry write confirms); the answer is the lastSeq the route
      // advanced, which only a push that passed the validator moves.
      if (kind === 'direct-launch-exit-steam-took-over') {
        return useSteamDirectExitDialog.getState().lastSeq === payload.seq
      }
      if (DIRECT_EXIT_KINDS.has(kind)) {
        const dialog = useSteamDirectExitDialog.getState()
        return kind === 'direct-launch-exit-retract'
          ? dialog.lastSeq === payload.seq
          : dialog.open === payload
      }
      // The handler stores a copy without the frontend-only turnedOff member (never a pushed value),
      // so the store took the push when its newest notice carries this payload's seq.
      return useSteamRequestNotice.getState().latest?.seq === payload.seq
    },
    readOnly() {
      // Reset first so a dismissed notice can be shown again this session.
      useReadOnlyStoresNotice.setState(READ_ONLY_INITIAL)
      // The real validator, so the preview cannot bypass T-68-25. Two entries
      // show both bodies, to check the stacked-body spacing.
      handleReadOnlyStoresNoticeSignal({} as IpcRendererEvent, {
        entries: [
          { area: 'settings', reason: 'newer' },
          { area: 'steam-library', reason: 'failed' }
        ]
      })
      return useReadOnlyStoresNotice.getState().visible
    },
    removal() {
      // Phase 82 D-13. Both outcomes, to check the two honest sentences and the stacked slots.
      // The real validator, so the preview cannot bypass the closed sets.
      const e = {} as IpcRendererEvent
      handleRemovalRefusedNoticeSignal(e, {
        kind: 'uninstall',
        outcome: 'refused',
        reason: 'nested-known-install',
        title: FIXTURE_TITLE,
        otherTitle: FIXTURE_TITLE.split(' ')[0]
      })
      handleRemovalRefusedNoticeSignal(e, {
        kind: 'remove-prefix',
        outcome: 'failed',
        reason: 'delete-failed',
        title: FIXTURE_TITLE
      })
      return useRemovalRefusedNotice.getState().notices.length > 0
    },
    both() {
      api.steam()
      api.readOnly()
    },
    all() {
      api.steam()
      api.readOnly()
      api.removal()
    },
    /**
     * The Steam request stream has one retraction signal in production,
     * `bridge-wait-end` (retracts the persistent bridge-wait notices; send it
     * with `steam()`):
     * this resets the store, but a Steam notice already on screen leaves the way
     * a real one does, via its X or its 8s auto-hide (frozen while DevTools,
     * not the GameLib window, has focus). The read-only store is reset too,
     * but a read-only notice already on screen leaves only through its X
     * (D-15: no auto-hide), as a real one does.
     */
    clear() {
      useSteamRequestNotice.setState({ latest: null })
      useSteamDirectExitDialog.getState().close()
      useReadOnlyStoresNotice.setState(READ_ONLY_INITIAL)
      // A removal toast already on screen leaves only through its X (no auto-hide), as a real one
      // does; this empties the queue for the next preview.
      useRemovalRefusedNotice.setState({ notices: [] })
    }
  }
  target.__gamelibNotices = api
}
