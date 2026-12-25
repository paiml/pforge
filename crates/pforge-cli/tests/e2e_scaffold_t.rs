//! What `pforge new` writes, run the way `pforge new` says to run it
//! (contracts/pforge-scaffold-v1.yaml).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Child, ExitStatus};
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

fn scaffold(name: &str) -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().expect("temp dir");
    let out = Command::new(env!("CARGO_BIN_EXE_pforge"))
        .args(["new", name])
        .current_dir(root.path())
        .output()
        .expect("`pforge new` must run");
    assert!(out.status.success(), "`pforge new` failed: {out:?}");
    let project = root.path().join(name);
    (root, project)
}

/// Start `server` in `project`, list its tools, call every one, close stdin.
/// Returns the advertised names.
fn call_every_tool(mut server: Command, project: &Path) -> Vec<String> {
    let mut child = server
        .current_dir(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("server must spawn");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    let mut request = |id: u32, method: &str, params: Value| -> Value {
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{msg}").expect("server closed stdin early");
        let mut line = String::new();
        stdout.read_line(&mut line).expect("read reply");
        let reply: Value = serde_json::from_str(&line)
            .unwrap_or_else(|e| panic!("no reply to {method} ({e}): {line:?}"));
        assert!(reply.get("error").is_none(), "{method} failed: {reply}");
        reply["result"].clone()
    };

    request(
        1,
        "initialize",
        json!({"protocolVersion": "2024-11-05", "capabilities": {},
               "clientInfo": {"name": "e2e", "version": "1"}}),
    );
    let list = request(2, "tools/list", json!({}));
    let mut tools: Vec<String> = list["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("tool name").to_string())
        .collect();
    tools.sort(); // tools/list has no fixed order
    for (id, tool) in (3..).zip(&tools) {
        let arguments = if tool == "greet" {
            json!({"name": "Ada"})
        } else {
            json!({})
        };
        let result = request(
            id,
            "tools/call",
            json!({"name": tool, "arguments": arguments}),
        );
        assert_ne!(result["isError"], json!(true), "{tool} failed: {result}");
        let expected = if tool == "greet" {
            "Hello, Ada!"
        } else {
            "Hello from"
        };
        assert!(result.to_string().contains(expected), "{tool}: {result}");
    }

    drop(stdin);
    let status = child.wait().expect("server must terminate");
    assert!(status.success(), "unclean exit: {status:?}");
    tools
}

#[test]
fn printed_steps_give_a_server_whose_tools_answer() {
    let (_root, project) = scaffold("my-server");
    let mut serve = Command::new(env!("CARGO_BIN_EXE_pforge"));
    serve.arg("serve");
    assert_eq!(call_every_tool(serve, &project), ["hello"]);
}

#[test]
fn version_pin_follows_the_workspace() {
    let (_root, project) = scaffold("pinned");
    let manifest = std::fs::read_to_string(project.join("Cargo.toml")).expect("Cargo.toml");
    for dep in ["pforge-runtime", "pforge-config"] {
        let pin = format!("{dep} = \"{}\"", env!("CARGO_PKG_VERSION"));
        assert!(manifest.contains(&pin), "missing {pin:?} in:\n{manifest}");
    }
}

/// The `name` and `version` lines of each registry package in a lock file.
fn registry_packages(lock: &str) -> Vec<&str> {
    lock.split("[[package]]")
        .filter_map(|p| p.split_once("\nsource = "))
        .map(|(name_and_version, _)| name_and_version)
        .collect()
}

#[test]
#[ignore = "Slow compilation test - builds the generated project"]
fn generated_project_builds_against_this_workspace_and_serves_a_native_tool() {
    let (_root, project) = scaffold("scaffold-proof");
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir");
    let append = |file: &str, text: String| {
        std::fs::OpenOptions::new()
            .append(true)
            .open(project.join(file))
            .and_then(|mut f| f.write_all(text.as_bytes()))
            .expect("append");
    };
    let patch = |name: &str| format!("{name} = {{ path = {:?} }}\n", crates.join(name));
    append(
        "Cargo.toml",
        format!(
            "\n[patch.crates-io]\n{}{}",
            patch("pforge-runtime"),
            patch("pforge-config")
        ),
    );
    append(
        "pforge.yaml",
        "\n  - type: native\n    name: greet\n    description: \"Greet someone\"\n    \
         handler:\n      path: handlers::greet::GreetHandler\n    params:\n      \
         name:\n        type: string\n        required: true\n"
            .to_string(),
    );
    // What a new user resolves without a lock file is not a required check's question.
    let lock = crates.join("../Cargo.lock");
    std::fs::copy(&lock, project.join("Cargo.lock")).expect("copy the workspace's Cargo.lock");

    let build = Command::new(env!("CARGO_BIN_EXE_pforge"))
        .arg("build")
        .current_dir(&project)
        .status()
        .expect("`pforge build` must run");
    assert!(build.success(), "the generated project does not build");

    let read = |file: PathBuf| std::fs::read_to_string(file).expect("Cargo.lock");
    let (ours, used) = (read(lock), read(project.join("Cargo.lock")));
    let ours = registry_packages(&ours);
    let mut newer = registry_packages(&used);
    assert!(!newer.is_empty(), "no registry package in: {used}");
    newer.retain(|p| !ours.contains(p));
    assert!(
        newer.is_empty(),
        "not from the workspace's Cargo.lock: {newer:?}"
    );

    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| project.join("target"), PathBuf::from);
    let binary = target.join("debug/scaffold-proof");
    let server = Command::new(&binary);
    assert_eq!(call_every_tool(server, &project), ["greet", "hello"]);
    #[cfg(unix)]
    stop_signals_end_the_running_tool(&binary, &project);
}

/// A tool that starts a child, reports both pids and waits.
#[cfg(unix)]
const SLOW_TOOL: &str = r#"forge: {name: scaffold-proof, version: 0.1.0, transport: stdio}
tools:
  - type: cli
    name: slow
    description: "Sleep"
    command: sh
    args: ["-c", "sleep 41 & echo $$ $! > pids.tmp; mv pids.tmp pids; wait"]
"#;

#[cfg(unix)]
const SLOW_CALL: [&str; 3] = [
    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}}"#,
    r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"slow","arguments":{}}}"#,
];

