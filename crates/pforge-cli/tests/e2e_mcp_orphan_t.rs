//! paiml/pforge#18, against the shipped binary: when the MCP client goes away,
//! the server and every tool process it started are gone within 5 seconds.
//!
//! Each tool reports its own pid through a file, so exactly that process is
//! tracked. Nothing is matched by name.
#![cfg(unix)]

use libc::{SIGHUP, SIGINT, SIGTERM};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::symlink;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const LIMIT: Duration = Duration::from_secs(5);
const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}"#;
const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

/// A tool that is itself the long-running process, and one that starts another.
const DIRECT: &str = "echo $$ > pid.tmp; mv pid.tmp pid; exec sleep 41";
const GRANDCHILD: &str = "sleep 41 & echo $! > pid.tmp; mv pid.tmp pid; wait";

fn project(script: &str, timeout_ms: u64) -> TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let yaml = format!(
        "forge:\n  name: orphan-demo\n  version: 0.1.0\n  transport: stdio\n\
         tools:\n  - type: cli\n    name: t\n    description: \"t\"\n    command: sh\n\
         \x20   args: [\"-c\", \"{script}\"]\n    timeout_ms: {timeout_ms}\n"
    );
    std::fs::write(dir.path().join("pforge.yaml"), yaml).expect("write config");
    dir
}

fn call(id: u32) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"t","arguments":{{}}}}}}"#
    )
}

/// Kills what this test started, so a failing run leaves nothing behind.
struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(dir: &Path, stdin: Stdio) -> Owned {
    spawn(dir, &["serve"], stdin, None)
}

/// The server starts with INT, TERM and HUP at their defaults, except `ignored`,
/// however this test run was started (`nohup`, a background job).
fn spawn(dir: &Path, args: &[&str], stdin: Stdio, ignored: Option<i32>) -> Owned {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pforge"));
    command.args(args).current_dir(dir).stdin(stdin);
    command.stdout(Stdio::piped()).stderr(Stdio::null());
    // SAFETY: between fork and exec this only calls `signal`, which is
    // async-signal-safe.
    unsafe {
        command.pre_exec(move || {
            for number in [SIGINT, SIGTERM, SIGHUP] {
                let ignore = ignored == Some(number);
                libc::signal(number, if ignore { libc::SIG_IGN } else { libc::SIG_DFL });
            }
            Ok(())
        });
    }
    Owned(command.spawn().expect("pforge must spawn"))
}

fn reply(out: &mut BufReader<ChildStdout>) -> String {
    if out.buffer().is_empty() {
        let fd = out.get_ref().as_raw_fd();
        let mut ready = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid `pollfd`, and the count says one.
        assert_eq!(
            unsafe { libc::poll(&mut ready, 1, 5000) },
            1,
            "no reply in 5 s"
        );
    }
    let mut line = String::new();
    out.read_line(&mut line).expect("read reply");
    line
}

fn signal(signal: &str, pid: u32) {
    let _ = Command::new("sh")
        .args(["-c", &format!("kill -s {signal} {pid}")])
        .stderr(Stdio::null())
        .status();
}

/// A zombie has stopped running; only its parent's `wait` is outstanding.
fn running(pid: u32) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

