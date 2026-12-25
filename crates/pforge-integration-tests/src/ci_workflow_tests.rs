//! Contract: `contracts/ci-x64-runners-v1.yaml`.
use serde_yaml::Value;

const CI: &str = include_str!("../../../.github/workflows/ci.yml");
const LABELS: [&str; 4] = ["self-hosted", "clean-room", "tier2", "X64"];
const SAME_REPO: &str = "${{ !startsWith(github.event_name, 'pull_request') || github.event.pull_request.head.repo.full_name == github.repository }}";

/// The whole `gate` job. It is the required check and it may run on a hosted
/// runner, so any difference from this is a violation.
const GATE: &str = r#"
runs-on: ${{ (startsWith(github.event_name, 'pull_request') && github.event.pull_request.head.repo.full_name != github.repository) && fromJSON('["ubuntu-latest"]') || fromJSON('["self-hosted","gate-light"]') }}
timeout-minutes: 5
permissions: {}
needs: [ci, feature-matrix, non-lib-tests]
if: always()
steps:
  - name: Refuse a fork head (skipped is not passing)
    if: ${{ startsWith(github.event_name, 'pull_request') && github.event.pull_request.head.repo.full_name != github.repository }}
    run: |
      echo "::error::fork-head pull request; paiml accepts no fork contributions"
      exit 1 # fork
  - name: Check required jobs
    if: ${{ !startsWith(github.event_name, 'pull_request') || github.event.pull_request.head.repo.full_name == github.repository }}
    run: |
      if [ "${{ needs.ci.result }}" != "success" ]; then
        echo "ci failed: ${{ needs.ci.result }}"
        exit 1
      fi
      if [ "${{ needs.feature-matrix.result }}" != "success" ]; then
        echo "feature-matrix failed: ${{ needs.feature-matrix.result }}"
        exit 1
      fi
      if [ "${{ needs.non-lib-tests.result }}" != "success" ]; then
        echo "non-lib-tests failed: ${{ needs.non-lib-tests.result }}"
        exit 1
      fi
      echo "ci passed"
"#;

/// Pinned whole, like `gate`: a command changed here is a test that stops running.
const NON_LIB: &str = r#"
if: ${{ !startsWith(github.event_name, 'pull_request') || github.event.pull_request.head.repo.full_name == github.repository }}
runs-on: [self-hosted, clean-room, tier2, X64]
timeout-minutes: 30
permissions: {contents: read}
steps:
  - uses: actions/checkout@v5
    with: {persist-credentials: false}
  - name: Isolate the target dir and the cargo home
    run: |
      echo "CARGO_TARGET_DIR=${RUNNER_TEMP}/fm-${{ github.run_id }}-nlt" >> "$GITHUB_ENV"
      echo "CARGO_HOME=${RUNNER_TEMP}/fm-${{ github.run_id }}-nlt-home" >> "$GITHUB_ENV"
  - name: binary and integration tests
    run: >-
      cargo test --workspace --exclude pforge-runtime --bins --test '*' --no-fail-fast
      -- --exact
      --skip test_pmat_quality_gate_exists
      --skip test_complexity_enforcement
      --skip test_satd_detection
      --skip test_tdg_score
      --skip test_coverage_tracking
      --skip test_pre_commit_hook_exists
  - name: doc tests
    run: cargo test --workspace --exclude pforge-runtime --doc --no-fail-fast
  - name: the generated project builds and serves
    run: cargo test -p pforge-cli --test e2e_scaffold_t -- --ignored
"#;

/// Pinned whole too: a feature set or a command changed here is a check that
/// stops running. `non-lib-tests` excludes pforge-runtime, so this job must run
/// all of its tests.
const MATRIX: &str = r#"
if: ${{ !startsWith(github.event_name, 'pull_request') || github.event.pull_request.head.repo.full_name == github.repository }}
runs-on: [self-hosted, clean-room, tier2, X64]
timeout-minutes: 60
steps:
  - uses: actions/checkout@v5
  - name: Isolate the target dir and the cargo home
    run: |
      echo "CARGO_TARGET_DIR=${RUNNER_TEMP}/fm-${{ github.run_id }}" >> "$GITHUB_ENV"
      echo "CARGO_HOME=${RUNNER_TEMP}/fm-${{ github.run_id }}-home" >> "$GITHUB_ENV"
  - name: Reap stale feature-matrix target dirs
    run: find "${RUNNER_TEMP}" -maxdepth 1 -name 'fm-*' -type d -mtime +1 -exec rm -rf {} + 2>/dev/null || true
  - name: clippy and test each feature set
    run: |
      bad=0
      ran=0
      for features in \
        "--no-default-features" \
        "" \
        "--all-features" \
        "--no-default-features --features sse" \
        "--no-default-features --features websocket" \
        "--no-default-features --features http-handlers" \
        "--no-default-features --features persistence"
      do
        ran=$((ran + 1))
        echo "::group::features: ${features:-default}"
        cargo clippy -p pforge-runtime --all-targets $features -- -D warnings ||
          { echo "::error::clippy failed, features: ${features:-default}"; bad=1; }
        cargo test -p pforge-runtime $features ||
          { echo "::error::test failed, features: ${features:-default}"; bad=1; }
        echo "::endgroup::"
      done
      if [ "$ran" -ne 7 ]; then
        echo "::error::$ran feature sets ran, not 7"
        bad=1
      fi
      if ! tree=$(cargo tree -p pforge-runtime --no-default-features -e normal); then
        echo "::error::cargo tree failed, so the minimal build was not looked at"
        bad=1
      elif [[ $tree == *reqwest* ]]; then
        echo "::error::reqwest is present in the minimal build — http-handlers is not really optional"
        bad=1
      else
        echo "minimal build excludes reqwest, as http-handlers being optional requires"
      fi
      exit "$bad"
