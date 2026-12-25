//! What `pforge new` writes, run the way `pforge new` says to run it
//! (contracts/pforge-scaffold-v1.yaml).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    let server = Command::new(target.join("debug/scaffold-proof"));
    assert_eq!(call_every_tool(server, &project), ["greet", "hello"]);
}
