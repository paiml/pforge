//! Contract: `contracts/release-gate-v1.yaml`. Runs `scripts/release.sh` in a
//! scratch repository with stand-ins for `gh`, `cargo` and `curl`.
use std::{fs, io::Write, path::PathBuf, process::Command, process::Stdio};

const SCRIPT: &str = include_str!("../../../scripts/release.sh");
const GREEN: &str = "github-actions completed success\n";
const RED: &str = "github-actions completed failure\n";
/// Logs each call. `gh` prints the file `rows` and fails without it; `curl`
/// answers 200 for a line of `published`, else 404, or what `down` holds; `cargo`
/// fails for the arguments that are a line of the file `fail`.
const STUB: &str = r#"#!/bin/sh
echo "${0##*/} $*${CARGO_REGISTRY_TOKEN+ +token}" >> "$STUB/calls"
for last; do :; done
case ${0##*/} in
  gh) cat "$STUB/rows" ;;
  curl) cat "$STUB/down" 2>/dev/null || { grep -qsxF "${last#*/crates/}" "$STUB/published" && echo 200; } || echo 404 ;;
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
            // Each can send a test's git write to a real repository; hooks set some.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_CONFIG")
            .env("PATH", format!("{}:{path}", self.path("bin").display()))
            .env("STUB", self.0.path())
            .env("CARGO_REGISTRY_TOKEN", "from-the-environment")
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
fn commands_take_no_repository_from_the_environment() {
    // Not `Repo::new`, which runs git: nothing is started here.
    let command = Repo(tempfile::tempdir().unwrap()).command("git");
    let names = "GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_CONFIG";
    for name in names.split(' ') {
        let removed = command
            .get_envs()
            .any(|(key, value)| key == name && value.is_none());
        assert!(removed, "{name} is not removed");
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

/// The crates given to `cargo publish` since the last call, in order.
fn publishes(repo: &Repo) -> Vec<String> {
    let calls = fs::read_to_string(repo.path("calls")).unwrap_or_default();
    let _ = fs::remove_file(repo.path("calls"));
    let publish = |line: &str| {
        line.strip_prefix("cargo publish --locked -p pforge-")
            .map(String::from)
    };
    calls.lines().filter_map(publish).collect()
}

#[test]
fn publish_needs_a_green_tagged_head_and_follows_the_order() {
    // pforge-bridge is not in the list. An exact name also says: with --locked,
    // without --allow-dirty and without the token of the environment.
    const ALL: [&str; 5] = ["config", "macro", "runtime", "codegen", "cli"];
    let repo = Repo::new();
    let publish = ["publish", "1.2.3"];
    repo.refused(Some(GREEN), &publish);
    repo.sh("git tag -a v1.2.3 -m v");
    repo.refused(Some(RED), &publish);
    repo.sh("git commit -q --allow-empty -m two");
    repo.refused(Some(GREEN), &publish);
    assert_eq!(publishes(&repo), Vec::<String>::new());

    repo.sh("git reset -q --hard v1.2.3");
    let (ok, text) = repo.release(Some(GREEN), &publish);
    assert!(ok, "{text}");
    assert_eq!(publishes(&repo), ALL);

    fs::write(repo.path("published"), "pforge-macro/1.2.3\n").unwrap();
    let (ok, text) = repo.release(Some(GREEN), &publish);
    assert!(ok, "{text}");
    assert_eq!(publishes(&repo), [&ALL[..1], &ALL[2..]].concat());

    fs::write(repo.path("fail"), "publish --locked -p pforge-runtime\n").unwrap();
    repo.refused(Some(GREEN), &publish);
    assert_eq!(publishes(&repo), ["config", "runtime"]);

    // Neither an answer that says nothing nor no answer publishes.
    for down in ["503", "000"] {
        fs::write(repo.path("down"), down).unwrap();
        repo.refused(Some(GREEN), &publish);
        assert_eq!(publishes(&repo), Vec::<String>::new());
    }
}
