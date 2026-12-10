//! The helper's wire ops (96-13): the quit dialog's bridged-session question, `steambridge_helper_hosting`.
//!
//! Both ops read the helper context's one registry ([`super::current`]), so they answer `steambridge:not-ready`
//! before the shell's boot installed it. They run behind [`crate::ops::dispatch`], which holds the `steambridge`
//! registrant and answers `steambridge:shutting-down` once shutdown began, so nothing here registers again.
//! Nothing here logs an argument or a path (T-28-04).

use serde_json::{json, Value};

use crate::ops::NOT_READY;

/// The op: whether any helper is registered.
pub const HELPER_HOSTING_OP: &str = "steambridge_helper_hosting";

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// `steambridge_helper_hosting`: answers `{ hosting }`, `true` while any helper is registered (the TypeScript
/// `hasLive()`, the quit dialog's `isBridgeHosting`, SC3, D-07). It takes no argument: any argument at all answers
/// `steambridge_helper_hosting:bad-args`. Before the helper context is installed it answers `steambridge:not-ready`.
pub fn hosting_op(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(bad_args(HELPER_HOSTING_OP));
    }
    let ctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    Ok(json!({ "hosting": ctx.registry.has_live() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::registry::Entry;
    use crate::helper::secret::new_secret;
    use crate::helper::test_ports::{helper_ctx, ScriptedSpawner};
    use crate::helper::{install_for_test, reset_for_test, SLOT_TURN};
    use std::path::Path;
    use std::sync::Arc;

    fn entry(app_id: &str) -> Arc<Entry> {
        Arc::new(Entry::new(app_id, false, new_secret().unwrap()))
    }

    #[test]
    fn hosting_before_the_boot_answers_not_ready() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert_eq!(hosting_op(&[]), Err(NOT_READY.to_string()));
    }

    #[test]
    fn any_argument_at_all_is_bad_args_even_before_the_boot() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let bad = Err("steambridge_helper_hosting:bad-args".to_string());
        assert_eq!(hosting_op(&[json!({})]), bad);
        assert_eq!(hosting_op(&[Value::Null]), bad);
        assert_eq!(hosting_op(&[json!(1), json!(2)]), bad);
    }

    #[test]
    fn hosting_follows_the_registry() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = Arc::new(helper_ctx(ScriptedSpawner::new(), Path::new("/state")));
        install_for_test(ctx.clone());
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        ctx.registry.insert_if_absent("206060", || entry("206060"));
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": true })));
        assert!(ctx.registry.stop("206060"));
        assert_eq!(hosting_op(&[]), Ok(json!({ "hosting": false })));
        reset_for_test();
    }
}
