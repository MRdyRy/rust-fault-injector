//! Composition root: config, state, listeners, shutdown.

use std::path::PathBuf;
use std::sync::Arc;

use rfi_control::api::{ControlState, control_router};
use rfi_control::config::load as load_config;
use rfi_core::rule::{RuleSetInput, ValidatedRuleset};
use rfi_core::{RuleStore, StatsRegistry};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    if let Err(failure) = run().await {
        tracing::error!(error = %failure, "startup failed");
        std::process::exit(1);
    }
}

fn config_path_from_args() -> Option<PathBuf> {
    let mut args = std::env::args();
    let _program = args.next()?;
    while let Some(arg) = args.next() {
        if arg == "--config" {
            return args.next().map(PathBuf::from);
        }
    }
    std::env::var("RFI_CONFIG").ok().map(PathBuf::from)
}

/// Wait for either SIGINT (Ctrl-C) or SIGTERM.
///
/// Container orchestrators (`docker stop`, Compose, Kubernetes) deliver
/// SIGTERM, while interactive runs deliver SIGINT; with an exec-form
/// entrypoint the binary is PID 1 and would otherwise ignore unhandled
/// SIGTERM until the orchestrator escalates to SIGKILL.
async fn await_shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
    }
    Ok(())
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = load_config(config_path_from_args().as_deref())?;

    let upstream: http::Uri = config.upstream_url.parse()?;

    // Validate initial rules up front; invalid startup configuration must
    // fail fast rather than run with a partial set.
    let initial = ValidatedRuleset::validate(&RuleSetInput {
        rules: config.initial_rules.clone(),
    })
    .map_err(|problems| {
        let rendered: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
        Box::<dyn std::error::Error>::from(format!(
            "invalid initial rule set: {}",
            rendered.join("; ")
        ))
    })?;

    let store = Arc::new(RuleStore::new(initial, config.rng_seed));
    let stats = Arc::new(StatsRegistry::new());

    let proxy_state = rfi_proxy::state::shared_state(
        store.clone(),
        stats.clone(),
        upstream.clone(),
        config.max_body_bytes,
        config.upstream_timeout,
    );

    let proxy_app = rfi_proxy::router(proxy_state.clone());
    let control_state = Arc::new(ControlState::new(proxy_state.clone(), config.probe_timeout));
    let control_app = control_router(control_state);

    let proxy_listener = tokio::net::TcpListener::bind(&config.proxy_addr).await?;
    let control_listener = tokio::net::TcpListener::bind(&config.control_addr).await?;

    tracing::info!(upstream = %config.upstream_url, "fault injector starting");
    tracing::info!(addr = %config.proxy_addr, "proxy listener bound");
    tracing::info!(addr = %config.control_addr, "control listener bound (keep unauthenticated control API on loopback)");

    let proxy_server = tokio::spawn(async move {
        if let Err(e) = axum::serve(proxy_listener, proxy_app).await {
            tracing::error!(error = %e, "proxy server failed");
        }
    });
    let control_server = tokio::spawn(async move {
        if let Err(e) = axum::serve(control_listener, control_app).await {
            tracing::error!(error = %e, "control server failed");
        }
    });

    await_shutdown_signal().await?;
    tracing::info!("shutdown signal received; exiting");
    proxy_server.abort();
    control_server.abort();
    Ok(())
}
