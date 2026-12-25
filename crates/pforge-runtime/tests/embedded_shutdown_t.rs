//! paiml/pforge#26: a program that embeds the runtime stops its running tool.
//! This test binary, started again, is that program.
#![cfg(unix)]

use pforge_runtime::McpServer;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const PROBE: &str = "PFORGE_EMBEDDED_PROBE";
const LIMIT: Duration = Duration::from_secs(5);

/// The embedding program. It does nothing when run with the other tests.
#[test]
fn embedded_program() {
    if std::env::var_os(PROBE).is_none() {
        return;
    }
    let served: Result<(), Box<dyn std::error::Error>> = pforge_runtime::run_until_stopped(async {
        let config = pforge_config::parse_config("pforge.yaml".as_ref())?;
        McpServer::new(config).run().await?;
        Ok::<_, Box<dyn std::error::Error>>(())
    });
    served.expect("serve");
}

/// Kills what this test started, so a failing run leaves nothing behind.
struct Program(Child, Receiver<String>, TempDir);
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Program {
    /// Start it with one call in flight, to a tool that reports its pid and then
    /// waits (20 s at most) for the file `go`. SIGINT starts as `sigint` says,
    /// however this test run was started.
    fn start(sigint: libc::sighandler_t) -> (Self, u32) {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = "echo $$ > pid.tmp; mv pid.tmp pid; \
                      for i in $(seq 200); do [ -e go ] && break; sleep 0.1; done";
        let yaml = format!(
            "forge:\n  name: embedded\n  version: 0.1.0\n  transport: stdio\n\
             tools:\n  - type: cli\n    name: t\n    description: t\n    command: sh\n\
             \x20   args: [\"-c\", \"{script}\"]\n"
        );
        std::fs::write(dir.path().join("pforge.yaml"), yaml).expect("write config");

        let mut command = Command::new(std::env::current_exe().expect("test binary"));
        command.args(["embedded_program", "--exact", "--nocapture"]);
        command.env(PROBE, "1").current_dir(dir.path());
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        // SAFETY: between fork and exec this only calls `signal`, which is
        // async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                libc::signal(libc::SIGINT, sigint);
                Ok(())
            });
        }
        let mut child = command.spawn().expect("spawn");
        let out = BufReader::new(child.stdout.take().expect("stdout"));
        let (send, lines) = channel();
        std::thread::spawn(move || {
            out.lines()
                .map_while(Result::ok)
                .try_for_each(|l| send.send(l))
        });
        let mut program = Self(child, lines, dir);

        program.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}"#);
        program.reply(1);
        program.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        program.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"t","arguments":{}}}"#);
        let deadline = Instant::now() + LIMIT;
        loop {
            if let Ok(pid) = std::fs::read_to_string(program.2.path().join("pid")) {
                return (program, pid.trim().parse().expect("pid"));
            }
            assert!(Instant::now() < deadline, "tool never reported its pid");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn send(&mut self, message: &str) {
        let stdin = self.0.stdin.as_mut().expect("stdin");
        writeln!(stdin, "{message}").expect("write");
    }

    /// The reply to request `id`, past whatever the test harness prints.
    fn reply(&self, id: u32) -> String {
        loop {
            let line = self.1.recv_timeout(LIMIT).expect("a reply within 5 s");
            if line.contains(&format!("\"id\":{id}")) {
                return line;
            }
        }
    }

    fn interrupt(&self) {
        kill("INT", self.0.id());
    }
}

fn kill(signal: &str, pid: u32) {
    let _ = Command::new("sh")
        .args(["-c", &format!("kill -s {signal} {pid}")])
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

#[test]
fn sigint_kills_the_tool_and_ends_the_program_by_it() {
    let (mut program, tool) = Program::start(libc::SIG_DFL);
    program.interrupt();
    let deadline = Instant::now() + LIMIT;
    let mut status = None;
    while (status.is_none() || running(tool)) && Instant::now() < deadline {
        status = status.or_else(|| program.0.try_wait().expect("try_wait"));
        std::thread::sleep(Duration::from_millis(50));
    }
    let alive = running(tool);
    if alive {
        kill("KILL", tool);
    }
    assert!(!alive, "the tool is still running");
    let signal = status.expect("the program is still running").signal();
    assert_eq!(signal, Some(libc::SIGINT));
}

#[test]
fn an_ignored_sigint_leaves_program_and_tool_alive() {
    let (program, tool) = Program::start(libc::SIG_IGN);
    program.interrupt();
    // Time to act on the signal, were the program going to.
    std::thread::sleep(Duration::from_secs(2));
    assert!(running(tool), "SIGINT ended the tool");
    std::fs::write(program.2.path().join("go"), "").expect("go");
    let line = program.reply(2);
    assert!(line.contains("exit_code"), "got: {line}");
}
