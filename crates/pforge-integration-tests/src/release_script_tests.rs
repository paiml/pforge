//! Contract: `contracts/release-gate-v1.yaml`. Runs `scripts/release.sh` in a
//! scratch repository with stand-ins for `gh`, `cargo` and `curl`.
use std::{fs, io::Write, path::PathBuf, process::Command, process::Stdio};

const SCRIPT: &str = include_str!("../../../scripts/release.sh");
const GREEN: &str = "github-actions completed success\n";
const RED: &str = "github-actions completed failure\n";
/// Logs each call; `gh` prints the file `rows` and fails without it.
const STUB: &str = r#"#!/bin/sh
echo "${0##*/} $*" >> "$STUB/calls"
[ "${0##*/}" != gh ] || cat "$STUB/rows"
"#;

struct Repo(tempfile::TempDir);

impl Repo {
    fn new() -> Self {
        let repo = Self(tempfile::tempdir().unwrap());
        for dir in ["bin", "work/scripts"] {
            fs::create_dir_all(repo.path(dir)).unwrap();
        }
        for name in ["gh", "cargo", "curl"] {
            // Written by a child, so no thread here holds it open for writing.
            let mut child = Command::new("sh")
                .args(["-c", r#"cat > "$0" && chmod +x "$0""#])
                .arg(repo.path("bin").join(name))
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(STUB.as_bytes()).unwrap();
            drop(stdin);
            assert!(child.wait().unwrap().success());
        }
        fs::write(repo.path("work/scripts/release.sh"), SCRIPT).unwrap();
        let toml = "[workspace.package]\nversion = \"1.2.3\"\n";
        fs::write(repo.path("work/Cargo.toml"), toml).unwrap();
        repo.sh("git init -q --bare ../origin.git && git init -q -b main
            git config user.name t && git config user.email t@localhost
            git add . && git commit -qm one && git remote add origin ../origin.git
            git push -q origin main");
        repo
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn command(&self, program: &str) -> Command {
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(program);
        command
            .current_dir(self.path("work"))
            .env("PATH", format!("{}:{path}", self.path("bin").display()))
            .env("STUB", self.0.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
    }

    fn sh(&self, script: &str) -> String {
        let out = self.command("sh").args(["-ec", script]).output().unwrap();
        assert!(out.status.success(), "{script}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// Runs the script with `gh` answering `rows`, or failing on `None`.
    fn release(&self, rows: Option<&str>, args: &[&str]) -> (bool, String) {
        let _ = fs::remove_file(self.path("rows"));
        if let Some(rows) = rows {
            fs::write(self.path("rows"), rows).unwrap();
        }
        let mut command = self.command("bash");
        command.arg("scripts/release.sh").args(args);
        let out = command.stdin(Stdio::null()).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        (out.status.success(), text)
    }

    fn refused(&self, rows: Option<&str>, args: &[&str]) {
        let (ok, text) = self.release(rows, args);
        assert!(!ok && text.contains("REFUSE:"), "{rows:?} {args:?}: {text}");
    }
}

#[test]
fn check_passes_only_a_green_gate() {
    let repo = Repo::new();
    let head = repo.sh("git rev-parse HEAD");
    let two = format!("{GREEN}{RED}");
    let cases = [
        Some(RED),
        Some("github-actions in_progress null\n"),
        Some(""),
        Some("other-app completed success\n"),
        Some(two.as_str()),
        None,
    ];
    for rows in cases {
        repo.refused(rows, &["check", &head]);
    }
    repo.refused(Some(GREEN), &["check", "main"]);
    let (ok, text) = repo.release(Some(GREEN), &["check", &head]);
    assert!(ok && !text.contains("REFUSE:"), "{text}");
    let calls = fs::read_to_string(repo.path("calls")).unwrap();
    let asked = format!("repos/paiml/pforge/commits/{head}/check-runs?check_name=gate&");
    assert!(calls.contains(&asked), "{calls}");
}
