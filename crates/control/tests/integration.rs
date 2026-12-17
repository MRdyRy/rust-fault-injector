//! Integration tests: real local HTTP servers, no external services.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use serde_json::{Value, json};

use rfi_control::api::{ControlState, control_router};
use rfi_core::rule::{Action, Rule, RuleMatch, RuleSetInput, ValidatedRuleset};
use rfi_core::{RuleStore, StatsRegistry};
use rfi_proxy::state::shared_state;

type HttpClient = Client<HttpConnector, Full<Bytes>>;

const MAX_TEST_BODY: usize = 1024 * 1024;

#[derive(Debug, Clone)]
struct Captured {
    method: String,
    path_and_query: String,
    headers: BTreeMap<String, String>,
    body: String,
}

#[derive(Default)]
struct UpstreamCapture {
    hits: AtomicU64,
    last: Mutex<Option<Captured>>,
}

async fn capture_upstream(
    State(capture): State<Arc<UpstreamCapture>>,
    request: Request,
) -> axum::response::Response {
    capture.hits.fetch_add(1, Ordering::Relaxed);
    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, MAX_TEST_BODY)
        .await
        .unwrap_or_default();
    let mut headers = BTreeMap::new();
    for (name, value) in parts.headers.iter() {
        headers.insert(
            name.to_string(),
            String::from_utf8_lossy(value.as_bytes()).into_owned(),
        );
    }
    let captured = Captured {
        method: parts.method.to_string(),
        path_and_query: parts
            .uri
            .path_and_query()
            .map(|pq| pq.as_str().to_string())
            .unwrap_or_default(),
        headers,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    };
    *capture.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(captured);
    (StatusCode::OK, [("x-upstream", "yes")], "upstream-ok").into_response()
}

async fn spawn_server(app: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral listener");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("server run");
    });
    format!("http://{addr}")
}

/// Spawn one in-process upstream that records every request it receives.
async fn spawn_upstream() -> (Arc<UpstreamCapture>, String) {
    let capture = Arc::new(UpstreamCapture::default());
    let app = axum::Router::new()
        .fallback(capture_upstream)
        .with_state(capture.clone());
    let base = spawn_server(app).await;
    (capture, base)
}

struct Fixture {
    proxy_base: String,
    control_base: String,
    upstream_capture: Arc<UpstreamCapture>,
    client: HttpClient,
}

fn rule(id: &str, priority: i64, probability: f64, r#match: RuleMatch, action: Action) -> Rule {
    Rule {
        id: id.to_string(),
        name: None,
        enabled: true,
        priority,
        probability,
        r#match,
        action,
        decl_index: 0,
    }
}

fn match_all() -> RuleMatch {
    RuleMatch::default()
}

fn path_exact(path: &str) -> RuleMatch {
    RuleMatch {
        path_exact: Some(path.to_string()),
        ..Default::default()
    }
}

fn prefix(path: &str) -> RuleMatch {
    RuleMatch {
        path_prefix: Some(path.to_string()),
        ..Default::default()
    }
}

fn delay(fixed_ms: u64, jitter_ms: u64) -> Action {
    Action::Delay {
        fixed_ms,
        jitter_ms,
    }
}

fn abort(status: u16, body: Option<&str>) -> Action {
    Action::AbortHttp {
        status,
        body: body.map(str::to_string),
    }
}

/// Build a proxy + control plane pair pointed at an already-running upstream.
async fn fixture_against(
    rules: Vec<Rule>,
    upstream_uri: &str,
    max_body: usize,
    upstream_capture: Arc<UpstreamCapture>,
) -> Fixture {
    let validated =
        ValidatedRuleset::validate(&RuleSetInput { rules }).expect("fixture rules valid");
    let store = Arc::new(RuleStore::new(validated, 0));
    let stats = Arc::new(StatsRegistry::new());
    let upstream: http::Uri = upstream_uri.parse().expect("valid upstream uri");
    let proxy_state = shared_state(store, stats, upstream, max_body, Duration::from_secs(5));

    let proxy_base = spawn_server(rfi_proxy::router(proxy_state.clone())).await;
    let control_state = Arc::new(ControlState::new(
        proxy_state.clone(),
        Duration::from_millis(750),
    ));
    let control_base = spawn_server(control_router(control_state)).await;

    let client = Client::builder(TokioExecutor::new()).build_http();
    Fixture {
        proxy_base,
        control_base,
        upstream_capture,
        client,
    }
}

