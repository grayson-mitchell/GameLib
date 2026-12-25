//! `GOGUser.login` (`gog/user.ts` 160-231) and its `authGOG` channel guard (`runnerAuthFlowRegistration.ts` 222-230) in Rust
//! (92-17, D-20): the authorization code the login window returned is handed to `gogdl auth --code <code>`, and a completed
//! exchange signs the user in.
//!
//! The order, as the TS has it and `golden/auth` pins: the guard (a code that is not a non-empty string is a warning and
//! `{status: "error"}` before any runner call), `Logging using GOG credentials`, the `gog_store` folder made privately (0700 on unix), the run (abort id `gogdl-auth`, the `gogAuth`
//! log sanitizer), the parse, then on success `Login Successful`, the config store (`isLoggedIn` true, `expired` removed), the
//! `signedIn` frame (the TS `noteSignInSucceeded('gog')`), the credential cache seeded from the exchange's own stdout, and the
//! user details read with the fresh token so no second `gogdl auth` is spawned.
//!
//! The code is a credential (T-92-82). It is one argv element after `--code` behind a [`Secret`], never shell-joined; the
//! runner's own log redacts it; and no line this module logs, no answer and no error carries it. The exchange's stdout is a
//! token-exchange object, so a parse failure logs its length and nothing else (T-92-83, delta
//! `gog-login-parse-failure-logs-length-only`).
//!
//! **Where Rust is stricter than the TS (no golden covers either).** A sign-in folder that cannot be made is a logged
//! `{status: "error"}` with no run, because gogdl does not create it. A run that cannot start (no gogdl binary, a refused
//! option) is a logged `{status: "error"}`, where the TS rejected the channel handler. An exchange gogdl accepted that holds no
//! access token (`null`, `{}`, a list) is refused before any store changes: the TS set `isLoggedIn`, sent its note and then threw
//! on `null`, leaving a signed-in flag with no session.

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::atomic::create_dir_private;
use gamelib_store::json::Json;
use serde::Serialize;
use serde_json::Value;

use super::credentials;
use super::frame::{send_sign_in_change, GogSignInChange};
use super::user::{self, GivenCredentials, UserData};
use crate::command::{GogdlCommand, Secret};
use crate::ctx::GogCtx;
use crate::parse::output::{self, Login};
use crate::runner::{run_gogdl, RunOptions};
use crate::stores::{store, GogStore};

/// The abort id of the `auth --code` run (the renderer's cancel and the app's quit path end it by this id).
pub const LOGIN_ABORT_ID: &str = "gogdl-auth";

/// `{ status: 'done' | 'error' }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginStatus {
    Done,
    Error,
}

/// What the TS answered: `status` and, for a completed sign-in whose account could be read, the account. `data` is absent
/// where the TS had `undefined`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginOutcome {
    pub status: LoginStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<UserData>,
}

impl LoginOutcome {
    fn error() -> LoginOutcome {
        LoginOutcome {
            status: LoginStatus::Error,
            data: None,
        }
    }
}

fn log(ctx: &GogCtx, prefix: Prefix, level: Level, message: &str) {
    ctx.launch.log_sink.general(prefix, level, message);
}

/// Signs in with the authorization `code` the login window returned. `code` is whatever the caller sent: only a non-empty
/// string is a code. `host` is the runner host the shell or the CLI hands every runner op. Never fails: every failure is
/// `{ status: error }` after at most one fixed log line.
pub async fn login(ctx: &GogCtx, host: &RunnerHost, code: &Value) -> LoginOutcome {
    // `typeof code !== 'string' || code.length === 0`: refused without a runner call, and the payload is never logged.
    let Some(code) = code.as_str().filter(|code| !code.is_empty()) else {
        log(
            ctx,
            Prefix::Backend,
            Level::Warning,
            "[runnerAuthFlowRegistration] authGOG rejected: code must be a non-empty string",
        );
        return LoginOutcome::error();
    };

    let _registrant = ctx.shutdown().register("gog-login");
    log(
        ctx,
        Prefix::Gog,
        Level::Info,
        "Logging using GOG credentials",
    );

    // gogdl opens `auth.json` with a plain write and makes no folder, and nothing else makes `gog_store` before the first sign-in.
    // Private at creation: the folder is what keeps other local users away from the tokens gogdl writes with the umask's mode.
    if create_dir_private(&ctx.paths.store_dir).is_err() {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "GOG login: the sign-in folder could not be created",
        );
        return LoginOutcome::error();
    }

    let command = GogdlCommand::AuthCode {
        code: Secret::new(code),
    };
    let options = RunOptions {
        abort_id: Some(LOGIN_ABORT_ID.to_string()),
        ..RunOptions::default()
    };
    let res = match run_gogdl(ctx, &command, options, host, std::sync::Arc::new(NullSink)).await {
        Ok(res) => res,
        // The run could not start: the text is the runner's fixed one, never a path or an argument.
        Err(error) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Error,
                &format!("GOG login could not run gogdl: {}", error.text()),
            );
            return LoginOutcome::error();
        }
    };

    let data = match output::login(&res.stdout) {
        Login::GogdlError => return LoginOutcome::error(),
        // The stdout IS the token exchange response: only its length is logged (T-92-83).
        Login::Unparsed(failure) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Error,
                &format!(
                    "GOG login failed to parse std output from gogdl. stdoutLength: {}",
                    failure.utf16_len
                ),
            );
            return LoginOutcome::error();
        }
        Login::Accepted(data) => data,
    };
    let Some(access_token) = data.text_field("access_token").filter(|t| !t.is_empty()) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "GOG login: gogdl answered without credentials",
        );
        return LoginOutcome::error();
    };
    let given = GivenCredentials {
        access_token: access_token.to_string(),
        // No id: `user_details` says so and stores nothing, as in the TS.
        user_id: data.text_field("user_id").unwrap_or_default().to_string(),
    };

    log(ctx, Prefix::Gog, Level::Info, "Login Successful");
    // A completed sign-in proves the session, so the expiry flag clears.
    let signed_in = store(ctx, GogStore::Config).is_ok_and(|config| {
        config.set("isLoggedIn", Json::Bool(true)).is_ok() && config.remove("expired").is_ok()
    });
    if !signed_in {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "GOG login: the config store could not be written",
        );
        return LoginOutcome::error();
    }
    send_sign_in_change(ctx, GogSignInChange::SignedIn);
    // Seeded from this exchange's own stdout: the next `getCredentials` spawns no `gogdl auth`.
    credentials::seed_from_login(ctx, &data);
    // The fresh token goes straight through, so reading the account spawns no second `gogdl auth` either.
    let details = user::user_details(ctx, host, Some(&given)).await;
    LoginOutcome {
        status: LoginStatus::Done,
        data: details,
    }
}
