/**
 * Language-change handler body (Phase 34.1 Plan 02, D-07/D-08).
 *
 * Backs `main.ts`'s `addListener('changeLanguage', ...)` registration
 * (`main.ts:514-520`, inside the `app.whenReady()` block) with a
 * byte-identical body, extracted so the Node sidecar can import the same
 * behavior the Electron build runs (single source of truth, D-07). `main.ts`
 * keeps the registration line -- still inside `app.whenReady()` -- as a
 * one-line delegation to this export (D-08).
 *
 * The `backendEvents.emit('languageChanged')` call MUST stay last: the tray
 * and any other listener rebuild off it.
 *
 * MUST NOT import `electron` (or anything that transitively reaches it) --
 * the Node sidecar imports this module directly (D-09).
 */

import i18next from 'i18next'

import { toI18nextCode } from '../../common/languages'
import type { AppRuntimeSlice } from '../appRuntime'
import { logInfo, logWarning, LogPrefix } from '../logger'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import { legendaryClearCache } from '../legendaryrust/cacheShims'
import { RUST_SETTINGS_SET } from 'common/types/sidecarTransport'

/**
 * CR-01 (Phase 34.1 code review): `i18next.changeLanguage()` MUST NOT be able to
 * abort the persist path below.
 *
 * `i18next.use(Backend).init({...})` exists in exactly ONE place in the whole backend
 * -- `main.ts`'s `app.whenReady()` block -- so under the headless Node sidecar the
 * shared i18next singleton is never initialized. Calling `changeLanguage()` on an
 * uninitialized instance throws SYNCHRONOUSLY (verified against the installed i18next
 * 22.5.1: `TypeError: Cannot read properties of undefined (reading
 * 'toResolveHierarchy')`). Because this function is `async`, that throw became a
 * rejection which `appShellFlowRegistration.ts`'s `.catch(logSendFailure)` swallowed --
 * so under Tauri EVERY line after the await was dead: the language setting never
 * persisted (reverted on next launch), the Legendary game-info cache was never
 * invalidated for the new locale, and `languageChanged` listeners never fired.
 *
 * The statements after the await are the ones the USER's language change actually
 * depends on -- the renderer runs its OWN i18next instance (`src/frontend/index.tsx`)
 * for every string it displays, so a missing BACKEND translator degrades backend-side
 * strings (tray/dialog/notification labels) but must never block persisting the choice.
 * The order is: persist the setting at once, then wait for the Epic game info clear to
 * settle (WR-31: the renderer's refetch follows `languageChanged` and must read the
 * cleared cache), and `events.emit('languageChanged')` MUST stay last.
 *
 * Under Electron nothing changes: i18next IS initialized there, the call resolves, and
 * the catch is never entered.
 */
export async function changeLanguage(
  deps: AppRuntimeSlice<'events'> & RustInvokeDeps,
  language: string
): Promise<void> {
  logInfo(['Changing Language to:', language], LogPrefix.Backend)
  try {
    // `toI18nextCode` (quick-260925-bq4): `language` is the SHIPPED code, which
    // for four locales is a directory name i18next cannot parse as a language
    // tag -- it would silently lose plural resolution and render counted
    // strings in English. Only the i18next argument is converted; the settings write
    // below MUST keep the shipped form, since that is what configStore,
    // `languageLabels` and the locale directories are keyed by.
    await i18next.changeLanguage(toI18nextCode(language))
  } catch (error) {
    logWarning(
      [
        'i18next.changeLanguage failed (uninitialized instance? expected under the',
        'headless sidecar) -- persisting the language setting anyway:',
        error
      ],
      LogPrefix.Backend
    )
  }
  // The setting is persisted first: a slow or failed clear must never block saving the choice. The write is the
  // Rust writer's (98.1-05); a refused or failed one is logged and does not stop what follows.
  try {
    await deps.requestRustInvoke(RUST_SETTINGS_SET, [
      { appName: 'default', key: 'language', value: language }
    ])
  } catch (error) {
    logWarning(
      ['Could not save the language setting:', error],
      LogPrefix.Backend
    )
  }
  // The Epic game info cache is Rust's (91.2-10, gap 2). It is awaited, resolved or rejected, before `languageChanged` goes out,
  // because the renderer's refetch follows that event and would read the old-language cache if the clear were still running
  // (WR-31). A rejection is logged, not thrown.
  try {
    await legendaryClearCache(deps, 'gameinfo')
  } catch (error) {
    logWarning(
      ['Could not clear the Epic game info cache:', error],
      LogPrefix.Backend
    )
  }
  deps.appRuntime.events.emit('languageChanged')
}