async fn fixture_with_rules(rules: Vec<Rule>) -> Fixture {
    let (capture, upstream_base) = spawn_upstream().await;
    fixture_against(rules, &upstream_base, MAX_TEST_BODY, capture).await
}

impl Fixture {
    async fn proxy(
        &self,
        method: &str,
        path_and_query: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (StatusCode, HeaderMap, String) {
        send(
            &self.client,
            &self.proxy_base,
            method,
            path_and_query,
            headers,
            body,
        )
        .await
    }

    async fn control_json(&self, path_and_query: &str) -> Value {
        let (_, _, body) = send(
            &self.client,
            &self.control_base,
            "GET",
            path_and_query,
            &[],
            "",
        )
        .await;
        serde_json::from_str(&body).expect("control endpoint returns json")
    }

    async fn post_rules(&self, payload: &Value) -> (StatusCode, Value) {
        let uri = format!("{}/rules", self.control_base);
        let request = http::Request::builder()
            .method(http::Method::POST)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Full::new(Bytes::from(payload.to_string())))
            .expect("build control request");
        let response = self.client.request(request).await.expect("control request");
        let status = response.status();
        let (_, _, body) = finish(response).await;
        (
            status,
            serde_json::from_str(&body).expect("control response json"),
        )
    }

    fn upstream_hits(&self) -> u64 {
        self.upstream_capture.hits.load(Ordering::Relaxed)
    }

    fn last_captured(&self) -> Captured {
        self.upstream_capture
            .last
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .expect("upstream captured a request")
    }
}

async fn send(
    client: &HttpClient,
    base: &str,
    method: &str,
    path_and_query: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, HeaderMap, String) {
    let uri = format!("{base}{path_and_query}");
    let mut builder = http::Request::builder()
        .method(http::Method::from_bytes(method.as_bytes()).expect("method"))
        .uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = builder
        .body(Full::new(Bytes::from(body.to_string())))
        .expect("build request");
    let response = client.request(request).await.expect("request succeeds");
    finish(response).await
}

async fn finish(
    response: http::Response<hyper::body::Incoming>,
) -> (StatusCode, HeaderMap, String) {
    let status = response.status();
    let headers = response.headers().clone();
    let (_, body) = response.into_parts();
    let collected = body.collect().await.expect("collect body").to_bytes();
    (
        status,
        headers,
        String::from_utf8_lossy(&collected).into_owned(),
    )
}

#[tokio::test]
async fn forwards_method_path_query_headers_and_body() {
    let fixture = fixture_with_rules(vec![]).await;
    let (status, headers, body) = fixture
        .proxy(
            "POST",
            "/api/x?y=1&z=2",
            &[
                ("x-custom", "v"),
                ("connection", "x-nominated, close"),
                ("x-nominated", "secret"),
            ],
            "hello-body",
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "upstream-ok");
    assert_eq!(headers.get("x-upstream").unwrap(), "yes");
    assert_eq!(fixture.upstream_hits(), 1);

    let captured = fixture.last_captured();
    assert_eq!(captured.method, "POST");
    assert_eq!(captured.path_and_query, "/api/x?y=1&z=2");
    assert_eq!(captured.body, "hello-body");
    assert_eq!(
        captured.headers.get("x-custom").map(String::as_str),
        Some("v")
    );
    // Hop-by-hop and Connection-nominated headers must not reach upstream.
    assert!(!captured.headers.contains_key("x-nominated"));
    assert!(!captured.headers.contains_key("connection"));
    assert!(!captured.headers.contains_key("transfer-encoding"));
}

