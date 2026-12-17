//! Startup configuration: file, defaults, and environment overrides.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rfi_core::rule::Rule;
use serde::Deserialize;

const DEFAULT_PROXY_ADDR: &str = "127.0.0.1:8080";
const DEFAULT_CONTROL_ADDR: &str = "127.0.0.1:8081";
const DEFAULT_MAX_BODY_BYTES: usize = 1024 * 1024;
const DEFAULT_UPSTREAM_TIMEOUT_MS: u64 = 30_000;
const DEFAULT_PROBE_TIMEOUT_MS: u64 = 750;
const DEFAULT_RNG_SEED: u64 = 0;

/// Typed startup failure with actionable context.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("failed to read configuration file {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse configuration file {path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_yaml::Error,
    },
    #[error(
        "missing upstream URL: set `upstream_url` in the configuration file or RFI_UPSTREAM_URL"
    )]
    MissingUpstream,
    #[error("invalid upstream URL {url:?}: {reason}")]
    InvalidUpstream { url: String, reason: String },
}

/// Environment overrides, injected for testability.
#[derive(Debug, Default, Clone)]
pub struct EnvOverrides {
    pub upstream_url: Option<String>,
    pub proxy_addr: Option<String>,
    pub control_addr: Option<String>,
}

/// File format (YAML, which also accepts JSON documents):
///
/// ```yaml
/// upstream_url: http://127.0.0.1:9000
/// proxy_addr: 127.0.0.1:8080
/// control_addr: 127.0.0.1:8081
/// max_body_bytes: 1048576
/// upstream_timeout_ms: 30000
/// upstream_probe_timeout_ms: 750
/// rng_seed: 0
/// rules:
///   - id: example
///     priority: 10
///     probability: 1.0
///     match: { path_prefix: /api/ }
///     action: { type: delay, fixed_ms: 100, jitter_ms: 50 }
/// ```
#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    #[serde(default)]
    upstream_url: Option<String>,
    #[serde(default)]
    proxy_addr: Option<String>,
    #[serde(default)]
    control_addr: Option<String>,
    #[serde(default)]
    max_body_bytes: Option<usize>,
    #[serde(default)]
    upstream_timeout_ms: Option<u64>,
    #[serde(default)]
    upstream_probe_timeout_ms: Option<u64>,
    #[serde(default)]
    rng_seed: Option<u64>,
    #[serde(default)]
    rules: Option<Vec<Rule>>,
}

/// Fully resolved runtime configuration.
#[derive(Debug, Clone)]
pub struct RunConfig {
    pub upstream_url: String,
    pub proxy_addr: String,
    pub control_addr: String,
    pub max_body_bytes: usize,
    pub upstream_timeout: Duration,
    pub probe_timeout: Duration,
    pub rng_seed: u64,
    pub initial_rules: Vec<Rule>,
}

/// Resolve configuration from an optional file plus explicit environment
/// overrides. Pure with respect to the process environment.
fn resolve(file: FileConfig, env: EnvOverrides) -> Result<RunConfig, ConfigError> {
    let upstream_url = env
        .upstream_url
        .filter(|v| !v.trim().is_empty())
        .or(file.upstream_url)
        .ok_or(ConfigError::MissingUpstream)?;

    let proxy_addr = env
        .proxy_addr
        .filter(|v| !v.trim().is_empty())
        .or(file.proxy_addr)
        .unwrap_or_else(|| DEFAULT_PROXY_ADDR.to_string());
    let control_addr = env
        .control_addr
        .filter(|v| !v.trim().is_empty())
        .or(file.control_addr)
        .unwrap_or_else(|| DEFAULT_CONTROL_ADDR.to_string());

    let upstream =
        http::Uri::try_from(&upstream_url).map_err(|e| ConfigError::InvalidUpstream {
            url: upstream_url.clone(),
            reason: e.to_string(),
        })?;
    if upstream.scheme_str().is_none() || upstream.authority().is_none() {
        return Err(ConfigError::InvalidUpstream {
            url: upstream_url,
            reason: "upstream URL must include a scheme and authority".to_string(),
        });
    }

    Ok(RunConfig {
        upstream_url,
        proxy_addr,
        control_addr,
        max_body_bytes: file.max_body_bytes.unwrap_or(DEFAULT_MAX_BODY_BYTES).max(1),
        upstream_timeout: Duration::from_millis(
            file.upstream_timeout_ms
                .unwrap_or(DEFAULT_UPSTREAM_TIMEOUT_MS),
        ),
        probe_timeout: Duration::from_millis(
            file.upstream_probe_timeout_ms
                .unwrap_or(DEFAULT_PROBE_TIMEOUT_MS),
        ),
        rng_seed: file.rng_seed.unwrap_or(DEFAULT_RNG_SEED),
        initial_rules: file.rules.unwrap_or_default(),
    })
}

