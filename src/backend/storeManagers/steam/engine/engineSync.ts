/**
 * The Steam launch's writes to the engine selection (Phase 87, 87-42, 87-56b, D-03, D-24; the ledger recorders left in
 * 96.4-03, the launch op marks the running-games ledger in process). The selection registry is Rust's (`gamelib-engine`,
 * which the bottle switch reads); the selection is also written to `engineSelectionView`, the write-through mirror the
 * synchronous bridge reads (`getBridgeBottleSettings`, the launch settings) stay on. A Rust write that fails is logged
 * and does not stop the launch or its cleanup.
 *
 * Each helper is awaited by an async caller; none arms a timer.
 */
import { existsSync } from 'graceful-fs'
import type { EngineSelection } from 'common/types/engine'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { clearEngineSelection } from 'backend/enginewine/bottles'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import {
  engineKeyFor,
  engineLogLabel,
  isNonCrossover
} from 'backend/enginewine/twin'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

function failed(what: string, error: unknown): void {
  logWarning([`engine: ${what} did not reach Rust:`, error], LogPrefix.Backend)
}

/** `clearEngineSelection`: the selection view now, Rust's registry after. */
export async function dropEngineSelection(
  rust: RustInvokeDeps,
  key: string
): Promise<void> {
  engineSelectionView.clear(key)
  try {
    await clearEngineSelection(rust, key)
  } catch (error) {
    failed('the selection clear', error)
  }
}

/**
 * Registers the engine a Steam launch is about to use for its title, in the view the synchronous reads share (the
 * registry's own rules moved here, T-87-93): the key must be a Steam app id, and a non-CrossOver selection must name a
 * wine and a wineserver binary that exist. The selection is stored as a copy. Answers whether it was registered; Rust
 * gets the selection with the bottle switch (`registerSelection`).
 */
export function setSteamEngineSelection(
  key: string,
  selection: EngineSelection
): boolean {
  if (engineKeyFor('steam', key) !== key) return false
  let copy: EngineSelection
  if (isNonCrossover(selection)) {
    if (
      !existsSync(selection.wineBin) ||
      !existsSync(selection.wineserverBin)
    ) {
      return false
    }
    copy = {
      ...selection,
      dxvk: selection.dxvk ? { ...selection.dxvk } : null
    }
  } else {
    copy = { ...selection }
  }
  engineSelectionView.apply(key, copy)
  logInfo(`Engine: ${key} uses ${engineLogLabel(copy)}`, LogPrefix.Backend)
  return true
}
