/**
 * `devSecretVault` — a DEV-ONLY, env-gated, PLAINTEXT local secret store (34.5 gap cycle 4 plan
 * 36, developer-scoped Routing addition; see `34.5-CYCLE4-ROUTING.md`).
 *
 * **This module says the OPPOSITE of `keyringTokenStore.ts`'s own header, in the same voice, on
 * purpose.** That module's `SidecarKeyringSlotStore` states: "No env-var, in-memory, or
 * plaintext fallback exists here (D-08/REQ-28-07) — a Keychain failure is a failure, full stop;
 * there is no dev escape hatch." THIS module IS that escape hatch, deliberately and narrowly:
 * it selects a PLAINTEXT local file in place of the keyring, purely
 * to remove macOS Keychain approval prompts as a CONFOUNDER from live gate runs — none of the
 * five blocking gate items (the three OAuth login flows, `addToSteam`, `runWineCommand`) touch
 * the keyring at all, so a Keychain dialog mid-gate is pure noise that has already cost real
 * time (`34.5-CYCLE4-ROUTING.md`'s `## Authorisation`).
 *
 * This project has already shipped a credential store that persisted secrets in PLAINTEXT
 * SILENTLY — the `safeStorage` stub under Tauri (`platform/index.ts`), which became finding F-1
 * at a live gate (`34.4.1-08-gate-failed.md`) before `keyringTokenStore.ts` closed it. This module MUST NOT become a second instance of that defect. Three guardrails,
 * each independently tested, each non-negotiable:
 *
 *   (a) opt-in via `GAMELIB_DEV_SECRET_VAULT === '1'` ONLY — an exact string match, never a
 *       truthiness check (a stray `=0`/`=false` must never enable this), and read at INSTALL
 *       time only, never cached at module scope.
 *   (b) a LOUD warning on install, naming the file's path and that its contents are PLAINTEXT, never a
 *       secret value (the sidecar reads and writes no slot since 94-30; Rust's own vault sources do, and
 *       log only the slot name and a closed-set direction token).
 *   (c) REFUSED in a packaged build, and REFUSED whenever the build kind cannot be determined
 *       (fail CLOSED) — enforced by reusing `isPackagedSidecar.ts`'s `isPackagedSidecar()`
 *       verbatim (never re-derived, so the two copies of a fail-closed detector cannot diverge
 *       and silently stop failing closed).
 *
 * **Stated cost, tracked not implied.** Any run that uses this vault leaves the real macOS
 * Keychain read/write path for `humble-session`/`humble-csrf` UNPROVEN —
 * see ledger row `U-34.5-01` in `34.5-UNTESTED-ITEMS.md`. That row states plainly that a
 * `dev-vault` run proves NOTHING about the Keychain path and stays OPEN regardless of that run's
 * outcome — this module's install banner exists partly so a live `gamelib.log` carries the same
 * fact inline, not only in a planning document.
 *
 * Phase 94 (94-30, D-18): the Humble slots left this module. Rust owns the Humble session cookie and CSRF token, and its
 * `DevVaultHumbleSecretSource` (`humble_secrets.rs`) reads and writes the same `gamelib-dev-secret-vault.json` this module
 * creates, so the sidecar holds no secret and has no slot to read or write: what remains is the three guardrails, the
 * file's creation and the receipt, so a dev-vault run still selects the plaintext file and says so loudly.
 *
 * This is a DEV-ONLY vault. It is never reachable in a packaged build (guardrail (c)), and it
 * must never become a production credential path — if a future change makes that untrue, this
 * header's claim (and `U-34.5-01`'s bar on using a vault run as Keychain evidence) both become
 * false at the same time.
 */

import { chmodSync, existsSync, statSync, writeFileSync } from 'graceful-fs'
import { join } from 'path'

import { logError, logWarning, LogPrefix } from 'backend/logger'
import type { AppPaths } from 'backend/process/context'
import { isPackagedSidecar } from './isPackagedSidecar'

/** The exact-match env var this vault gates on. Read ONLY inside `createDevSecretVault()` —
 * grepped at plan-verify time (`grep -rn "GAMELIB_DEV_SECRET_VAULT" src/`) to confirm this is
 * the ONE non-test read site in the codebase. */
const DEV_SECRET_VAULT_ENV_VAR = 'GAMELIB_DEV_SECRET_VAULT'

/** File name — deliberately contains `dev-secret-vault` so it is obvious on sight in a
 * directory listing and cannot be mistaken for real application data (D-14/T-27-03's sibling
 * concern, applied to a file this project actively wants a developer to notice). Placed under
 * `paths.temp` (`os.tmpdir()`), NOT `userData` — this vault is disposable
 * gate-run scratch, never part of the persisted app profile. */