"#;

/// The whole `ci` job, the call of the shared workflow. One input more or less
/// changes what CI runs, so a change to the call is a change here too.
const CI_JOB: &str = r#"
uses: paiml/.github/.github/workflows/sovereign-ci.yml@main
with:
  repo: ${{ github.event.repository.name }}
  runs_on: '["self-hosted","clean-room","tier2","X64"]'
  test_via_coverage: true
secrets: inherit
"#;

/// The events that start `ci.yml`, with their filters.
const EVENTS: &str = r"
push: {branches: [main, master]}
pull_request: {branches: [main, master]}
workflow_dispatch:
";

fn exactly_the_labels(value: &Value) -> bool {
    value.as_sequence().is_some_and(|seq| {
        seq.len() == LABELS.len()
            && LABELS
                .iter()
                .all(|label| seq.iter().any(|v| v.as_str() == Some(label)))
    })
}

fn names_hosted(value: &Value) -> bool {
    match value {
        Value::String(s) => ["ubuntu-", "windows-", "macos-"]
            .iter()
            .any(|hosted| s.contains(hosted)),
        Value::Sequence(seq) => seq.iter().any(names_hosted),
        Value::Mapping(map) => map.iter().any(|(k, v)| names_hosted(k) || names_hosted(v)),
        _ => false,
    }
}

fn has_key(value: &Value, key: &str) -> bool {
    match value {
        Value::Sequence(seq) => seq.iter().any(|v| has_key(v, key)),
        Value::Mapping(map) => map
            .iter()
            .any(|(k, v)| k.as_str() == Some(key) || has_key(v, key)),
        _ => false,
    }
}

fn check(bad: &mut Vec<String>, ok: bool, what: &str) {
    if !ok {
        bad.push(what.to_string());
    }
}

fn shared_call(bad: &mut Vec<String>, shared: &Value) {
    let uses = shared["uses"].as_str();
    check(
        bad,
        uses.is_some_and(|u| u.contains("/sovereign-ci.yml@")),
        "ci: not the shared CI call",
    );
    let runs_on = shared["with"]["runs_on"]
        .as_str()
        .and_then(|s| serde_yaml::from_str::<Value>(s).ok());
    check(
        bad,
        runs_on.as_ref().is_some_and(exactly_the_labels),
        "ci: with.runs_on is not exactly the four labels",
    );
}

/// `gate` is pinned whole and `ci` is the shared call. Every other job brings
/// its own runner, so it needs the exact labels and the fork guard.
fn other_jobs(bad: &mut Vec<String>, jobs: &Value) {
    for (name, job) in jobs.as_mapping().expect("jobs") {
        let name = name.as_str().unwrap_or_default();
        if name == "gate" {
            continue;
        }
        // `gate` is the only required check.
        let needs = jobs["gate"]["needs"].as_sequence();
        check(
            bad,
            needs.is_some_and(|n| n.iter().any(|v| v.as_str() == Some(name))),
            &format!("{name}: not in gate.needs"),
        );
        if !job["uses"].is_null() {
            let what = format!("{name}: a second reusable-workflow call");
            check(bad, name == "ci", &what);
            continue;
        }
        check(
            bad,
            exactly_the_labels(&job["runs-on"]),
            &format!("{name}: runs-on is not exactly the four labels"),
        );
        check(
            bad,
            job["if"].as_str() == Some(SAME_REPO),
            &format!("{name}: no fork guard"),
        );
    }
    check(
        bad,
        jobs["feature-matrix"].is_mapping(),
        "feature-matrix: missing",
    );
}

/// Parsed YAML against a pinned copy, so comments and layout are free.
fn pinned(bad: &mut Vec<String>, found: &Value, pin: &str, what: &str) {
    let pin: Value = serde_yaml::from_str(pin).expect("the pin is YAML");
    check(bad, *found == pin, what);
}

/// Keys that would let a failure pass, or change how every script runs.
fn forbidden_keys(bad: &mut Vec<String>, doc: &Value) {
    check(
        bad,
        !has_key(doc, "continue-on-error"),
        "continue-on-error is set",
    );
    check(
        bad,
        doc.get("defaults").is_none(),
        "workflow-level defaults",
    );
    check(bad, doc.get("env").is_none(), "workflow-level env");
}

/// The one permitted hosted name is in gate.runs-on, which is pinned.
fn hosted_names(bad: &mut Vec<String>, mut doc: Value) {
    if let Some(gate) = doc["jobs"]["gate"].as_mapping_mut() {
        gate.remove("runs-on");
    }
    check(bad, !names_hosted(&doc), "a hosted runner is named");
}

