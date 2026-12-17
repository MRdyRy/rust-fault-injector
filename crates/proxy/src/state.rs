//! Shared proxy state wiring.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::Uri;
use http_body_util::Full;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;

use rfi_core::{RuleStore, StatsRegistry};

/// Pooled HTTP/1.1 client used for upstream forwarding and health probes.
pub type HttpClient = Client<HttpConnector, Full<Bytes>>;

/// Cloneable proxy state shared by all request handlers.
#[derive(Clone)]
pub struct ProxyState {
    pub store: Arc<RuleStore>,
    pub stats: Arc<StatsRegistry>,
    pub client: HttpClient,
    pub upstream: Uri,
    /// Bound for buffered request bodies; larger requests receive `413`.
    pub max_body_bytes: usize,
    /// Overall bound for one upstream round trip.
    pub upstream_timeout: Duration,
}

pub type SharedProxyState = Arc<ProxyState>;

/// Construct a state with a default Hyper client and connector.
pub fn shared_state(
    store: Arc<RuleStore>,
    stats: Arc<StatsRegistry>,
    upstream: Uri,
    max_body_bytes: usize,
    upstream_timeout: Duration,
) -> SharedProxyState {
    use hyper_util::rt::TokioExecutor;

    let client = Client::builder(TokioExecutor::new()).build_http();
    Arc::new(ProxyState {
        store,
        stats,
        client,
        upstream,
        max_body_bytes,
        upstream_timeout,
    })
}
