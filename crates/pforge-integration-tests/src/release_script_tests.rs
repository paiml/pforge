//! Contract: `contracts/release-gate-v1.yaml`. Runs `scripts/release.sh` in a
//! scratch repository with stand-ins for `gh`, `cargo` and `curl`.
use std::{fs, io::Write, path::PathBuf, process::Command, process::Stdio};

const SCRIPT: &str = include_str!("../../../scripts/release.sh");
const GREEN: &str = "github-actions completed success\n";
const RED: &str = "github-actions completed failure\n";
/// Logs each call. `gh` prints the file `rows` and fails without it; `cargo`
/// fails for the arguments that are a line of the file `fail`.
const STUB: &str = r#"#!/bin/sh
echo "${0##*/} $*" >> "$STUB/calls"
case ${0##*/} in
  gh) cat "$STUB/rows" ;;
  cargo) ! grep -qsxF "$*" "$STUB/fail" ;;
esac
"#;

struct Repo(tempfile::TempDir);

impl Repo {
    fn new() -> Self {
        let repo = Self(tempfile::tempdir().unwrap());
        for dir in ["bin", "work/scripts", "work/crates/a"] {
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
        fs::write(repo.path("work/crates/a/Cargo.toml"), "[package]\n").unwrap();
        fs::write(repo.path("work/Cargo.lock"), "lock\n").unwrap();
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

#[test]
fn tag_needs_green_origin_main_and_the_version() {
    let repo = Repo::new();
    let tag = ["tag", "1.2.3"];
    repo.refused(Some(RED), &tag);
    repo.refused(Some(GREEN), &["tag", "1.2.4"]);
    repo.sh("touch junk");
    repo.refused(Some(GREEN), &tag);
    repo.sh("rm junk");
    repo.sh("git commit -q --allow-empty -m two");
    repo.refused(Some(GREEN), &tag);
    assert_eq!(repo.sh("git tag"), "");

    repo.sh("git push -q origin main");
    // origin/main is one commit further than this clone last saw.
    repo.sh("git update-ref refs/remotes/origin/main HEAD~1 && git reset -q --hard HEAD~1");
    repo.refused(Some(GREEN), &tag);
    repo.sh("git reset -q --hard origin/main");
    for _ in 0..2 {
        let (ok, text) = repo.release(Some(GREEN), &tag);
        assert!(ok, "{text}");
    }
    assert_eq!(
        repo.sh("git cat-file -t v1.2.3 && git rev-parse v1.2.3^{commit}"),
        repo.sh("echo tag && git rev-parse HEAD")
    );

    // A tag that only origin has, on an older commit, is not made again.
    repo.sh("git tag -d v1.2.3 && git push -q origin HEAD~1:refs/tags/v1.2.3");
    repo.refused(Some(GREEN), &tag);
}

#[test]
fn prepare_commits_without_a_tag_and_stops_on_clippy() {
    let repo = Repo::new();
    let head = repo.sh("git rev-parse HEAD");
    // On main it asks, and no answer is not a yes. A branch is not asked.
    let (ok, text) = repo.release(None, &["1.3.0"]);
    assert!(!ok, "{text}");
    assert_eq!(repo.sh("git status --porcelain"), "");
    repo.sh("git checkout -q -b bump");
    let clippy = "clippy --all-targets --all-features --quiet -- -D warnings\n";
    fs::write(repo.path("fail"), clippy).unwrap();
    let (ok, text) = repo.release(None, &["1.3.0"]);
    assert!(!ok, "{text}");
    assert_eq!(repo.sh("git rev-parse HEAD"), head);

    repo.sh("git checkout -q . && rm ../fail");
    let (ok, text) = repo.release(None, &["1.3.0"]);
    assert!(ok && text.contains("open a pull request"), "{text}");
    assert!(!text.contains("workflow"), "{text}");
    let subject = repo.sh("git log -1 --format=%s");
    assert_eq!(subject, "chore: bump version to 1.3.0");
    assert_eq!(repo.sh("git tag"), "");
}