fn tool_pid(dir: &Path) -> u32 {
    let deadline = Instant::now() + LIMIT;
    loop {
        if let Ok(s) = std::fs::read_to_string(dir.join("pid")) {
            return s.trim().parse().expect("pid");
        }
        assert!(Instant::now() < deadline, "tool never reported its pid");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Server exit status and tool death, both within one 5 s window.
fn assert_all_gone(server: &mut Owned, tool: Option<u32>) -> ExitStatus {
    let deadline = Instant::now() + LIMIT;
    let mut status = None;
    loop {
        status = status.or_else(|| server.0.try_wait().expect("try_wait"));
        let tool_alive = tool.is_some_and(running);
        if let (Some(status), false) = (status, tool_alive) {
            return status;
        }
        if Instant::now() >= deadline {
            if let Some(pid) = tool.filter(|_| tool_alive) {
                signal("KILL", pid);
            }
            panic!(
                "after 5 s: server exited: {}, tool running: {tool_alive}",
                status.is_some()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Initialized server with a tool call in flight; returns the tool's pid.
fn start_call(dir: &Path) -> (Owned, u32) {
    start_call_in(dir, &["serve"], None)
}

fn start_call_in(dir: &Path, args: &[&str], ignored: Option<i32>) -> (Owned, u32) {
    let mut server = spawn(dir, args, Stdio::piped(), ignored);
    let mut out = BufReader::new(server.0.stdout.take().expect("stdout"));
    let stdin = server.0.stdin.as_mut().expect("stdin");
    writeln!(stdin, "{INIT}").expect("write");
    assert!(reply(&mut out).contains("orphan-demo"));
    writeln!(stdin, "{INITIALIZED}\n{}", call(2)).expect("write");
    let pid = tool_pid(dir);
    assert!(running(pid));
    server.0.stdout = Some(out.into_inner());
    (server, pid)
}

#[test]
fn stdin_eof_while_idle_exits_cleanly() {
    let dir = project(DIRECT, 60_000);
    let mut server = serve(dir.path(), Stdio::piped());
    let mut out = BufReader::new(server.0.stdout.take().expect("stdout"));
    writeln!(server.0.stdin.as_mut().expect("stdin"), "{INIT}").expect("write");
    assert!(reply(&mut out).contains("orphan-demo"));
    drop(server.0.stdin.take());
    assert_eq!(assert_all_gone(&mut server, None).code(), Some(0));
}

fn stdin_eof_during_call(script: &str) {
    let dir = project(script, 60_000);
    let (mut server, pid) = start_call(dir.path());
    drop(server.0.stdin.take());
    assert_eq!(assert_all_gone(&mut server, Some(pid)).code(), Some(0));
}

#[test]
fn stdin_eof_during_call_kills_tool() {
    stdin_eof_during_call(DIRECT);
}

#[test]
fn stdin_eof_during_call_kills_grandchild() {
    stdin_eof_during_call(GRANDCHILD);
}

/// The client is its own process and holds the only write end of the pipe.
#[test]
fn killed_client_takes_server_and_tool_with_it() {
    let dir = project(GRANDCHILD, 60_000);
    let mut client = Owned(
        Command::new("sh")
            .args(["-c", r#"printf '%s\n' "$@"; exec sleep 60"#, "client"])
            .args([INIT, INITIALIZED, &call(2)])
            .stdout(Stdio::piped())
            .spawn()
            .expect("client"),
    );
    let pipe = client.0.stdout.take().expect("client stdout");
    let mut server = serve(dir.path(), Stdio::from(pipe));
    let mut out = BufReader::new(server.0.stdout.take().expect("stdout"));
    assert!(reply(&mut out).contains("orphan-demo"));
    let pid = tool_pid(dir.path());
    assert!(running(pid));
    client.0.kill().expect("SIGKILL the client");
    client.0.wait().expect("reap client");
    assert_eq!(assert_all_gone(&mut server, Some(pid)).code(), Some(0));
}

#[test]
fn timed_out_tool_is_gone_while_server_lives() {
    let dir = project(GRANDCHILD, 1000);
    let (mut server, pid) = start_call(dir.path());
    let deadline = Instant::now() + LIMIT;
    while running(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let alive = running(pid);
    if alive {
        signal("KILL", pid);
    }
    assert!(!alive, "timed-out tool still running");
    assert!(server.0.try_wait().expect("try_wait").is_none());
}

/// A tool runs in its own process group, so a signal aimed at the server's
/// group no longer reaches it: the server has to pass the shutdown on.
#[test]
fn terminating_signals_take_the_tool_with_the_server() {
    for (name, number) in [("INT", SIGINT), ("TERM", SIGTERM), ("HUP", SIGHUP)] {
        let dir = project(GRANDCHILD, 60_000);
        let (mut server, pid) = start_call(dir.path());
        signal(name, server.0.id());
        let status = assert_all_gone(&mut server, Some(pid));
        assert_eq!(status.signal(), Some(number), "SIG{name}: {status}");
    }
}

/// `dev` watches the config's directory and reloads when a file in it is
/// opened, so it gets a link from a directory in which nothing ever is.
const DEV: [&str; 3] = ["dev", "--config", "link/pforge.yaml"];

fn dev_project(script: &str) -> TempDir {
    let dir = project(script, 60_000);
    std::fs::create_dir(dir.path().join("link")).expect("mkdir");
    symlink("../pforge.yaml", dir.path().join(DEV[2])).expect("symlink");
    dir
}

#[test]
fn dev_ends_by_a_terminating_signal() {
    let dir = dev_project(GRANDCHILD);
    let (mut server, pid) = start_call_in(dir.path(), &DEV, None);
    signal("TERM", server.0.id());
    let status = assert_all_gone(&mut server, Some(pid));
    assert_eq!(status.signal(), Some(SIGTERM), "{status}");
}

/// Reports its pid, then waits (20 s at most) for the file `go`.
const WAITING: &str = "echo $$ > pid.tmp; mv pid.tmp pid; \
                       for i in $(seq 200); do [ -e go ] && break; sleep 0.1; done";

fn assert_stays_ignored(dir: &TempDir, args: &[&str], name: &str, number: i32) {
    let (mut server, pid) = start_call_in(dir.path(), args, Some(number));
    signal(name, server.0.id());
    // Time to act on the signal, were the server going to.
    std::thread::sleep(Duration::from_secs(2));
    assert!(running(pid), "SIG{name} ended the tool");
    std::fs::write(dir.path().join("go"), "").expect("go");
    writeln!(server.0.stdin.as_mut().expect("stdin"), "{}", call(3)).expect("write");
    let mut out = BufReader::new(server.0.stdout.take().expect("stdout"));
    for id in [2, 3] {
        let line = reply(&mut out);
        assert!(line.contains(&format!("\"id\":{id}")), "got: {line}");
        assert!(line.contains("exit_code"), "got: {line}");
    }
}

#[test]
fn ignored_hup_signal_leaves_server_and_tool_alive() {
    assert_stays_ignored(&project(WAITING, 60_000), &["serve"], "HUP", SIGHUP);
}

#[test]
fn ignored_int_signal_leaves_server_and_tool_alive() {
    assert_stays_ignored(&project(WAITING, 60_000), &["serve"], "INT", SIGINT);
}

#[test]
fn dev_leaves_an_ignored_signal_ignored() {
    assert_stays_ignored(&dev_project(WAITING), &DEV, "HUP", SIGHUP);
}

#[test]
fn tool_reading_stdin_does_not_swallow_the_next_message() {
    let dir = project("cat", 3000);
    let mut server = serve(dir.path(), Stdio::piped());
    let mut out = BufReader::new(server.0.stdout.take().expect("stdout"));
    let stdin = server.0.stdin.as_mut().expect("stdin");
    writeln!(stdin, "{INIT}").expect("write");
    assert!(reply(&mut out).contains("orphan-demo"));
    writeln!(stdin, "{INITIALIZED}\n{}\n{}", call(2), call(3)).expect("write");
    for id in [2, 3] {
        // `cat` must end at once on EOF with nothing read.
        let line = reply(&mut out);
        assert!(line.contains(&format!("\"id\":{id}")), "got: {line}");
        assert!(line.contains("exit_code"), "got: {line}");
        assert!(
            !line.contains("jsonrpc\\\":"),
            "tool read a request: {line}"
        );
    }
}
