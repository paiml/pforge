use super::*;
use std::path::Path;
use std::process::{Command as Sync, Stdio};
use std::time::{Duration, Instant};

const PID: &str = "echo $$ > pid.tmp; mv pid.tmp pid; exec sleep 30";
const GRANDCHILD: &str = "sleep 30 & echo $! > pid.tmp; mv pid.tmp pid; wait";

fn sh(script: &str, cwd: &Path, timeout_ms: Option<u64>) -> CliHandler {
    CliHandler::new(
        "sh".into(),
        vec!["-c".into(), script.into()],
        Some(cwd.display().to_string()),
        FxHashMap::default(),
        timeout_ms,
        false,
    )
}

fn no_input() -> CliInput {
    CliInput {
        args: vec![],
        env: FxHashMap::default(),
    }
}

fn read_pid(dir: &Path) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(s) = std::fs::read_to_string(dir.join("pid")) {
            return s.trim().parse().expect("pid");
        }
        assert!(Instant::now() < deadline, "tool never reported its pid");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A zombie has stopped running; only its parent's `wait` is outstanding.
/// Reads `/proc`, so that the tests need no `ps`. Anything unexpected panics:
/// a broken helper must not let a test pass.
#[cfg(target_os = "linux")]
fn running(pid: u32) -> bool {
    /// "No such process": it ended between the open and the read.
    const ESRCH: i32 = 3;
    let path = format!("/proc/{pid}/stat");
    let stat = match std::fs::read(&path) {
        Ok(stat) => String::from_utf8_lossy(&stat).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
        Err(e) if e.raw_os_error() == Some(ESRCH) => return false,
        Err(e) => panic!("{path}: {e}"),
    };
    // The name before the state may itself hold spaces and brackets.
    let after_name = stat.rsplit_once(')').map(|(_, rest)| rest);
    match after_name.and_then(|rest| rest.split_whitespace().next()) {
        Some("Z" | "X") => false,
        Some(state) if state.len() == 1 => true,
        _ => panic!("{path}: no state in {stat:?}"),
    }
}

/// A zombie has stopped running; only its parent's `wait` is outstanding.
#[cfg(not(target_os = "linux"))]
fn running(pid: u32) -> bool {
    let out = Sync::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

fn kill(pid: u32) {
    let _ = Sync::new("sh")
        .args(["-c", &format!("kill -9 {pid}")])
        .status();
}

fn assert_gone(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while running(pid) {
        if Instant::now() >= deadline {
            kill(pid);
            panic!("tool process {pid} still running after 5 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn running_is_false_for_a_child_not_yet_waited_for() {
    assert!(running(std::process::id()));
    let mut child = Sync::new("sh")
        .args(["-c", "exit 0"])
        .spawn()
        .expect("spawn");
    // Exited, and still in the process table until the `wait` below.
    assert_gone(child.id());
    assert!(child.wait().expect("wait").success());
}

async fn timed_out(script: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let result = sh(script, dir.path(), Some(1000)).execute(no_input()).await;
    assert!(matches!(result, Err(Error::Timeout)));
    assert_gone(read_pid(dir.path()));
}

#[tokio::test]
async fn timed_out_tool_is_killed() {
    timed_out(PID).await;
}

#[tokio::test]
async fn timed_out_tool_grandchild_is_killed() {
    timed_out(GRANDCHILD).await;
}

/// The server's shutdown path: the runtime goes away mid-request.
fn shut_down_mid_call(script: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let handler = sh(script, dir.path(), None);
    runtime.spawn(async move { handler.execute(no_input()).await });
    let pid = read_pid(dir.path());
    assert!(running(pid));
    runtime.shutdown_timeout(Duration::from_secs(1));
    assert_gone(pid);
}

#[test]
fn runtime_shutdown_kills_tool() {
    shut_down_mid_call(PID);
}

#[test]
fn runtime_shutdown_kills_tool_grandchild() {
    shut_down_mid_call(GRANDCHILD);
}

/// A tool that finishes may leave a detached daemon behind on purpose.
#[tokio::test]
async fn finished_tool_keeps_its_detached_process() {
    let dir = tempfile::tempdir().expect("tempdir");
    let script = "sleep 30 >/dev/null 2>&1 & echo $! > pid";
    let out = sh(script, dir.path(), None).execute(no_input()).await;
    assert_eq!(out.expect("runs").exit_code, 0);
    let pid = read_pid(dir.path());
    let alive = running(pid);
    kill(pid);
    assert!(alive, "a successful call must not kill what it detached");
}

/// Re-runs itself with a piped stdin holding a message, standing in for the
/// MCP client's bytes: the tool must see EOF, not those bytes.
#[tokio::test]
async fn tool_stdin_is_empty() {
    if std::env::var_os("PFORGE_STDIN_PROBE").is_some() {
        let cat = sh("cat", Path::new("."), Some(3000));
        let out = cat.execute(no_input()).await.expect("cat sees EOF");
        assert_eq!(out.stdout, "", "tool read the server's stdin");
        return;
    }
    let name = "handlers::cli::lifecycle_tests::tool_stdin_is_empty";
    let mut child = Sync::new(std::env::current_exe().expect("test binary"))
        .args([name, "--exact", "--nocapture"])
        .env("PFORGE_STDIN_PROBE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn");
    let mut stdin = child.stdin.take().expect("stdin");
    std::io::Write::write_all(&mut stdin, b"next json-rpc message\n").expect("write");
    let out = child.wait_with_output().expect("wait");
    drop(stdin);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}
