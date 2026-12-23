# pforge-cli

[![crates.io](https://img.shields.io/crates/v/pforge-cli.svg)](https://crates.io/crates/pforge-cli)

The command-line tool of pforge, a framework for building Model Context Protocol
(MCP) servers from a YAML file.

## Installation

```bash
cargo install pforge-cli
```

The installed command is `pforge`.

## Quick Start

```bash
pforge new my-server
cd my-server
pforge serve
```

This needs a version newer than the published 0.2.2, whose `pforge serve`
refuses the project that `pforge new` writes.

The server speaks MCP over stdin and stdout, so point an MCP client at it.

## Commands

- `pforge new <name>` - create a new project
- `pforge serve` - serve the tools in `pforge.yaml`
- `pforge build` - run `cargo build` for your project; add `--release` for a
  release build

## Native Tools

`pforge serve` runs `cli`, `http` and `pipeline` tools. A `native` tool is Rust
code compiled into your project's own binary. A new project has this handler in
`src/handlers/greet.rs`:

```rust
use pforge_runtime::{Error, Handler, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GreetInput {
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct GreetOutput {
    pub message: String,
}

pub struct GreetHandler;

#[async_trait::async_trait]
impl Handler for GreetHandler {
    type Input = GreetInput;
    type Output = GreetOutput;
    type Error = Error;

    async fn handle(&self, input: Self::Input) -> Result<Self::Output> {
        Ok(GreetOutput {
            message: format!("Hello, {}!", input.name),
        })
    }
}
```

`src/main.rs` registers it as `greet`. To use it, add this entry under `tools`
in `pforge.yaml`:

```yaml
  - type: native
    name: greet
    description: "Greet someone"
    handler:
      path: handlers::greet::GreetHandler
    params:
      name: { type: string, required: true }
```

Then run `pforge build`, and start your binary from the project folder:

```bash
./target/debug/my-server
```

## Documentation

- [User Guide](https://github.com/paiml/pforge/blob/main/docs/USER_GUIDE.md)
- [API Documentation](https://docs.rs/pforge-runtime)
- [Examples](https://github.com/paiml/pforge/tree/main/examples)

## License

MIT