fn violations(yaml: &str) -> Vec<String> {
    let doc: Value = serde_yaml::from_str(yaml).expect("ci.yml is YAML");
    let mut bad = Vec::new();
    shared_call(&mut bad, &doc["jobs"]["ci"]);
    other_jobs(&mut bad, &doc["jobs"]);
    let jobs = &doc["jobs"];
    pinned(
        &mut bad,
        &jobs["ci"],
        CI_JOB,
        "ci: differs from the pinned call",
    );
    pinned(
        &mut bad,
        &jobs["gate"],
        GATE,
        "gate: differs from the pinned job",
    );
    pinned(
        &mut bad,
        &jobs["non-lib-tests"],
        NON_LIB,
        "non-lib-tests: differs from the pinned job",
    );
    pinned(
        &mut bad,
        &jobs["feature-matrix"],
        MATRIX,
        "feature-matrix: differs from the pinned job",
    );
    pinned(&mut bad, &doc["on"], EVENTS, "on: not the pinned events");
    forbidden_keys(&mut bad, &doc);
    hosted_names(&mut bad, doc);
    bad
}

#[test]
fn ci_yml_keeps_every_job_on_self_hosted_x64() {
    assert_eq!(violations(CI), Vec::<String>::new());
}

/// Each rule must be able to fail: break one thing, expect its message.
#[test]
fn each_rule_fails_on_a_broken_ci_yml() {
    const GATE_DIFFERS: &str = "gate: differs from the pinned job";
    const COE: &str = "continue-on-error is set";
    const NON_LIB_DIFFERS: &str = "non-lib-tests: differs from the pinned job";
    const MATRIX_DIFFERS: &str = "feature-matrix: differs from the pinned job";
    let cases = [
        // The shared call.
        (
            "/sovereign-ci.yml@",
            "/other.yml@",
            "ci: not the shared CI call",
        ),
        (
            r#"runs_on: '["self-hosted","clean-room","tier2","X64"]'"#,
            r#"runs_on: '["self-hosted","clean-room"]'"#,
            "ci: with.runs_on is not exactly",
        ),
        (
            r#"runs_on: '["self-hosted","clean-room","tier2","X64"]'"#,
            r#"runs_on: '["self-hosted","clean-room","tier2","X64","ARM64"]'"#,
            "ci: with.runs_on is not exactly",
        ),
        (
            "      test_via_coverage: true\n",
            "",
            "ci: differs from the pinned call",
        ),
        // Jobs with their own runner.
        (
            "runs-on: [self-hosted, clean-room, tier2, X64]",
            "runs-on: [self-hosted, clean-room, tier2]",
            "feature-matrix: runs-on is not exactly",
        ),
        (
            "runs-on: [self-hosted, clean-room, tier2, X64]",
            "runs-on: [self-hosted, clean-room, tier2, X64, ARM64]",
            "feature-matrix: runs-on is not exactly",
        ),
        (
            "runs-on: [self-hosted, clean-room, tier2, X64]",
            "runs-on: ubuntu-latest",
            "a hosted runner is named",
        ),
        (
            "\n    if: ${{ !startsWith",
            "\n    x-if: ${{ !startsWith",
            "feature-matrix: no fork guard",
        ),
        (
            "jobs:\n",
            "jobs:\n  extra:\n    runs-on: [self-hosted, clean-room, tier2, X64]\n    steps:\n      - run: cargo test\n",
            "extra: no fork guard",
        ),
        (
            "jobs:\n",
            "jobs:\n  extra:\n    uses: o/r/.github/workflows/x.yml@main\n",
            "extra: a second reusable-workflow call",
        ),
        (
            "  feature-matrix:\n",
            "  other-matrix:\n",
            "feature-matrix: missing",
        ),
        // Anywhere in the file.
        (
            "jobs:\n",
            "defaults:\n  run:\n    shell: sh\njobs:\n",
            "workflow-level defaults",
        ),
        (
            "      - name: Check required jobs\n",
            "      - name: Check required jobs\n        continue-on-error: true\n",
            COE,
        ),
        (
            "      - name: Refuse a fork head (skipped is not passing)\n",
            "      - name: Refuse a fork head (skipped is not passing)\n        continue-on-error: true\n",
            COE,
        ),
        (
            "  feature-matrix:\n",
            "  feature-matrix:\n    continue-on-error: true\n",
            COE,
        ),
        (
            "      - uses: actions/checkout@v5\n",
            "      - uses: actions/checkout@v5\n        continue-on-error: true\n",
            COE,
        ),
        // The gate.
        (
            "ci failed: ${{ needs.ci.result }}\"\n            exit 1",
            "ci failed: ${{ needs.ci.result }}\"\n            exit 0",
            GATE_DIFFERS,
        ),
        (
            "feature-matrix failed: ${{ needs.feature-matrix.result }}\"\n            exit 1",
            "feature-matrix failed: ${{ needs.feature-matrix.result }}\"\n            exit 0",
            GATE_DIFFERS,
        ),
        ("exit 1 # fork", "exit 0 # was exit 1", GATE_DIFFERS),
        ("exit 1 # fork", "exit 1 || true", GATE_DIFFERS),
        (
            "      - name: Check required jobs\n",
            "      - name: Check required jobs\n        env:\n          T: ${{ toJSON(secrets) }}\n",
            GATE_DIFFERS,
        ),
        (
            "      - name: Check required jobs\n",
            "      - name: Check required jobs\n        env:\n          T: ${{ secrets['T'] }}\n",
            GATE_DIFFERS,
        ),
        (
            "      - name: Check required jobs\n",
            "      - name: Check required jobs\n        env:\n          T: ${{ secrets.T }}\n",
            GATE_DIFFERS,
        ),
        (
            "      - name: Check required jobs\n",
            "      - uses: actions/checkout@v5\n      - name: Check required jobs\n",
            GATE_DIFFERS,
        ),
        (
            "      - name: Check required jobs\n        if: ",
            "      - name: Check required jobs\n        x-if: ",
            GATE_DIFFERS,
        ),
        (
            r#"|| fromJSON('["self-hosted","#,
            r#"|| fromJSON('["#,
            GATE_DIFFERS,
        ),
        // Another label set on a same-repo head.
        (
            r#"fromJSON('["self-hosted","gate-light"]')"#,
            r#"fromJSON('["self-hosted","clean-room","tier2","X64"]')"#,
            GATE_DIFFERS,
        ),
        (
            r#"fromJSON('["self-hosted","gate-light"]')"#,
            r#"fromJSON('["self-hosted"]')"#,
            GATE_DIFFERS,
        ),
        (
            r#"fromJSON('["self-hosted","gate-light"]')"#,
            r#"fromJSON('["ubuntu-latest"]')"#,
            GATE_DIFFERS,
        ),
        ("  gate:\n", "  gate:\n    name: other\n", GATE_DIFFERS),
        ("if: always()", "if: success()", GATE_DIFFERS),
        ("needs: [ci, feature-matrix, non-lib-tests]", "needs: [ci]", GATE_DIFFERS),
        (
            "needs: [ci, feature-matrix, non-lib-tests]",
            "needs: [feature-matrix]",
            GATE_DIFFERS,
        ),
        (
            r#"needs.ci.result }}" != "success""#,
            r#"needs.ci.result }}" == "failure""#,
            GATE_DIFFERS,
        ),
        ("permissions: {}", "permissions: write-all", GATE_DIFFERS),
        ("permissions: {}", "x-permissions: {}", GATE_DIFFERS),
        // Gaps of #32.
        (
            "    secrets: inherit\n",
            "      skip_coverage: true\n    secrets: inherit\n",
            "ci: differs from the pinned call",
        ),
        (
            "jobs:\n",
            "env:\n  RUSTFLAGS: --cap-lints=allow\njobs:\n",
            "workflow-level env",
        ),
        (
            "  workflow_dispatch:\n",
            "  workflow_dispatch:\n  pull_request_target:\n",
            "on: not the pinned events",
        ),
        (
            "jobs:\n",
            "jobs:\n  extra:\n    runs-on: [self-hosted, clean-room, tier2, X64]\n    if: ${{ !startsWith(github.event_name, 'pull_request') || github.event.pull_request.head.repo.full_name == github.repository }}\n",
            "extra: not in gate.needs",
        ),
        // The tests no other job runs (#22).
        ("  non-lib-tests:\n", "  other-tests:\n", NON_LIB_DIFFERS),
        ("--bins --test '*'", "--bins", NON_LIB_DIFFERS),
        ("--doc --no-fail-fast", "--doc || true", NON_LIB_DIFFERS),
        ("-- --ignored", "", NON_LIB_DIFFERS),
        ("--skip test_tdg_score", "--skip e2e", NON_LIB_DIFFERS),
        ("}}-nlt", "}}", NON_LIB_DIFFERS),
        (
            "needs: [ci, feature-matrix, non-lib-tests]",
            "needs: [ci, feature-matrix]",
            "non-lib-tests: not in gate.needs",
        ),
        (
            "non-lib-tests failed: ${{ needs.non-lib-tests.result }}\"\n            exit 1",
            "non-lib-tests failed: ${{ needs.non-lib-tests.result }}\"\n            exit 0",
            GATE_DIFFERS,
        ),
        // The one matrix job (#22).
        (
            "cargo test -p pforge-runtime $features",
            "cargo test -p pforge-runtime --lib $features",
            MATRIX_DIFFERS,
        ),
        ("            \"--all-features\" \\\n", "", MATRIX_DIFFERS),
        ("\"--all-features\"", "\"--no-run\"", MATRIX_DIFFERS),
        (
            "cargo test -p pforge-runtime $features",
            "cargo test -p pforge-runtime $features || true",
            MATRIX_DIFFERS,
        ),
        ("exit \"$bad\"", "", MATRIX_DIFFERS),
    ];
    let mut missed = Vec::new();
    for (from, to, message) in cases {
        assert!(CI.contains(from), "ci.yml no longer holds {from:?}");
        let found = violations(&CI.replacen(from, to, 1));
        if !found.iter().any(|v| v.contains(message)) {
            missed.push(format!("{to:?} wants {message:?}, got {found:?}"));
        }
    }
    assert_eq!(missed, Vec::<String>::new());
}