fn env_overrides_from_process() -> EnvOverrides {
    fn non_empty(key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.trim().is_empty())
    }
    EnvOverrides {
        upstream_url: non_empty("RFI_UPSTREAM_URL"),
        proxy_addr: non_empty("RFI_PROXY_ADDR"),
        control_addr: non_empty("RFI_CONTROL_ADDR"),
    }
}

/// Resolve configuration: optional file, then environment overrides.
pub fn load(config_path: Option<&Path>) -> Result<RunConfig, ConfigError> {
    let file: FileConfig = match config_path {
        Some(path) if path.exists() => {
            let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
                path: path.to_path_buf(),
                source,
            })?;
            serde_yaml::from_str(&text).map_err(|source| ConfigError::Parse {
                path: path.to_path_buf(),
                source,
            })?
        }
        _ => FileConfig::default(),
    };
    resolve(file, env_overrides_from_process())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_and_resolve(text: &str, env: EnvOverrides) -> Result<RunConfig, ConfigError> {
        let file: FileConfig = serde_yaml::from_str(text).expect("file parses");
        resolve(file, env)
    }

    #[test]
    fn loads_yaml_with_rules_and_defaults() {
        let yaml = concat!(
            "upstream_url: http://127.0.0.1:9000\n",
            "proxy_addr: 127.0.0.1:18080\n",
            "rules:\n",
            "  - id: r1\n",
            "    priority: 5\n",
            "    probability: 1.0\n",
            "    match: { path_prefix: /api/ }\n",
            "    action: { type: abort_http, status: 503 }\n",
        );
        let config = parse_and_resolve(yaml, EnvOverrides::default()).expect("valid config");
        assert_eq!(config.upstream_url, "http://127.0.0.1:9000");
        assert_eq!(config.proxy_addr, "127.0.0.1:18080");
        assert_eq!(config.control_addr, DEFAULT_CONTROL_ADDR);
        assert_eq!(config.initial_rules.len(), 1);
        assert_eq!(config.initial_rules[0].id, "r1");
        assert_eq!(config.rng_seed, DEFAULT_RNG_SEED);
        assert_eq!(config.max_body_bytes, DEFAULT_MAX_BODY_BYTES);
    }

    #[test]
    fn accepts_json_document() {
        let json = concat!(
            "{\"upstream_url\":\"http://127.0.0.1:9000\",\"rules\":",
            "[{\"id\":\"a\",\"priority\":1,\"probability\":1.0,\"match\":{},",
            "\"action\":{\"type\":\"delay\",\"fixed_ms\":1,\"jitter_ms\":0}}]}",
        );
        let config = parse_and_resolve(json, EnvOverrides::default()).expect("valid config");
        assert_eq!(config.initial_rules.len(), 1);
    }

    #[test]
    fn env_override_takes_precedence_over_file() {
        let yaml = "upstream_url: http://from-file:9000\nproxy_addr: 1.2.3.4:1\n";
        let env = EnvOverrides {
            upstream_url: Some("http://from-env:7000".to_string()),
            proxy_addr: Some("127.0.0.1:19999".to_string()),
            control_addr: None,
        };
        let config = parse_and_resolve(yaml, env).expect("valid config");
        assert_eq!(config.upstream_url, "http://from-env:7000");
        assert_eq!(config.proxy_addr, "127.0.0.1:19999");
        assert_eq!(config.control_addr, DEFAULT_CONTROL_ADDR);
    }

    #[test]
    fn missing_upstream_is_an_error() {
        let err = resolve(FileConfig::default(), EnvOverrides::default()).unwrap_err();
        assert!(err.to_string().contains("upstream"), "{err}");
    }

    #[test]
    fn upstream_without_authority_is_rejected() {
        let env = EnvOverrides {
            upstream_url: Some("not-a-url".to_string()),
            proxy_addr: None,
            control_addr: None,
        };
        let err = resolve(FileConfig::default(), env).unwrap_err();
        assert!(matches!(err, ConfigError::InvalidUpstream { .. }), "{err}");
    }

    #[test]
    fn env_upstream_alone_is_sufficient() {
        let env = EnvOverrides {
            upstream_url: Some("http://127.0.0.1:9000".to_string()),
            proxy_addr: None,
            control_addr: None,
        };
        let config = resolve(FileConfig::default(), env).expect("valid config");
        assert_eq!(config.proxy_addr, DEFAULT_PROXY_ADDR);
    }
}
