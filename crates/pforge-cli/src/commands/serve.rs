use anyhow::{Context, Result};
use pforge_config::parse_config;
use pforge_runtime::McpServer;
use std::future::Future;
use std::path::Path;

pub async fn execute(config_path: &str) -> Result<()> {
    // Progress goes to STDERR, never stdout.
    //
    // On a stdio transport stdout IS the MCP channel: the client reads
    // JSON-RPC frames from it line by line. These five lines used to be
    // `println!`, so every `pforge serve` opened by writing
    //   Starting pforge server... / Config: ... / Server: ... / Transport: ... / Tools: N
    // into the protocol stream ahead of the first frame. A tolerant client
    // skips them; a strict one fails to parse and reports the server as
    // broken. `McpServer::run` already used `eprintln!` for exactly this
    // reason — this path did not.
    eprintln!("Starting pforge server...");
    eprintln!("  Config: {}", config_path);

    // Parse configuration
    let config = parse_config(Path::new(config_path)).context("Failed to parse configuration")?;

    eprintln!("  Server: {} v{}", config.forge.name, config.forge.version);
    eprintln!("  Transport: {:?}", config.forge.transport);
    eprintln!("  Tools: {}", config.tools.len());
    eprintln!();

    // Create and run MCP server
    let server = McpServer::new(config);
    server.run().await.context("Server error")?;

    Ok(())
}

/// Run `work` until it finishes or the server is told to stop.
///
/// Each tool runs in its own process group, so a signal sent to the server's
/// group (Ctrl-C, a closing terminal) no longer reaches it. Returning lets the
/// runtime drop the running call, which kills that group.
pub async fn until_signalled(work: impl Future<Output = Result<()>>) -> Result<()> {
    tokio::select! {
        // Handlers are installed before `work` can start a tool.
        biased;
        stopped = shutdown_signal() => stopped.context("Failed to listen for signals"),
        result = work => result,
    }
}

#[cfg(unix)]
async fn shutdown_signal() -> std::io::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    tokio::select! {
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
        _ = hangup.recv() => {}
    }
    Ok(())
}

/// No process groups here, so the platform's default handling is unchanged.
#[cfg(not(unix))]
async fn shutdown_signal() -> std::io::Result<()> {
    std::future::pending().await
}