const NIGHTLY: &str = include_str!("../../../.github/workflows/nightly.yml");
const FUZZ: &str = include_str!("../../../.github/workflows/fuzz.yml");
/// Workflows that a timer or a person starts, never a pull request.
const SCHEDULED: [(&str, &str); 2] = [("nightly.yml", NIGHTLY), ("fuzz.yml", FUZZ)];
const THIS_REPO: &str = "github.repository == 'paiml/pforge'";
/// The actions a scheduled workflow may use. A list of what is allowed, so a
/// toolchain action nobody thought of is reported too.
const ACTIONS: [&str; 3] = [
    "actions/checkout",
    "actions/cache",
    "actions/upload-artifact",
];

/// Names of commands that publish. A list of names is no proof; what stops a
/// publish is the missing secret and `contents: read`.
const PUBLISH: [&str; 4] = ["cargo publish", "gh release", "git push", "git tag"];
/// Ways to name a secret or the token, without blanks and in lower case. A
/// checkout uses the token by itself, without any of them.
const SECRETS: [&str; 4] = [
    "secrets",
    "github.token",
    "github['token']",
    "tojson(github)",
];

fn scheduled_violations(yaml: &str) -> Vec<String> {
    let doc: Value = serde_yaml::from_str(yaml).expect("the workflow is YAML");
    let mut bad = Vec::new();
    let read_only = doc["permissions"]
        .as_mapping()
        .is_some_and(|p| p.len() == 1 && doc["permissions"]["contents"].as_str() == Some("read"));
    check(&mut bad, read_only, "permissions are not contents: read");
    let timer_or_hand = doc["on"].as_mapping().is_some_and(|on| {
        on.keys()
            .all(|k| matches!(k.as_str(), Some("schedule" | "workflow_dispatch")))
    });
    check(&mut bad, timer_or_hand, "another trigger");
    for (_, job) in doc["jobs"].as_mapping().expect("jobs") {
        let labels = exactly_the_labels(&job["runs-on"]);
        check(&mut bad, labels, "runs-on is not exactly the four labels");
        check(&mut bad, job["timeout-minutes"].is_u64(), "no timeout");
        check(
            &mut bad,
            job["if"].as_str() == Some(THIS_REPO),
            "no fork guard",
        );
        check(&mut bad, job["permissions"].is_null(), "job permissions");
        for step in job["steps"].as_sequence().into_iter().flatten() {
            let action = step["uses"].as_str().and_then(|u| u.split('@').next());
            let allowed = action.is_none_or(|a| ACTIONS.contains(&a));
            check(&mut bad, allowed, "an action that is not allowed");
            let run = step["run"].as_str().unwrap_or_default();
            let publishes = PUBLISH.iter().any(|c| run.contains(c));
            check(&mut bad, !publishes, "a command that publishes");
        }
    }
    check(&mut bad, !names_hosted(&doc), "a hosted runner is named");
    let text = serde_yaml::to_string(&doc).expect("YAML"); // comments dropped
    check(&mut bad, !text.contains("sudo "), "changes the runner");
    let words = text.to_ascii_lowercase().replace(' ', "");
    let secret = SECRETS.iter().any(|s| words.contains(s));
    check(&mut bad, !secret, "a secret is used");
    let passes = has_key(&doc, "continue-on-error");
    check(&mut bad, !passes, "continue-on-error is set");
    bad
}

