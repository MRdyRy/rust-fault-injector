//! REST control plane: health, rules, and stats.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use bytes::Bytes;
use http_body_util::Full;
use serde::Deserialize;
use serde_json::json;

use rfi_core::rule::{RuleSetInput, ValidatedRuleset};
use rfi_proxy::state::{ProxyState, SharedProxyState};

/// Control-plane state: reuses the shared proxy state (store, stats, client,
/// upstream) so both planes always observe the same rule snapshot.
#[derive(Clone)]
pub struct ControlState {
    proxy: SharedProxyState,
    probe_timeout: Duration,
}

impl ControlState {
    pub fn new(proxy: SharedProxyState, probe_timeout: Duration) -> Self {
        Self {
            proxy,
            probe_timeout,
        }
    }
}

pub type SharedControlState = Arc<ControlState>;

#[derive(Debug, Default, Deserialize)]
struct HealthQuery {
    upstream: Option<String>,
}

/// Build the control-plane router.
pub fn control_router(state: SharedControlState) -> axum::Router {
    axum::Router::new()
        .route("/health", axum::routing::get(health))
        .route("/rules", axum::routing::get(get_rules).post(post_rules))
        .route("/stats", axum::routing::get(get_stats))
        .with_state(state)
}

async fn health(
    State(state): State<SharedControlState>,
    Query(query): Query<HealthQuery>,
) -> Response {
    // Liveness is always local; the upstream probe is opt-in and bounded.
    let wants_probe = matches!(
        query.upstream.as_deref(),
        Some("true") | Some("1") | Some("yes")
    );
    if !wants_probe {
        return (StatusCode::OK, Json(json!({ "status": "ok" }))).into_response();
    }

    let upstream_state = match probe_upstream(&state.proxy, state.probe_timeout).await {
        true => "reachable",
        false => "unreachable",
    };
    (
        StatusCode::OK,
        Json(json!({ "status": "ok", "upstream": upstream_state })),
    )
        .into_response()
}

async fn probe_upstream(state: &ProxyState, timeout: Duration) -> bool {
    let mut parts = http::uri::Parts::default();
    parts.scheme = state.upstream.scheme().cloned();
    parts.authority = state.upstream.authority().cloned();
    parts.path_and_query = Some("/".parse().expect("static path"));
    let Ok(uri) = http::Uri::from_parts(parts) else {
        return false;
    };
    let request = match http::Request::builder()
        .method(http::Method::HEAD)
        .uri(uri)
        .body(Full::new(Bytes::new()))
    {
        Ok(request) => request,
        Err(_) => return false,
    };
    matches!(
        tokio::time::timeout(timeout, state.client.request(request)).await,
        Ok(Ok(_))
    )
}

async fn get_rules(State(state): State<SharedControlState>) -> Response {
    let snapshot = state.proxy.store.snapshot();
    let ordered = snapshot.declaration_order();
    let rules: Vec<&rfi_core::rule::Rule> = ordered.iter().map(|rule| rule.as_ref()).collect();
    (StatusCode::OK, Json(json!({ "rules": rules }))).into_response()
}

async fn post_rules(
    State(state): State<SharedControlState>,
    axum::Json(payload): axum::Json<RuleSetInput>,
) -> Response {
    // Validate the complete candidate set before publication; any failure
    // keeps the previous snapshot active (no partial application).
    match ValidatedRuleset::validate(&payload) {
        Ok(next) => {
            state.proxy.store.replace(next);
            tracing::info!(count = payload.rules.len(), "rule set replaced");
            (
                StatusCode::OK,
                Json(json!({ "status": "ok", "count": payload.rules.len() })),
            )
                .into_response()
        }
        Err(problems) => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "invalid rule set",
                "details": problems,
            })),
        )
            .into_response(),
    }
}

async fn get_stats(State(state): State<SharedControlState>) -> Response {
    let snapshot = state.proxy.stats.snapshot();
    (StatusCode::OK, Json(snapshot)).into_response()
}