#[tokio::test]
async fn upstream_base_path_is_joined_before_incoming_path() {
    let (capture, upstream_base) = spawn_upstream().await;
    let fixture = fixture_against(
        vec![],
        &format!("{upstream_base}/base"),
        MAX_TEST_BODY,
        capture,
    )
    .await;
    let (status, _, _) = fixture.proxy("GET", "/things?q=7", &[], "").await;
    assert_eq!(status, StatusCode::OK);
    let captured = fixture.last_captured();
    assert_eq!(captured.path_and_query, "/base/things?q=7");
}

#[tokio::test]
async fn delay_waits_then_forwards_and_counts_passed() {
    let fixture =
        fixture_with_rules(vec![rule("delay-all", 10, 1.0, match_all(), delay(100, 0))]).await;

    let started = Instant::now();
    let (status, _, body) = fixture.proxy("GET", "/", &[], "").await;
    let elapsed = started.elapsed();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "upstream-ok");
    assert!(
        elapsed >= Duration::from_millis(90),
        "delay not applied: {elapsed:?}"
    );
    assert_eq!(fixture.upstream_hits(), 1);

    let stats = fixture.control_json("/stats").await;
    assert_eq!(stats["total"], json!(1));
    assert_eq!(stats["passed"], json!(1));
    assert_eq!(stats["delayed"], json!(1));
    assert_eq!(stats["aborted"], json!(0));
    assert_eq!(stats["per_rule_hits"]["delay-all"], json!(1));
}

#[tokio::test]
async fn abort_returns_status_body_without_contacting_upstream() {
    let fixture = fixture_with_rules(vec![rule(
        "abort-maintenance",
        10,
        1.0,
        path_exact("/maintenance"),
        abort(503, Some("Injected service unavailable")),
    )])
    .await;

    let (status, _, body) = fixture.proxy("GET", "/maintenance", &[], "").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body, "Injected service unavailable");
    // Proof that abort never contacts upstream.
    assert_eq!(fixture.upstream_hits(), 0);

    // Non-matching requests still forward.
    let (status, _, _) = fixture.proxy("GET", "/other", &[], "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fixture.upstream_hits(), 1);

    let stats = fixture.control_json("/stats").await;
    assert_eq!(stats["aborted"], json!(1));
    assert_eq!(stats["passed"], json!(1));
    assert_eq!(stats["per_rule_hits"]["abort-maintenance"], json!(1));
}