#[test]
fn scheduled_workflows_run_on_self_hosted_x64() {
    for (name, yaml) in SCHEDULED {
        assert_eq!(scheduled_violations(yaml), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn each_scheduled_rule_fails_on_a_broken_workflow() {
    const SECRET: &str = "a secret is used";
    const PUBLISHES: &str = "a command that publishes";
    let cases = [
        ("contents: read", "contents: write", "permissions are not"),
        ("  workflow_dispatch:", "  pull_request:", "another trigger"),
        (", X64]", ", X64, ARM64]", "exactly the four labels"),
        ("    timeout-minutes: 45\n", "", "no timeout"),
        (
            "    if: github.repository",
            "    x-if: github.repository",
            "no fork guard",
        ),
        (
            "    steps:",
            "    permissions: write-all\n    steps:",
            "job permissions",
        ),
        (
            "actions/checkout@v5",
            "o/ubuntu-latest@v5",
            "a hosted runner",
        ),
        (
            "actions/checkout@v5",
            "actions-rs/toolchain@v1",
            "an action that is not allowed",
        ),
        (
            "actions/checkout@v5",
            "moonrepo/setup-rust@v1",
            "an action that is not allowed",
        ),
        (
            "run: cargo build",
            "run: sudo cargo build",
            "changes the runner",
        ),
    ];
    let mut missed = Vec::new();
    for (from, to, message) in cases {
        assert!(
            NIGHTLY.contains(from),
            "nightly.yml no longer holds {from:?}"
        );
        let found = scheduled_violations(&NIGHTLY.replacen(from, to, 1));
        if !found.iter().any(|v| v.contains(message)) {
            missed.push(format!("{to:?} wants {message:?}, got {found:?}"));
        }
    }
    // One step more in nightly.yml.
    let steps = [
        (
            "run: a, continue-on-error: true",
            "continue-on-error is set",
        ),
        ("run: a, env: {T: '${{ secrets.T }}'}", SECRET),
        ("run: a, env: {T: \"${{ secrets['T'] }}\"}", SECRET),
        ("run: a, env: {T: '${{ toJSON(secrets) }}'}", SECRET),
        ("run: a, env: {T: '${{ github.token }}'}", SECRET),
        ("run: cargo publish", PUBLISHES),
        ("run: gh release create v1", PUBLISHES),
        ("run: git push", PUBLISHES),
        ("run: git tag v1", PUBLISHES),
    ];
    for (step, message) in steps {
        let added = format!("    steps:\n      - {{{step}}}\n");
        let found = scheduled_violations(&NIGHTLY.replacen("    steps:\n", &added, 1));
        if !found.iter().any(|v| v.contains(message)) {
            missed.push(format!("{step:?} wants {message:?}, got {found:?}"));
        }
    }
    assert_eq!(missed, Vec::<String>::new());
}

// Every job on our runners has a cargo home of its own (#69).

/// A `CARGO_HOME=` on `line`: an `echo` may hand it to later steps, an `export`
/// sets it until this step ends. `writes` says whether a good value is handed on,
/// and whether a bad one is: a bad one needs less, so no redirect hides it.
fn set_home(line: &str, home: &str, writes: (bool, bool), own: &mut bool, env: &mut bool) {
    let good = home.starts_with("$RUNNER_TEMP/") || home.starts_with("${RUNNER_TEMP}/");
    if line.starts_with("echo ") {
        if writes.0 || (writes.1 && !good) {
            *env = good;
        }
    } else {
        *own = good && line.starts_with("export ");
    }
}

/// The lines of `script` without comments, each with whether its output goes to
/// `$GITHUB_ENV`: by its own redirect, or by the one closing its `{ ... }`.
fn env_lines(script: &str) -> Vec<(&str, bool)> {
    let mut block = false;
    let mut lines: Vec<_> = script
        .lines()
        .rev()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let to = line.rsplit_once(">>").map(|(_, to)| to.trim());
            let own = matches!(to, Some("$GITHUB_ENV" | "${GITHUB_ENV}"));
            if line.starts_with('}') {
                block = own;
            }
            let appended = own || block;
            block &= !line.starts_with('{') && !line.ends_with('{');
            (line, appended)
        })
        .collect();
    lines.reverse();
    lines
}

/// What `step` leaves in `$GITHUB_ENV` is `env`; true if it calls cargo while
/// CARGO_HOME is not a folder of the job's own.
fn step_uses_the_shared_home(step: &Value, env: &mut bool) -> bool {
    let script = step["run"].as_str().unwrap_or_default();
    let script = script.replace(['"', '\''], "");
    let mut own = *env && step["env"]["CARGO_HOME"].is_null();
    // A conditional step may not run, so what it writes does not count.
    let runs = step["if"].is_null();
    let named = runs && script.contains("GITHUB_ENV");
    for (line, appended) in env_lines(&script) {
        let writes = (runs && appended, named);
        for word in line.split([' ', '\t', ';', '&', '|', '(', ')', '`']) {
            if let Some(home) = word.strip_prefix("CARGO_HOME=") {
                set_home(line, home, writes, &mut own, env);
            } else if word == "CARGO_HOME" && line.contains("unset ") {
                own = false;
            } else if !own && !word.contains('=') && word.rsplit('/').next() == Some("cargo") {
                return true;
            }
        }
    }
    false
}

fn shared_home_jobs(file: &str, yaml: &str) -> Vec<String> {
    let doc: Value = serde_yaml::from_str(yaml).expect("the workflow is YAML");
    let mut bad = Vec::new();
    for (name, job) in doc["jobs"].as_mapping().expect("jobs") {
        // Only a plain hosted name is not ours; anything unclear counts.
        let runs_on = &job["runs-on"];
        let plain = runs_on.as_str().is_some_and(|r| !r.contains("${{"));
        let mut env = false;
        let mut steps = job["steps"].as_sequence().into_iter().flatten();
        if !(plain && names_hosted(runs_on))
            && steps.any(|step| step_uses_the_shared_home(step, &mut env))
        {
            let name = name.as_str().unwrap_or_default();
            bad.push(format!("{file}: {name}: cargo without its own CARGO_HOME"));
        }
    }
    bad
}

/// Read from the folder, not listed here, so that a new workflow is checked too.
#[test]
fn every_cargo_job_on_our_runners_has_its_own_cargo_home() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.github/workflows");
    let mut read = Vec::new();
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the workflow folder") {
        let path = entry.expect("a folder entry").path();
        if path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
            let name = path.file_name().expect("file name").to_string_lossy();
            let yaml = std::fs::read_to_string(&path).expect("a workflow");
            bad.extend(shared_home_jobs(&name, &yaml));
            read.push(name.into_owned());
        }
    }
    assert!(read.iter().any(|name| name == "ci.yml"), "read {read:?}");
    bad.sort();
    assert_eq!(bad, Vec::<String>::new());
}

