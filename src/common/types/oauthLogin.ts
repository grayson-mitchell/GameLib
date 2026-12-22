/**
 * Shared types for the OAuth login-capture channel (Phase 34.4.1 Plan 09, D-04, REQ-34.4.1-08).
 *
 * `oauthCaptureLogin` is a native `app-shell` invoke since 98.4-10 (`src-tauri/src/oauth_native.rs`, over `gamelib_app::oauth_capture`);
 * the TypeScript capture that used to own these shapes is deleted. They live here, in `common/types/`, because
 * `common/types/ipc/native.ts` (the renderer-facing signature) and the frontend hook `useTauriOAuthLogin` both read them, and the import
 * direction is always common -> backend/frontend. The Rust `Outcome::to_json` is the producer. It answers `captured`, `cancelled`, `timeout`
 * and `error`. The TypeScript capture also sent `unsupported` when the login-window seam was absent; there is no seam now, so 98.4-13
 * dropped the member and `useTauriOAuthLogin`'s branch for it.
 */

export type OAuthRunner = 'legendary' | 'gog' | 'nile'

export type OAuthCaptureOutcome =
  | {
      status: 'captured'
      runner: OAuthRunner
      code: string | null
      redirectUrl: string
    }
  | { status: 'cancelled' }
  | { status: 'timeout' }
  | { status: 'error'; message: string }
