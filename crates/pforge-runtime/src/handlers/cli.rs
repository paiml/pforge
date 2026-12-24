use crate::{Error, Result};
use rustc_hash::FxHashMap;
use schemars::JsonSchema;
use serde::{de::Error as _, Deserialize, Deserializer, Serialize};
use std::process::Stdio;
use tokio::process::Command;
use tokio::time::{timeout, Duration};

#[derive(Debug, Clone)]
pub struct CliHandler {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: FxHashMap<String, String>,
    pub timeout_ms: Option<u64>,
    pub stream: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CliInput {
    #[serde(default)]
    pub args: Vec<String>,
    /// For Rust callers. Parsed input (a client's call) may not fill it.
    #[serde(default, deserialize_with = "authors_env_only")]
    #[schemars(skip)]
    pub env: FxHashMap<String, String>,
}

tokio::task_local! {
    /// The `env` its author wrote into the pipeline step being dispatched.
    pub(crate) static AUTHOR_ENV: FxHashMap<String, String>;
}

/// Accepts an empty `env`, or exactly the one in [`AUTHOR_ENV`].
fn authors_env_only<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<FxHashMap<String, String>, D::Error> {
    let env = FxHashMap::<String, String>::deserialize(deserializer)?;
    if env.is_empty() || AUTHOR_ENV.try_with(|own| *own == env).unwrap_or(false) {
        return Ok(env);
    }
    Err(D::Error::custom(
        "command tools do not take environment variables from the client; \
         set `env` in the server's configuration",
    ))
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CliOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl CliHandler {
    pub fn new(
        command: String,
        args: Vec<String>,
        cwd: Option<String>,
        env: FxHashMap<String, String>,
        timeout_ms: Option<u64>,
        stream: bool,
    ) -> Self {
        Self {
            command,
            args,
            cwd,
            env,
            timeout_ms,
            stream,
        }
    }

    pub async fn execute(&self, input: CliInput) -> Result<CliOutput> {
        let mut cmd = Command::new(&self.command);

        // Add base args
        cmd.args(&self.args);

        // Add input args
        cmd.args(&input.args);

        // Set working directory
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }

        // Set environment variables (base + input)
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        for (k, v) in &input.env {
            cmd.env(k, v);
        }

        // Configure stdio
        // The server's own stdin is the client's JSON-RPC stream.
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        // An abandoned call (timeout, server shutdown) must end the tool, and
        // on Unix everything the tool started.
        cmd.kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);

        // Execute with timeout
        let exec_future = async {
            let failed = |e: std::io::Error| {
                Error::Handler(format!(
                    "Failed to execute command '{}': {}",
                    self.command, e
                ))
            };
            let child = cmd.spawn().map_err(failed)?;
            let mut group = ProcessGroup(child.id());
            let output = child.wait_with_output().await.map_err(failed)?;
            // It finished: whatever it detached on purpose is left alone.
            group.0 = None;

            Ok::<_, Error>(CliOutput {
                stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                exit_code: output.status.code().unwrap_or(-1),
            })
        };

        if let Some(timeout_ms) = self.timeout_ms {
            timeout(Duration::from_millis(timeout_ms), exec_future)
                .await
                .map_err(|_| Error::Timeout)?
        } else {
            exec_future.await
        }
    }
}

/// Kills a tool's whole process group when the call is dropped unfinished.
/// `kill_on_drop` alone reaches only the direct child.
#[cfg_attr(not(unix), allow(dead_code))]
struct ProcessGroup(Option<u32>);

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.0 {
            // The shell's `kill` needs neither `unsafe` nor a new dependency.
            // Its output is discarded: stdout is the MCP channel.
            let _ = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("kill -s KILL -- -{pgid}")])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_cli_handler_new() {
        let handler = CliHandler::new(
            "echo".to_string(),
            vec!["hello".to_string()],
            None,
            FxHashMap::default(),
            None,
            false,
        );

        assert_eq!(handler.command, "echo");
        assert_eq!(handler.args.len(), 1);
        assert_eq!(handler.args[0], "hello");
        assert!(handler.cwd.is_none());
        assert!(handler.env.is_empty());
        assert!(handler.timeout_ms.is_none());
        assert!(!handler.stream);
    }

    #[tokio::test]
    async fn test_cli_handler_execute_simple() {
        let handler = CliHandler::new(
            "echo".to_string(),
            vec!["hello".to_string()],
            None,
            FxHashMap::default(),
            None,
            false,
        );

        let input = CliInput {
            args: vec![],
            env: FxHashMap::default(),
        };

        let result = handler.execute(input).await;
        assert!(result.is_ok());

        let output = result.unwrap();
        assert!(output.stdout.contains("hello"));
        assert_eq!(output.exit_code, 0);
    }

    #[tokio::test]
    async fn test_cli_handler_execute_with_input_args() {
        let handler = CliHandler::new(
            "echo".to_string(),
            vec![],
            None,
            FxHashMap::default(),
            None,
            false,
        );

        let input = CliInput {
            args: vec!["test".to_string(), "message".to_string()],
            env: FxHashMap::default(),
        };

        let result = handler.execute(input).await;
        assert!(result.is_ok());

        let output = result.unwrap();
        assert!(output.stdout.contains("test"));
        assert!(output.stdout.contains("message"));
    }

    #[tokio::test]
    async fn test_cli_handler_execute_with_timeout() {
        let handler = CliHandler::new(
            "sleep".to_string(),
            vec!["2".to_string()],
            None,
            FxHashMap::default(),
            Some(100), // 100ms timeout
            false,
        );

        let input = CliInput {
            args: vec![],
            env: FxHashMap::default(),
        };

        let result = handler.execute(input).await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), Error::Timeout));
    }

    #[tokio::test]
    async fn test_cli_handler_execute_invalid_command() {
        let handler = CliHandler::new(
            "nonexistent_command_that_should_fail".to_string(),
            vec![],
            None,
            FxHashMap::default(),
            None,
            false,
        );

        let input = CliInput {
            args: vec![],
            env: FxHashMap::default(),
        };

        let result = handler.execute(input).await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), Error::Handler(_)));
    }

    #[tokio::test]
    async fn test_cli_handler_with_env() {
        let mut env = FxHashMap::default();
        env.insert("TEST_VAR".to_string(), "test_value".to_string());

        let handler = CliHandler::new(
            "sh".to_string(),
            vec!["-c".to_string(), "echo $TEST_VAR".to_string()],
            None,
            env,
            None,
            false,
        );

        let input = CliInput {
            args: vec![],
            env: FxHashMap::default(),
        };

        let result = handler.execute(input).await;
        assert!(result.is_ok());

        let output = result.unwrap();
        assert!(output.stdout.contains("test_value"));
    }
}

/// paiml/pforge#18: no tool process may outlive the request that started it.
#[cfg(all(test, unix))]
mod lifecycle_tests;

#[cfg(all(test, unix))]
mod client_env_tests;