#[test]
fn each_cargo_home_rule_fails_on_a_broken_job() {
    use serde_json::json;
    let run = |script: &str| json!({"run": script});
    let to_env = |home: &str| run(&format!("echo \"CARGO_HOME={home}\" >> \"$GITHUB_ENV\""));
    let reported = |runs_on: &str, steps: &[serde_json::Value]| {
        let doc = json!({"jobs": {"j": {"runs-on": runs_on, "steps": steps}}});
        !shared_home_jobs("s.yml", &doc.to_string()).is_empty()
    };
    let (set, cargo) = (to_env("$RUNNER_TEMP/h"), run("cargo build"));
    let broken = [
        // The line is missing.
        vec![cargo.clone()],
        vec![run("v=$(cargo metadata)")],
        vec![run("$HOME/.cargo/bin/cargo build")],
        // A fixed path, also after a good one.
        vec![to_env("~/.cargo"), cargo.clone()],
        vec![set.clone(), to_env("$HOME/.cargo"), cargo.clone()],
        // Set after the first cargo call.
        vec![cargo.clone(), set.clone()],
        vec![run("cargo fetch\nexport CARGO_HOME=$RUNNER_TEMP/h")],
        // $GITHUB_ENV does not reach its own step, and an export ends with it.
        vec![run(
            "echo CARGO_HOME=$RUNNER_TEMP/h >> $GITHUB_ENV\ncargo build",
        )],
        vec![run("export CARGO_HOME=$RUNNER_TEMP/h"), cargo.clone()],
        // A step that may not run, and a step with an `env` of its own.
        vec![json!({"run": set["run"], "if": "false"}), cargo.clone()],
        vec![
            set.clone(),
            json!({"run": "cargo build", "env": {"CARGO_HOME": "/x"}}),
        ],
        // Only printed: what is written is the line, or the block, beside it.
        vec![
            run("echo CARGO_HOME=$RUNNER_TEMP/h\necho A=b >> $GITHUB_ENV"),
            cargo.clone(),
        ],
        vec![
            run("echo CARGO_HOME=$RUNNER_TEMP/h\n{\n  echo A=b\n} >> $GITHUB_ENV"),
            cargo.clone(),
        ],
        // Taken away again before the call.
        vec![set.clone(), run("unset CARGO_HOME\ncargo build")],
        // A `{` that shares its line ends the block upward too.
        vec![
            run("echo CARGO_HOME=$RUNNER_TEMP/h\n{ echo A=b\n} >> $GITHUB_ENV"),
            cargo.clone(),
        ],
        vec![
            run("echo CARGO_HOME=$RUNNER_TEMP/h\ntrue && {\n} >> $GITHUB_ENV"),
            cargo.clone(),
        ],
        // A fixed path after a good one, written in ways the rule does not know.
        vec![
            set.clone(),
            run("echo CARGO_HOME=$HOME/.cargo >> $GITHUB_ENV # shared"),
            cargo.clone(),
        ],
        vec![
            set.clone(),
            run("echo CARGO_HOME=$HOME/.cargo | tee -a \"$GITHUB_ENV\""),
            cargo.clone(),
        ],
    ];
    let missed: Vec<_> = broken
        .iter()
        .filter(|steps| !reported("self-hosted", steps))
        .collect();
    assert!(missed.is_empty(), "not reported: {missed:?}");
    let block = "{\n  echo \"CARGO_HOME=$RUNNER_TEMP/h\"\n} >> \"$GITHUB_ENV\"";
    let good = [
        vec![run(block), cargo.clone()],
        vec![set, cargo.clone()],
        vec![run("export CARGO_HOME=\"$RUNNER_TEMP/h\"\ncargo build")],
        vec![run("# cargo\necho CARGO_TARGET_DIR=$RUNNER_TEMP/cargo")],
    ];
    for steps in good {
        assert!(!reported("self-hosted", &steps), "reported: {steps:?}");
    }
    assert!(reported("${{ matrix.os }}", std::slice::from_ref(&cargo)));
    assert!(!reported("ubuntu-latest", &[cargo]));
    // The rule reads the cargo calls of the loop in `feature-matrix`.
    let bare = CI.replacen("}}-home\" >> \"$GITHUB_ENV\"", "}}-home\"", 1);
    let job = "ci.yml: feature-matrix: cargo without its own CARGO_HOME";
    assert_eq!(shared_home_jobs("ci.yml", &bare), [job]);
}

