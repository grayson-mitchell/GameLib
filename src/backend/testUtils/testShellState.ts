/**
 * A fresh set of the sidecar shell's per-boot instances (66.4-16) for tests that call
 * `registerHandlers` or a flow registration directly: the app-shell one-shot guard. Plain object,
 * no jest APIs; construction opens no watcher and arms no timer.
 */
import { createAppShellState } from '../sidecar/appShellFlowRegistration'
import type { ShellState } from '../services/types'

export function createTestShellState(): ShellState {
  return {
    appShell: createAppShellState()
  }
}
