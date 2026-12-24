//! Checks on the repository itself. They are library tests because shared CI
//! runs only `cargo test --lib`.

#[cfg(test)]
mod ci_workflow_tests;
mod readme_tests;

#[cfg(test)]
mod release_script_tests;