const BOOK: &str = include_str!("../../../.github/workflows/book.yml");
/// Both jobs of `book.yml`, pinned whole like `gate`: what a step checks out,
/// runs and uploads is what gets published.
const BOOK_BUILD: &str = r#"
name: Build the book
if: github.repository == 'paiml/pforge'
runs-on: [self-hosted, clean-room, tier2, X64]
timeout-minutes: 30
steps:
  - uses: actions/checkout@v5
    with: {persist-credentials: false}
  - name: Isolate the cargo home
    run: echo "CARGO_HOME=$RUNNER_TEMP/book-${{ github.run_id }}-home" >> "$GITHUB_ENV"
  - name: Install mdbook
    run: >-
      cargo install mdbook --version 0.5.2 --locked
      --root "$RUNNER_TEMP/mdbook-${{ github.run_id }}"
      --target-dir "$RUNNER_TEMP/mdbook-target-${{ github.run_id }}"
  - name: Build
    run: |
      set -euo pipefail
      log="$RUNNER_TEMP/mdbook-${{ github.run_id }}.log"
      "$RUNNER_TEMP/mdbook-${{ github.run_id }}/bin/mdbook" build pforge-book \
        -d "$RUNNER_TEMP/book-${{ github.run_id }}" 2>&1 | tee "$log"
      if grep -q '^ERROR' "$log"; then
        echo "::error::mdbook printed an error"
        exit 1
      fi
  - uses: actions/upload-pages-artifact@v5
    with:
      path: ${{ runner.temp }}/book-${{ github.run_id }}