const VAULT_FILE_NAME = 'gamelib-dev-secret-vault.json'

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function vaultFilePath(paths: Pick<AppPaths, 'temp'>): string {
  return join(paths.temp, VAULT_FILE_NAME)
}

/** Re-asserts owner-only permissions on every call (guardrail, T-34.5-C4-41) — a mode set once
 * can be widened later by an unrelated tool, so this is not "set once at creation" but
 * "reasserted on every write". Throws on failure; callers decide what that means for them. */
function assertOwnerOnlyMode(path: string): void {
  chmodSync(path, 0o600)
  const mode = statSync(path).mode & 0o777
  if (mode !== 0o600) {
    throw new Error(
      `vault file mode is 0${mode.toString(8)} after chmod, expected 0600`
    )
  }
}

/** Creates the vault file (empty JSON object) if it does not already exist, with owner-only
 * permissions, and re-asserts that mode either way. Throws on any failure — the caller
 * (`createDevSecretVault`) treats a throw here as "refuse to build", per this module's own
 * header: "a vault that silently degrades to world-readable is the same class of defect as the
 * `safeStorage` stub." */
function ensureVaultFileCreated(path: string): void {
  if (!existsSync(path)) {
    writeFileSync(path, JSON.stringify({}), { mode: 0o600 })
  }
  assertOwnerOnlyMode(path)
}

/** The vault this boot selected (D-66.3-01: the boot selects it; nothing is swapped into a module-level registry here).
 * It holds only where the plaintext file is: the Steam refresh token and the Humble secrets are Rust's, which opens the
 * same file itself (`steam_secrets.rs`, `humble_secrets.rs`, `info_secrets.rs`). */
export interface DevSecretVault {
  readonly path: string
}

/**
 * Selects the dev-only plaintext secret vault, if and only if
 * every guardrail passes:
 *
 *   1. `process.env.GAMELIB_DEV_SECRET_VAULT === '1'` (exact match — guardrail (a)). Anything
 *      else, including unset/`'0'`/`'false'`, returns `null` and builds nothing.
 *   2. `isPackagedSidecar()` (imported, never re-derived — guardrail (c)) must resolve `false`.
 *      A `true` result, OR the call itself throwing, refuses installation — this function's own
 *      `try`/`catch` around the call inherits the SAME fail-closed direction
 *      `isPackagedSidecar()` already applies internally, so a caller that manages to make it
 *      throw (e.g. a test double) still cannot install.
 *   3. The vault file must be creatable (or already present) with owner-only `0o600`
 *      permissions. A failure here (guardrail, T-34.5-C4-41) also refuses installation.
 *
 * Returns the vault only when all three guardrails passed, otherwise `null` — the
 * `[bootstrap] secret stores: <keyring|dev-vault>` receipt line (`bootstrap.ts`) is keyed
 * directly off whether the boot holds a vault, so a caller can always tell which arm ran.
 */
export function createDevSecretVault(
  paths: Pick<AppPaths, 'temp'>
): DevSecretVault | null {
  if (process.env[DEV_SECRET_VAULT_ENV_VAR] !== '1') {
    return null
  }

  let packaged: boolean
  try {
    packaged = isPackagedSidecar()
  } catch (error) {
    // isPackagedSidecar() already fails closed (returns true) on its own internal errors — this
    // catch exists so that even a caller/test double that makes the IMPORTED reference itself
    // throw (rather than resolve true) still refuses, never installs. Same fail-closed direction,
    // one layer further out.
    logError(
      `[dev-secret-vault] REFUSED — could not determine build kind, failing closed: ${errorMessage(error)}`,
      LogPrefix.Backend
    )
    return null
  }

  if (packaged) {
    logError(
      `[dev-secret-vault] REFUSED — packaged build; ${DEV_SECRET_VAULT_ENV_VAR} ignored`,
      LogPrefix.Backend
    )
    return null
  }

  const path = vaultFilePath(paths)
  try {
    ensureVaultFileCreated(path)
  } catch (error) {
    logError(
      `[dev-secret-vault] REFUSED — could not create the vault file with owner-only permissions at ${path}: ${errorMessage(error)}`,
      LogPrefix.Backend
    )
    return null
  }

  logWarning(
    `[dev-secret-vault] INSTALLED — secrets are stored in PLAINTEXT at ${path} — NEVER use in production`,
    LogPrefix.Backend
  )

  return { path }
}
