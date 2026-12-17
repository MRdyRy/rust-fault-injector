//! Request lifecycle: evaluate, apply fault, forward upstream.

use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, Response, StatusCode, header};
use bytes::Bytes;
use http_body_util::Full;
use rfi_core::eval::{Decision, MatchContext, evaluate};

use crate::headers::{join_upstream_uri, set_upstream_host, strip_hop_by_hop};
use crate::state::{ProxyState, SharedProxyState};

/// Adapter presenting one incoming request to the transport-agnostic domain.
struct RequestMatchContext<'a> {
    method: &'a Method,
    path: String,
    headers: &'a HeaderMap,
}

impl MatchContext for RequestMatchContext<'_> {
    fn method(&self) -> &str {
        self.method.as_str()
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn header_equals(&self, name: &str, value: &str) -> bool {
        // HeaderMap lookups are case-insensitive by specification; any of the
        // header's values matching exactly satisfies the predicate (D-010).
        self.headers.get_all(name).iter().any(|v| v == value)
    }
}

fn error_response(status: StatusCode, message: &str) -> Response<Body> {
    let body = format!("{{\"error\":\"{message}\"}}");
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap_or_else(|_| {
            Response::new(Body::from(
                "{\"error\":\"internal response build failure\"}",
            ))
        })
}

/// Fallback handler owning the whole proxied-request lifecycle.
pub async fn handle_proxy(
    State(state): State<SharedProxyState>,
    request: Request,
) -> Response<Body> {
    state.stats.record_total();

    let (parts, body) = request.into_parts();

    // One coherent snapshot; the read guard is released before any await.
    let snapshot = state.store.snapshot();
    let mut rng = state.store.next_rng();
    let ctx = RequestMatchContext {
        method: &parts.method,
        path: parts.uri.path().to_string(),
        headers: &parts.headers,
    };
    let decision = evaluate(&snapshot, &ctx, &mut rng);
    drop(ctx);

    // Execute faults before any upstream work: abort must never contact
    // upstream, and delay must precede forwarding.
    if let Decision::Abort {
        rule_id,
        status,
        body,
    } = &decision
    {
        state.stats.record_rule_hit(rule_id);
        state.stats.record_aborted();
        tracing::info!(rule = %rule_id, status = %status, "abort fault applied");
        let response_body = body
            .as_deref()
            .map(|text| Body::from(text.to_string()))
            .unwrap_or_else(Body::empty);
        return Response::builder()
            .status(StatusCode::from_u16(*status).unwrap_or(StatusCode::BAD_GATEWAY))
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(response_body)
            .unwrap_or_else(|_| {
                error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "failed to build abort response",
                )
            });
    }
    if let Decision::Delay { rule_id, delay_ms } = &decision {
        state.stats.record_rule_hit(rule_id);
        state.stats.record_delayed();
        tracing::info!(rule = %rule_id, delay_ms, "delay fault applied");
        // Asynchronous wait; no locks are held across this await.
        tokio::time::sleep(Duration::from_millis(*delay_ms)).await;
    } else {
        tracing::debug!(path = %parts.uri, "no fault selected; forwarding");
    }

    // Bound the buffered request body to keep allocation bounded.
    let body_bytes = match axum::body::to_bytes(body, state.max_body_bytes).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request body exceeds the configured limit",
            );
        }
    };

    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| "/".to_string());
    forward_upstream(
        &state,
        parts.method,
        &path_and_query,
        parts.headers,
        body_bytes,
    )
    .await
}

async fn forward_upstream(
    state: &ProxyState,
    method: Method,
    incoming_path_and_query: &str,
    mut out_headers: HeaderMap,
    body_bytes: Bytes,
) -> Response<Body> {
    let upstream_uri = match join_upstream_uri(&state.upstream, incoming_path_and_query) {
        Ok(uri) => uri,
        Err(_) => return error_response(StatusCode::BAD_GATEWAY, "failed to build upstream uri"),
    };

    strip_hop_by_hop(&mut out_headers);
    set_upstream_host(&mut out_headers, &state.upstream);

    let out = http::Request::builder()
        .method(method)
        .uri(upstream_uri)
        .version(http::Version::HTTP_11)
        .body(Full::new(body_bytes));
    let mut out = match out {
        Ok(request) => request,
        Err(_) => {
            return error_response(StatusCode::BAD_GATEWAY, "failed to build upstream request");
        }
    };
    *out.headers_mut() = out_headers;

    let upstream_result =
        match tokio::time::timeout(state.upstream_timeout, state.client.request(out)).await {
            Ok(result) => result,
            Err(_) => {
                return error_response(StatusCode::GATEWAY_TIMEOUT, "upstream request timed out");
            }
        };

    match upstream_result {
        Ok(response) => {
            // Count as passed only once the request reached upstream.
            state.stats.record_passed();
            upstream_response_to_axum(response)
        }
        Err(_) => error_response(StatusCode::BAD_GATEWAY, "upstream request failed"),
    }
}

fn upstream_response_to_axum(response: http::Response<hyper::body::Incoming>) -> Response<Body> {
    let (mut parts, incoming) = response.into_parts();
    strip_hop_by_hop(&mut parts.headers);
    let out = Response::builder()
        .status(parts.status)
        .body(Body::new(incoming));
    match out {
        Ok(mut response) => {
            *response.headers_mut() = std::mem::take(&mut parts.headers);
            response
        }
        Err(_) => error_response(
            StatusCode::BAD_GATEWAY,
            "failed to forward upstream response",
        ),
    }
}