"#;
const BOOK_DEPLOY: &str = r#"
needs: build
name: Deploy to GitHub Pages
if: github.repository == 'paiml/pforge' && github.ref == 'refs/heads/main'
runs-on: [self-hosted, clean-room, tier2, X64]
timeout-minutes: 15
permissions: {pages: write, id-token: write}
environment: {name: github-pages, url: "${{ steps.deployment.outputs.page_url }}"}
steps: [{uses: actions/configure-pages@v6}, {uses: actions/deploy-pages@v5, id: deployment}]
"#;

/// `book.yml` deploys. Its events and concurrency are its own, its two jobs are
/// pinned, and the other scheduled rules hold.
fn book_violations(yaml: &str) -> Vec<String> {
    let doc: Value = serde_yaml::from_str(yaml).expect("book.yml is YAML");
    let mut bad = scheduled_violations(yaml);
    let differs = ["another trigger", "no fork guard", "job permissions"];
    bad.retain(|v| !differs.contains(&v.as_str()) && v != "an action that is not allowed");
    let events = "push: {branches: [main], paths: ['pforge-book/**', .github/workflows/book.yml]}\nworkflow_dispatch:";
    pinned(&mut bad, &doc["on"], events, "other events");
    // Only main shares a group: a run of another ref must not replace one of main's.
    let one = "group: ${{ github.ref == 'refs/heads/main' && 'pages' || github.run_id }}\ncancel-in-progress: false";
    pinned(&mut bad, &doc["concurrency"], one, "concurrency");
    let plain = doc["env"].is_null() && doc["defaults"].is_null();
    check(&mut bad, plain, "workflow env or defaults");
    for (name, pin) in [("build", BOOK_BUILD), ("deploy", BOOK_DEPLOY)] {
        let what = format!("{name}: differs from the pinned job");
        pinned(&mut bad, &doc["jobs"][name], pin, &what);
    }
    let two = doc["jobs"].as_mapping().is_some_and(|j| j.len() == 2);
    check(&mut bad, two, "another job");
    bad
}

#[test]
fn book_yml_deploys_from_main_on_self_hosted_x64() {
    assert_eq!(book_violations(BOOK), Vec::<String>::new());
}

#[test]
fn each_book_rule_fails_on_a_broken_workflow() {
    let cases = [
        (", X64]", "]", "exactly the four labels"),
        (
            "[self-hosted, clean-room, tier2, X64]",
            "ubuntu-latest",
            "a hosted runner",
        ),
        ("  workflow_dispatch:", "  pull_request:", "other events"),
        ("contents: read", "contents: write", "permissions are not"),
        (
            "      pages: write",
            "      actions: write\n      pages: write",
            "deploy: differs",
        ),
        (" && github.ref == 'refs/heads/main'", "", "deploy: differs"),
        (
            "cancel-in-progress: false",
            "cancel-in-progress: true",
            "concurrency",
        ),
        ("    timeout-minutes: 30\n", "", "no timeout"),
        (
            "    steps:",
            "    continue-on-error: true\n    steps:",
            "continue-on-error",
        ),
        (
            "actions/deploy-pages",
            "peaceiris/actions-gh-pages",
            "deploy: differs",
        ),
        (
            "if grep -q '^ERROR'",
            "if false && grep -q '^ERROR'",
            "build: differs",
        ),
        ("set -euo pipefail", "set -eu", "build: differs"),
        (
            "  deploy:",
            "  x:\n    permissions: write-all\n    runs-on: [self-hosted, clean-room, tier2, X64]\n    timeout-minutes: 5\n  deploy:",
            "another job",
        ),
        (
            "${{ github.ref == 'refs/heads/main' && 'pages' || github.run_id }}",
            "pages",
            "concurrency",
        ),
        ("\njobs:", "\nenv: {A: b}\njobs:", "env or defaults"),
        (
            "persist-credentials: false",
            "persist-credentials: false\n          ref: other-branch",
            "build: differs",
        ),
        (
            "path: ${{ runner.temp }}/book-${{ github.run_id }}",
            "path: pforge-book/book",
            "build: differs",
        ),
    ];
    let mut missed = Vec::new();
    for (from, to, message) in cases {
        assert!(BOOK.contains(from), "book.yml no longer holds {from:?}");
        let found = book_violations(&BOOK.replacen(from, to, 1));
        if !found.iter().any(|v| v.contains(message)) {
            missed.push(format!("{to:?} wants {message:?}, got {found:?}"));
        }
    }
    assert_eq!(missed, Vec::<String>::new());
}
