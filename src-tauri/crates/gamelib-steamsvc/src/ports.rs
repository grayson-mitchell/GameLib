//! The seams the Phase 90 Rust plans implement or consume. Every method that can wait returns a boxed
//! future, so a port is a trait object and no new crate is needed.

use futures_util::future::BoxFuture;
use serde_json::Value;

/// A boxed, sendable future, the shape every async port method returns.
pub type PortFuture<'a, T> = BoxFuture<'a, T>;

/// The CM client. Each method is named after its rustInvoke channel minus the `steamcm_` prefix, so a
/// scripted port maps a call to a recorded `steamcm_<method>` entry 1:1. A reply is the facade's `Value`
/// (a CM failure is a typed `{ok:false, kind}`, never an `Err`); an `Err` is an infrastructure refusal such
/// as `steamcm:nested-runtime` or `steamcm:join`.
pub trait CmPort: Send + Sync + 'static {
    fn session_status(&self) -> PortFuture<'_, Result<Value, String>>;
}
