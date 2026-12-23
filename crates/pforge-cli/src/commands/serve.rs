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
pub async fn until_signalled(work: impl Future<Output = Result<()>>) -> Result<Option<i32>> {
    tokio::select! {
        // Handlers are installed before `work` can start a tool.
        biased;
        stop = shutdown_signal() => stop.map(Some).context("Failed to listen for signals"),
        result = work => result.map(|()| None),
    }
}

/// End as `signal` would have, so the caller sees what stopped the server.
pub fn end_by(signal: i32) -> ! {
    // SAFETY: restoring a default action and raising a signal take no pointers.
    #[cfg(unix)]
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
    // Reached where the default action does not end the process, as for PID 1.
    std::process::exit(128 + signal)
}

#[cfg(unix)]
async fn shutdown_signal() -> std::io::Result<i32> {
    Ok(tokio::select! {
        stop = listen(libc::SIGINT)? => stop,
        stop = listen(libc::SIGTERM)? => stop,
        stop = listen(libc::SIGHUP)? => stop,
    })
}

/// Resolves to `signal` when it arrives, and never if it was ignored at start,
/// as under `nohup`: installing a handler would end that.
#[cfg(unix)]
fn listen(signal: i32) -> std::io::Result<impl Future<Output = i32>> {
    // SAFETY: an all-zero `sigaction` is valid, and with a null new action the
    // call only writes the current one into it. `std` and tokio cannot read it.
    let action = unsafe {
        let mut current: libc::sigaction = std::mem::zeroed();
        if libc::sigaction(signal, std::ptr::null(), &mut current) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        current.sa_sigaction
    };
    let handler = (action != libc::SIG_IGN)
        .then(|| tokio::signal::unix::signal(signal.into()))
        .transpose()?;
    Ok(async move {
        match handler {
            Some(mut handler) => _ = handler.recv().await,
            None => std::future::pending().await,
        }
        signal
    })
}

/// No process groups here, so the platform's default handling is unchanged.
#[cfg(not(unix))]
async fn shutdown_signal() -> std::io::Result<i32> {
    std::future::pending().await
}