#[tokio::test]
async fn post_rules_changes_behavior_without_restart() {
    let fixture = fixture_with_rules(vec![rule(
        "abort-all",
        5,
        1.0,
        match_all(),
        abort(503, None),
    )])
    .await;

    let (status, _, _) = fixture.proxy("GET", "/", &[], "").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    let replacement = rule("delay-all", 1, 1.0, match_all(), delay(0, 0));
    let payload = json!({ "rules": [serde_json::to_value(&replacement).unwrap()] });
    let (status, response) = fixture.post_rules(&payload).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(response["count"], json!(1));

    // Live update visible to subsequent requests without restart.
    let (status, _, body) = fixture.proxy("GET", "/", &[], "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "upstream-ok");

    let rules = fixture.control_json("/rules").await;
    assert_eq!(rules["rules"].as_array().map(Vec::len), Some(1));
    assert_eq!(rules["rules"][0]["id"], json!("delay-all"));
}

#[tokio::test]
async fn invalid_post_rules_preserves_previous_set() {
    let fixture = fixture_with_rules(vec![rule(
        "abort-all",
        5,
        1.0,
        match_all(),
        abort(503, None),
    )])
    .await;

    // Duplicate ids and an out-of-range probability must be rejected.
    let bad_payload = json!({
        "rules": [
            serde_json::to_value(rule("dup", 1, 1.0, match_all(), delay(0, 0))).unwrap(),
            serde_json::to_value(rule("dup", 2, 1.0, match_all(), delay(0, 0))).unwrap(),
            serde_json::to_value(rule("bad-prob", 3, 1.5, match_all(), delay(0, 0))).unwrap(),
        ]
    });
    let (status, response) = fixture.post_rules(&bad_payload).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(response["error"], json!("invalid rule set"));
    assert!(
        response["details"]
            .as_array()
            .is_some_and(|d| !d.is_empty())
    );

    // Prior rule set stays active, in listing and in behavior.
    let rules = fixture.control_json("/rules").await;
    assert_eq!(rules["rules"][0]["id"], json!("abort-all"));
    let (status, _, _) = fixture.proxy("GET", "/", &[], "").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn stats_counters_follow_confirmed_semantics() {
    let fixture = fixture_with_rules(vec![
        rule(
            "abort-m",
            10,
            1.0,
            path_exact("/maintenance"),
            abort(503, None),
        ),
        rule("delay-slow", 5, 1.0, prefix("/slow"), delay(0, 0)),
    ])
    .await;

    // Sequence: one passthrough, one abort, one delayed-then-forwarded.
    let (ok, _, _) = fixture.proxy("GET", "/plain", &[], "").await;
    let (aborted, _, _) = fixture.proxy("GET", "/maintenance", &[], "").await;
    let (delayed, _, _) = fixture.proxy("GET", "/slow/path", &[], "").await;
    assert_eq!(ok, StatusCode::OK);
    assert_eq!(aborted, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(delayed, StatusCode::OK);

    let stats = fixture.control_json("/stats").await;
    assert_eq!(stats["total"], json!(3));
    assert_eq!(stats["passed"], json!(2)); // passthrough + delayed forward
    assert_eq!(stats["delayed"], json!(1));
    assert_eq!(stats["aborted"], json!(1));
    assert_eq!(stats["per_rule_hits"]["abort-m"], json!(1));
    assert_eq!(stats["per_rule_hits"]["delay-slow"], json!(1));
}

#[tokio::test]
async fn health_is_local_and_upstream_probe_is_opt_in() {
    let fixture = fixture_with_rules(vec![]).await;

    let health = fixture.control_json("/health").await;
    assert_eq!(health["status"], json!("ok"));
    assert!(health.get("upstream").is_none());

    let probed = fixture.control_json("/health?upstream=true").await;
    assert_eq!(probed["status"], json!("ok"));
    assert_eq!(probed["upstream"], json!("reachable"));
}

#[tokio::test]
async fn oversized_request_body_receives_413() {
    let (capture, upstream_base) = spawn_upstream().await;
    let fixture = fixture_against(vec![], &upstream_base, 8, capture).await;
    let (status, _, _) = fixture.proxy("POST", "/big", &[], "0123456789abcdef").await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(fixture.upstream_hits(), 0);
}

#[tokio::test]
async fn probability_half_selection_is_statistically_consistent() {
    let fixture =
        fixture_with_rules(vec![rule("half-delay", 10, 0.5, match_all(), delay(0, 0))]).await;

    for _ in 0..1_000 {
        let (status, _, _) = fixture.proxy("GET", "/", &[], "").await;
        assert_eq!(status, StatusCode::OK);
    }

    let stats = fixture.control_json("/stats").await;
    let hits = stats["per_rule_hits"]["half-delay"]
        .as_u64()
        .expect("hit count present");
    // Deterministic seed makes this stable; the band matches the statistical
    // acceptance criterion applied to the proxy-level path.
    assert!(
        (400..=600).contains(&hits),
        "selection count {hits} outside the 40%-60% sanity band"
    );
    assert_eq!(stats["total"], json!(1_000));
    assert_eq!(stats["passed"], json!(1_000)); // selected delays still forward
    assert_eq!(stats["delayed"], json!(hits));
}
