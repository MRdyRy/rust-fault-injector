//! Container healthcheck binary: probes the control plane's `GET /health`
//! endpoint with an HTTP/1.1 request and exits 0 only on HTTP 200.
//!
//! Std-only by design so it links statically alongside `rfi-control` and
//! runs on distroless/static. The target URL is taken from
//! `RFI_HEALTHCHECK_URL` so operators can point it at a non-default control
//! listener; the default matches the control plane's container-local
//! loopback address.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::Duration;

const DEFAULT_URL: &str = "http://127.0.0.1:8081/health";
const DEFAULT_PORT: u16 = 80;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const IO_TIMEOUT: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    let url = std::env::var("RFI_HEALTHCHECK_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
    match probe(&url) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("rfi-healthcheck: probe of {url} failed: {reason}");
            ExitCode::FAILURE
        }
    }
}

/// Split an `http://host[:port][/path]` URL into authority/path parts.
fn split_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("URL {url:?} must use the http scheme"))?;
    let (authority, path) = match rest.split_once('/') {
        Some((authority, tail)) => (authority.to_string(), format!("/{tail}")),
        None => (rest.to_string(), "/".to_string()),
    };
    if authority.is_empty() {
        return Err("empty host".to_string());
    }
    Ok((authority, path))
}

fn probe(url: &str) -> Result<(), String> {
    let (authority, path) = split_url(url)?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (
            host.to_string(),
            port.parse::<u16>()
                .map_err(|e| format!("invalid port in authority: {e}"))?,
        ),
        None => (authority.clone(), DEFAULT_PORT),
    };

    let addresses: Vec<std::net::SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed: {e}"))?
        .collect();
    let mut stream: Option<TcpStream> = None;
    let mut last_error = String::from("no addresses resolved");
    for addr in addresses {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(connected) => {
                stream.replace(connected);
                break;
            }
            Err(e) => last_error = e.to_string(),
        }
    }
    let mut stream = stream.ok_or_else(|| format!("connect failed: {last_error}"))?;
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .and_then(|_| stream.set_write_timeout(Some(IO_TIMEOUT)))
        .map_err(|e| format!("setting stream timeouts failed: {e}"))?;

    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: rfi-healthcheck\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("writing request failed: {e}"))?;

    let mut head = [0u8; 32];
    let read = stream
        .read(&mut head)
        .map_err(|e| format!("reading response failed: {e}"))?;
    let status_ok =
        head[..read].starts_with(b"HTTP/1.1 200") || head[..read].starts_with(b"HTTP/1.0 200");
    if status_ok {
        Ok(())
    } else {
        Err(format!(
            "unexpected status line: {:?}",
            String::from_utf8_lossy(&head[..read])
        ))
    }
}
