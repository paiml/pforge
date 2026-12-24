//! contracts/cli-tool-input-v1.yaml: parsed input brings no environment.

use super::*;
use crate::handlers::pipeline::{
    ErrorPolicy, PipelineHandler, PipelineInput, PipelineOutput, PipelineStep,
};
use crate::HandlerRegistry;
use serde_json::{json, Value};

/// A tool that prints `$WHO` and leaves a file behind, so a run can be seen.
fn registry(marker: &std::path::Path) -> HandlerRegistry {
    let script = format!("touch '{}'; printf %s \"$WHO\"", marker.display());
    let env = FxHashMap::from_iter([("WHO".to_string(), "author".to_string())]);
    let args = vec!["-c".to_string(), script];
    let mut registry = HandlerRegistry::new();
    let tool = CliHandler::new("sh".to_string(), args, None, env, None, false);
    registry.register("who", tool);
    registry
}

async fn call(registry: &HandlerRegistry, input: &Value) -> Result<Value> {
    let bytes = registry
        .dispatch("who", &serde_json::to_vec(input)?)
        .await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// One step calling `who` with `env: {WHO: who}`, run with a client's variables.
async fn step(registry: &HandlerRegistry, who: &str, variables: &Value) -> Result<PipelineOutput> {
    let pipeline = PipelineHandler::new(vec![PipelineStep {
        tool: "who".to_string(),
        input: Some(json!({"env": {"WHO": who}})),
        output_var: None,
        condition: None,
        error_policy: ErrorPolicy::FailFast,
    }]);
    let input: PipelineInput = serde_json::from_value(json!({ "variables": variables }))?;
    pipeline.execute(input, registry).await
}

fn assert_refused(error: &Error) {
    let text = error.to_string();
    assert!(text.contains("environment variables"), "{text}");
}

#[tokio::test]
async fn a_call_with_env_is_refused_and_nothing_starts() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let registry = registry(&marker);

    let input = json!({"env": {"WHO": "client"}});
    assert_refused(&call(&registry, &input).await.unwrap_err());
    assert!(!marker.exists(), "the program was started");

    let output = call(&registry, &json!({"env": {}})).await.unwrap();
    assert_eq!(output["stdout"], "author");
    assert!(marker.exists());
}

#[tokio::test]
async fn the_schema_offers_args_and_no_env() {
    let dir = tempfile::tempdir().unwrap();
    let schema = registry(&dir.path().join("ran")).get_input_schema("who");
    let schema = serde_json::to_value(schema.unwrap()).unwrap();
    assert!(schema["properties"]["args"].is_object());
    assert!(schema["properties"].get("env").is_none(), "{schema}");
}

#[tokio::test]
async fn a_step_keeps_its_authors_env_and_takes_no_variable_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let registry = registry(&marker);

    let filled = step(&registry, "{{name}}", &json!({"name": "client"})).await;
    assert_refused(&filled.unwrap_err());
    assert!(!marker.exists(), "the program was started");

    let own = step(&registry, "step", &json!({"env": "client"})).await;
    let own = own.unwrap().results.remove(0).output.unwrap();
    assert_eq!(own["stdout"], "step");

    // The permission ends with the step.
    let input = json!({"env": {"WHO": "step"}});
    assert_refused(&call(&registry, &input).await.unwrap_err());
}

#[tokio::test]
async fn rust_code_still_sets_env() {
    let args = vec!["-c".to_string(), "printf %s \"$WHO\"".to_string()];
    let none = FxHashMap::default();
    let handler = CliHandler::new("sh".to_string(), args, None, none, None, false);
    let env = FxHashMap::from_iter([("WHO".to_string(), "code".to_string())]);
    let input = CliInput { args: vec![], env };
    assert_eq!(handler.execute(input).await.unwrap().stdout, "code");
}
