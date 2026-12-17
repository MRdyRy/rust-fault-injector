//! Hop-by-hop header policy and upstream URI joining.

use http::Uri;
use http::header::{HeaderMap, HeaderName, HeaderValue};

/// Headers that must never be forwarded in either direction.
const HOP_BY_HOP: [&str; 8] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Remove hop-by-hop headers and every token nominated by a present
/// `Connection` header from `headers` in place.
pub fn strip_hop_by_hop(headers: &mut HeaderMap) {
    let mut nominated: Vec<HeaderName> = Vec::new();
    for value in headers.get_all("connection").iter() {
        if let Ok(text) = value.to_str() {
            for token in text.split(',') {
                let token = token.trim();
                if token.is_empty() {
                    continue;
                }
                if let Ok(name) = HeaderName::from_bytes(token.as_bytes()) {
                    nominated.push(name);
                }
            }
        }
    }

    for name in HOP_BY_HOP {
        headers.remove(name);
    }
    for name in nominated {
        headers.remove(&name);
    }
}

/// Replace the `host` header with the upstream authority (standard
/// reverse-proxy behavior: the caller's host semantics do not leak upstream).
pub fn set_upstream_host(headers: &mut HeaderMap, upstream: &Uri) {
    headers.remove(http::header::HOST);
    if let Some(authority) = upstream.authority()
        && let Ok(value) = HeaderValue::from_str(authority.as_str())
    {
        headers.insert(http::header::HOST, value);
    }
}

/// Join the upstream base path with the incoming path-and-query.
///
/// Confirmed semantics (D-008): the upstream origin may carry a base path;
/// its trailing `/` is trimmed, and the incoming path-and-query is appended
/// with a leading `/` ensured. Query strings are preserved verbatim.
pub fn join_upstream_uri(upstream: &Uri, incoming_path_and_query: &str) -> Result<Uri, String> {
    let base_path = upstream.path();
    let base = base_path.trim_end_matches('/');

    let incoming = if incoming_path_and_query.starts_with('/') {
        incoming_path_and_query.to_string()
    } else {
        format!("/{incoming_path_and_query}")
    };

    let joined = if base.is_empty() {
        incoming
    } else {
        format!("{base}{incoming}")
    };

    let mut parts = http::uri::Parts::default();
    parts.scheme = upstream.scheme().cloned();
    parts.authority = upstream.authority().cloned();
    parts.path_and_query = Some(
        joined
            .parse::<http::uri::PathAndQuery>()
            .map_err(|e| format!("invalid joined path-and-query {joined:?}: {e}"))?,
    );
    Uri::from_parts(parts).map_err(|e| format!("invalid upstream uri parts: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(s: &str) -> Uri {
        s.parse().expect("valid test uri")
    }

    #[test]
    fn strips_standard_hop_by_hop_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("connection", "close".parse().unwrap());
        headers.insert("keep-alive", "timeout=5".parse().unwrap());
        headers.insert("transfer-encoding", "chunked".parse().unwrap());
        headers.insert("x-custom", "keep".parse().unwrap());
        strip_hop_by_hop(&mut headers);
        assert!(headers.get("connection").is_none());
        assert!(headers.get("keep-alive").is_none());
        assert!(headers.get("transfer-encoding").is_none());
        assert_eq!(headers.get("x-custom").unwrap(), "keep");
    }

    #[test]
    fn strips_connection_nominated_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("connection", "x-secret-token, close".parse().unwrap());
        headers.insert("x-secret-token", "v".parse().unwrap());
        headers.insert("x-keep", "v".parse().unwrap());
        strip_hop_by_hop(&mut headers);
        assert!(headers.get("x-secret-token").is_none());
        assert!(headers.get("x-keep").is_some());
    }

    #[test]
    fn joins_origin_without_base_path() {
        let upstream = uri("http://upstream.example");
        let joined = join_upstream_uri(&upstream, "/api/x?y=1").unwrap();
        assert_eq!(joined.path_and_query().unwrap().as_str(), "/api/x?y=1");
        assert_eq!(joined.authority().unwrap().as_str(), "upstream.example");
    }

    #[test]
    fn joins_origin_with_base_path_and_root_request() {
        let upstream = uri("http://upstream.example/base/");
        assert_eq!(
            join_upstream_uri(&upstream, "/things?q=2")
                .unwrap()
                .path_and_query()
                .unwrap()
                .as_str(),
            "/base/things?q=2"
        );
        assert_eq!(
            join_upstream_uri(&upstream, "/")
                .unwrap()
                .path_and_query()
                .unwrap()
                .as_str(),
            "/base/"
        );
        assert_eq!(
            join_upstream_uri(&upstream, "")
                .unwrap()
                .path_and_query()
                .unwrap()
                .as_str(),
            "/base/"
        );
    }

    #[test]
    fn replaces_host_with_upstream_authority() {
        let mut headers = HeaderMap::new();
        headers.insert("host", "caller.example".parse().unwrap());
        let upstream = uri("http://upstream.example:8080");
        set_upstream_host(&mut headers, &upstream);
        assert_eq!(headers.get("host").unwrap(), "upstream.example:8080");
    }
}
