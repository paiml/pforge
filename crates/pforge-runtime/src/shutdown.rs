//! Stop signals. A `cli` tool runs in its own process group, so Ctrl-C does
//! not reach it: the program that serves it has to pass the stop on.

use std::future::Future;
use std::time::Duration;

/// Run `work` with the stop handling of `pforge serve`: on SIGINT, SIGTERM or
/// SIGHUP, drop it, which kills a running tool, and end by that signal.
///
/// A signal ignored at start, as under `nohup`, stays ignored. Without Unix,
/// signals keep the platform's handling.
///
/// The tools are dead before the program ends because this call owns the tokio
/// runtime and shuts it down first. So call it once, from a plain `fn main`
/// and not from `#[tokio::main]`, as the last thing `main` does: the signals
/// stay caught after it returns, and on a stop it does not return.
///
/// ```no_run
/// use pforge_runtime::{run_until_stopped, McpServer};
///
/// fn main() -> Result<(), Box<dyn std::error::Error>> {
///     run_until_stopped(serve())
/// }
///
/// async fn serve() -> Result<(), Box<dyn std::error::Error>> {
///     let config = pforge_config::parse_config("pforge.yaml".as_ref())?;
///     McpServer::new(config).run().await?;
///     Ok(())
/// }
/// ```
pub fn run_until_stopped<E>(work: impl Future<Output = Result<(), E>>) -> Result<(), E>
where
    E: From<std::io::Error>,
{
    if tokio::runtime::Handle::try_current().is_ok() {
        let inside = "run_until_stopped owns its runtime: call it from a plain `fn main`";
        return Err(std::io::Error::other(inside).into());
    }
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(async {
        tokio::select! {
            // Handlers are installed before `work` can start a tool.
            biased;
            stop = shutdown_signal() => stop.map(Some).map_err(E::from),
            result = work => result.map(|()| None),
        }
    });
    // Dropping running calls kills their tools. Bounded, because after a signal
    // the blocking stdin read still waits on a client that may never close.
    runtime.shutdown_timeout(Duration::from_secs(1));
    // Only now, with the tools dead, end by the signal that asked for it.
    if let Some(signal) = result? {
        end_by(signal);
    }
    Ok(())
}

/// End as `signal` would have, so the caller sees what stopped the program.
fn end_by(signal: i32) -> ! {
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

/// Resolves to `signal` when it arrives, and never if it was ignored at start:
/// installing a handler would end that.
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

#[cfg(not(unix))]
async fn shutdown_signal() -> std::io::Result<i32> {
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn refuses_to_start_inside_a_runtime() {
        let out: std::io::Result<()> = super::run_until_stopped(async { Ok(()) });
        assert!(out.unwrap_err().to_string().contains("plain `fn main`"));
    }
}
