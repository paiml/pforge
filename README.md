# pforge

A framework for building Model Context Protocol (MCP) servers from a YAML file.

[![CI](https://github.com/paiml/pforge/actions/workflows/ci.yml/badge.svg)](https://github.com/paiml/pforge/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/pforge-cli.svg)](https://crates.io/crates/pforge-cli)
[![crates.io](https://img.shields.io/crates/v/pforge-runtime.svg)](https://crates.io/crates/pforge-runtime)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## What is pforge?

You declare the tools of an MCP server in `pforge.yaml`. pforge reads the file
and serves those tools. The MCP protocol is handled by
[pmcp](https://github.com/paiml/rust-mcp-sdk).

## Installation

```bash
# From crates.io
cargo install pforge-cli

# From source
git clone https://github.com/paiml/pforge
cd pforge
cargo install --path crates/pforge-cli
```

## Quick Start

```bash
pforge new my-server
cd my-server
pforge serve
```

The server speaks MCP over stdin and stdout, so point an MCP client at it.

The new project has one tool, which runs a command:

```yaml
forge:
  name: my-server
  version: 0.1.0
  transport: stdio

tools:
  - type: cli
    name: hello
    description: "Say hello"
    command: echo
    args: ["Hello from my-server!"]
```

## Tool Types

- **cli** - run a command
- **http** - send a request to a fixed URL
- **pipeline** - run other tools in order
- **native** - call a Rust handler

`pforge serve` runs `cli`, `http` and `pipeline` tools.

## Native Tools

A `native` tool is Rust code compiled into your project's own binary.
`pforge serve` refuses to start when `pforge.yaml` declares one.

The new project has a handler in `src/handlers/greet.rs`, and `src/main.rs`
registers it as `greet`. To use it, add this entry under `tools` in
`pforge.yaml`:

```yaml
  - type: native
    name: greet
    description: "Greet someone"
    handler:
      path: handlers::greet::GreetHandler
    params:
      name: { type: string, required: true }
```

Then build, and start your binary from the project folder:

```bash
pforge build
./target/debug/my-server
```

Until `pforge-runtime` 0.2.4 is on crates.io, a project made by a `pforge`
installed from this source does not compile; one made by the released `pforge` does.

For a new handler, write it in `src/handlers/`, register it in `src/main.rs`,
and declare a tool with the same name in `pforge.yaml`.

## Language Bridges

`bridges/` holds experimental wrappers for Deno, Python and Go around the C
library in `crates/pforge-bridge`. They are not MCP servers. The library cannot
register a handler yet, so a call into it only echoes the handler name and the
input size.

The Deno wrapper can also run TypeScript handlers in its own process. See
[bridges/deno/README.md](bridges/deno/README.md).

## Documentation

- [Book](https://paiml.github.io/pforge)
- [Architecture](docs/ARCHITECTURE.md)
- [User Guide](docs/USER_GUIDE.md)

## Examples

- [hello-world](examples/hello-world/) - a `native` tool and a `cli` tool. Run
  `cargo run` in its folder.
- [calculator](examples/calculator/) - arithmetic handlers with tests. It is a
  library and starts no server.

## Contributing

Contributions are welcome. Read [CLAUDE.md](CLAUDE.md) for the development
standards. Before you open a pull request, run:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all
```

## License

MIT - see [LICENSE](LICENSE)

## Acknowledgments

Built on [pmcp](https://github.com/paiml/rust-mcp-sdk) by Pragmatic AI Labs.