/// A zombie has stopped running; only its parent's `wait` is outstanding.
#[cfg(unix)]
fn running(pid: &str) -> bool {
    let out = Command::new("ps").args(["-o", "stat=", "-p", pid]).output();
    let stat = String::from_utf8(out.expect("ps").stdout).expect("ps output");
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

/// `kill -s <signal> <pid>`; a pid already gone is not an error.
#[cfg(unix)]
fn kill(signal: &str, pid: &str) {
    let script = format!("kill -s {signal} {pid} 2>/dev/null");
    let _ = Command::new("sh").args(["-c", &script]).status();
}

/// Start the built server with `signal` not ignored and `slow` running.
/// Returns the server and the pids of the tool and its child.
#[cfg(unix)]
fn start_slow_call(binary: &Path, project: &Path, signal: i32) -> (Child, Vec<String>) {
    use std::os::unix::process::CommandExt;

    let _ = std::fs::remove_file(project.join("pids"));
    let mut command = Command::new(binary);
    command.current_dir(project).stdout(Stdio::null());
    command.stdin(Stdio::piped());
    // However this run was started (`nohup`), the signal is not ignored.
    // SAFETY: between fork and exec this only calls `signal`.
    unsafe {
        command.pre_exec(move || {
            libc::signal(signal, libc::SIG_DFL);
            Ok(())
        });
    }
    let mut server = command.spawn().expect("server must spawn");
    // `wait` would close it, and EOF would stop the server by itself.
    let stdin = server.stdin.as_mut().expect("stdin");
    for message in SLOW_CALL {
        writeln!(stdin, "{message}").expect("write");
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while !project.join("pids").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let pids = std::fs::read_to_string(project.join("pids")).unwrap_or_else(|e| {
        let _ = server.kill();
        let _ = server.wait();
        panic!("the tool never reported its pids: {e}");
    });
    (server, pids.split_whitespace().map(String::from).collect())
}

/// Wait 5 s at most for the server to end and `pids` to stop. Returns how the
/// server ended and what was left, after killing it.
#[cfg(unix)]
fn wait_for_all(mut server: Child, pids: &[String]) -> (Option<ExitStatus>, Vec<&String>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let (status, left) = loop {
        // Not `wait`, which closes stdin.
        let status = server.try_wait().expect("try_wait");
        let left: Vec<&String> = pids.iter().filter(|p| running(p)).collect();
        if (status.is_some() && left.is_empty()) || Instant::now() >= deadline {
            break (status, left);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // A failing run leaves nothing behind.
    for pid in &left {
        kill("KILL", pid);
    }
    let _ = server.kill();
    let _ = server.wait();
    (status, left)
}

#[cfg(unix)]
fn stop_signals_end_the_running_tool(binary: &Path, project: &Path) {
    use std::os::unix::process::ExitStatusExt;

    std::fs::write(project.join("pforge.yaml"), SLOW_TOOL).expect("pforge.yaml");
    for (name, number) in [
        ("INT", libc::SIGINT),
        ("TERM", libc::SIGTERM),
        ("HUP", libc::SIGHUP),
    ] {
        let (server, pids) = start_slow_call(binary, project, number);
        assert!(
            pids.len() == 2 && pids.iter().all(|p| running(p)),
            "{pids:?}"
        );
        kill(name, &server.id().to_string());
        let (status, left) = wait_for_all(server, &pids);
        assert!(
            left.is_empty(),
            "SIG{name}: still running after 5 s: {left:?}"
        );
        let ended_by = status.and_then(|s| s.signal());
        assert_eq!(ended_by, Some(number), "SIG{name}: {status:?}");
    }
}
