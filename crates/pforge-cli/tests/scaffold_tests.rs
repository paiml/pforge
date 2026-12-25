// TICKET-1001: Project Scaffolding Tests (RED Phase)
// These tests MUST FAIL initially

use std::path::PathBuf;
use std::process::Command;

// Helper to get workspace root
fn workspace_root() -> PathBuf {
    let output = Command::new("cargo")
        .arg("locate-project")
        .arg("--workspace")
        .arg("--message-format=plain")
        .output()
        .expect("Failed to locate workspace");

    let cargo_toml_path = String::from_utf8(output.stdout)
        .expect("Invalid UTF-8")
        .trim()
        .to_string();

    PathBuf::from(cargo_toml_path)
        .parent()
        .expect("Cargo.toml should have parent")
        .to_path_buf()
}

#[test]
#[ignore = "Slow compilation test - excluded from coverage runs"]
fn red_test_workspace_compiles() {
    // Expected: ✅ PASS - Workspace already compiles
    let output = Command::new("cargo")
        .arg("build")
        .arg("--release")
        .output()
        .expect("Failed to run cargo build");

    assert!(output.status.success(), "Workspace should compile");
}

#[test]
fn red_test_workspace_has_correct_members() {
    // Expected: ✅ PASS - Workspace already configured
    let root = workspace_root();
    let cargo_toml =
        std::fs::read_to_string(root.join("Cargo.toml")).expect("Should read root Cargo.toml");

    assert!(cargo_toml.contains("workspace"));
    assert!(cargo_toml.contains("pforge-cli"));
    assert!(cargo_toml.contains("pforge-runtime"));
    assert!(cargo_toml.contains("pforge-codegen"));
    assert!(cargo_toml.contains("pforge-config"));
    assert!(cargo_toml.contains("pforge-macro"));
}

#[test]
fn red_test_pre_commit_hook_exists() {
    // Expected: ✅ PASS - Already created
    let root = workspace_root();
    let hook = root.join("scripts/pre-commit.sh");
    assert!(hook.exists(), "Pre-commit hook should exist");

    let content = std::fs::read_to_string(&hook).expect("Should read pre-commit hook");

    assert!(
        content.contains("pmat") || content.contains("PMAT") || content.contains("cargo"),
        "Pre-commit should reference checks"
    );
}

#[test]
#[ignore = "Slow compilation test - excluded from coverage runs"]
fn red_test_all_crates_compile_independently() {
    // Expected: ✅ PASS - Already compiling
    let crates = vec![
        "pforge-runtime",
        "pforge-config",
        "pforge-codegen",
        "pforge-macro",
        "pforge-cli",
    ];

    for crate_name in crates {
        let output = Command::new("cargo")
            .arg("build")
            .arg("-p")
            .arg(crate_name)
            .output()
            .expect("Failed to run cargo build");

        assert!(
            output.status.success(),
            "Crate {} should compile independently. stderr: {}",
            crate_name,
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
