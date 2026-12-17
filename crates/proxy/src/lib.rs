//! HTTP data plane: forwards requests upstream while applying faults.

pub mod forward;
pub mod headers;
pub mod state;

pub use state::{ProxyState, SharedProxyState};

use crate::forward::handle_proxy;

/// Build the proxy router. Every method and path is handled by the fallback
/// forwarding handler.
pub fn router(state: SharedProxyState) -> axum::Router {
    axum::Router::new().fallback(handle_proxy).with_state(state)
}
