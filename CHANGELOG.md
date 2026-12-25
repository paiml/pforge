# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

**Changed**

- The published crates declare fewer dependencies: `pforge-codegen` without `syn`, `quote`, `proc-macro2`, `serde`;
  `pforge-config` without `url`; `pforge-macro` without any; `pforge-cli` without `pforge-codegen` and a direct `notify`.
  `tokio`'s `test-util` is a dev-dependency now; the published crates no longer ask for it.
- The jobs this repository defines for our runners use a cargo folder of their own, not a shared one (#69).
- `feature-matrix` is one CI job that runs its seven feature sets in turn with one target dir and one cargo home, not seven jobs that each fetch and build every dependency; a failing `cargo tree` there is now red (#22).
- The workflow tests want each `CARGO_HOME` line appended to `$GITHUB_ENV` and not unset, and pin both book jobs; a book run of another ref no longer shares the group of `main` (#69, #40).
- The test of the workflows now pins the shared CI call and its events, refuses a
  workflow-level `env` and a job `gate` does not need, and lists the actions a
  scheduled workflow may use (#32). A scheduled workflow may also name no secret,
  run no publishing command and continue past no failure, so a fuzzing crash now
  fails its job and uploads the crash files.
- CI now runs the binary, integration and doc tests, and the test that builds a project `pforge new`
  wrote, with the workspace's `Cargo.lock` versions; `gate` requires them (#22). The wire protocol
  tests moved to `pforge-cli`, where cargo always builds the binary they start; before, they skipped
  silently when they did not find it, as happens with Rust 1.100.
- A workflow builds the book with mdbook 0.5.2 and deploys it to GitHub Pages
  from `main` (#40). `book.toml` drops the settings that version refuses.

**Removed**

- The Homebrew, binary download, Docker, AUR and shell completion instructions
  in `INSTALL.md`; crates.io and source remain.
- The committed build output of the book (`pforge-book/book`), which nothing read; `book.yml` builds it from the sources.

**Fixed**

- A program that embeds the runtime gets the signal handling of `pforge serve`
  from `pforge_runtime::run_until_stopped`.
  `McpServer::run` alone still handles no signals (#26).
- The server `pforge new` writes now ends its running command tools on SIGINT,
  SIGTERM and SIGHUP (#65). It needs a `pforge-runtime` with `run_until_stopped`,
  which 0.2.3 does not have: a project written by a `pforge` built from this
  source does not compile against the registry until the next release is
  published.

## [0.2.3] - 2026-12-25

**Changed**

- The nightly workflow builds one Linux x86_64 binary on self-hosted runners and
  no longer publishes a `nightly` release.
- The fuzzing workflow runs on self-hosted x86_64 runners and keeps its nightly
  toolchain in the job folder.
- Command tools no longer take environment variables from the client. A call
  with a non-empty `env` is an error, and `tools/list` no longer offers it. The
  `env` in the configuration and on a `CliInput` built in Rust works as before;
  every `CliInput` parsed from JSON counts as a client's call. A pipeline step's
  `env` must be literal: one a variable is filled into is refused.
- Update `pmcp` to 2.27.2.

**Removed**

- `install.sh`: it downloaded release files that do not exist (#31).

**Fixed**

- `pforge new` followed by `pforge serve` now gives a running server: the
  scaffold declares a `cli` tool. The generated crate is a real server with a
  registered `greet` handler, and its `pforge-*` dependencies carry the version
  of the binary that wrote it
  (#23).
- A `cli` tool no longer outlives the call that started it (#18). On Unix, a
  timeout, the client going away, or SIGINT, SIGTERM or SIGHUP to `pforge serve`
  now kills the tool and what it started. A tool's stdin is now empty instead of
  the server's own, which carries the client's messages.
- `serve` and `dev` leave a signal ignored at start (`nohup`) ignored, and a stop
  signal now ends them by that signal instead of exit code 0 (#34).

## [0.2.2] - 2026-12-17

**Changed**

- `pmcp` requirement raised from 2.18 to 2.27, which excludes earlier releases
  ([release notes](https://github.com/paiml/rust-mcp-sdk/releases/tag/v2.27.0)).
  pforge sets no auth provider, tool authorizer or identity headers.

## [0.2.1] - 2026-08-20

**Fixed**

- **`pforge serve` no longer advertises tools it cannot call.** A `type: native`
  tool's handler is compiled into a *server binary*; the generic `pforge serve`
  has no knowledge of it. The server registered nothing for such tools yet added
  an MCP adapter for them anyway, so `tools/list` returned `hello` while
  `tools/call` answered `-32603 Tool not found: hello`, and `inputSchema.properties`
  was empty because there was no handler type to derive a schema from. `run()`
  now refuses to start, naming the offending tools and the remedy. (#12, #13)
- **`pforge --version` works.** clap's derive emits a version flag only when
  declared, and it never was — so nothing could identify the binary, including
  forjar's `cargo package` resource, which is how every managed tool in the fleet
  is verified. (#9)
- **`--no-default-features` builds.** `sse`, `websocket` and `http-handlers` were
  declared optional and used unconditionally, so they were optional in name only
  and a consumer avoiding reqwest/TLS got a compile error instead of a smaller
  build. Transports that are compiled out now fail at construction with a message
  naming the missing feature, rather than vanishing or panicking. (#10)
- **The fuzzing lane runs all three targets.** `fuzz_handler_dispatch` had failed
  to *build* since `HandlerRegistry::get` was removed, and `continue-on-error`
  turned that into a green tick every day. Building is now a hard gate, separate
  from findings. (#11)

**Added**

- `[package.metadata.transports]` declaring the `cli` and `mcp` interfaces, with
  e2e suites that spawn the release binary rather than calling the library — a
  library-level suite cannot observe whether a transport is reachable from `main`.
- `scripts/dogfood-use.sh` + `scripts/mcp_probe.py`: the release gate that runs
  the workflow `pforge new` itself prints, and asserts the invariant an MCP client
  depends on — every name in `tools/list` must be callable via `tools/call` —
  from both sides.
- A CI `feature-matrix` over all 7 feature configurations, wired into `gate`.
  It targets `-p pforge-runtime`, not `--workspace`: cargo unifies features across
  a workspace build, so a workspace-level matrix passes with the bug present.

## [0.2.0] - 2026-08-16

**Breaking**: `pforge-runtime` re-exports `pmcp` types in its public API —
`create_transport() -> Result<Box<dyn Transport>>` is `pmcp::shared::Transport` —
so moving pmcp 1.8 -> 2.18 changes that signature for consumers. That is why this
is 0.2.0 and not 0.1.5.

### Changed

- **pmcp 1.8 -> 2.18.** Published `pforge-runtime 0.1.4` declared `pmcp: ^1.8`
  non-optionally, so every consumer was held ten releases back and could not opt
  out — and anyone wanting pmcp 2.x elsewhere in their tree compiled two
  incompatible copies of it. Consumers also missed pmcp #316, where a stdio
  server dropped responses to requests it had already accepted once the client
  closed stdin (the ordinary batch/one-shot shape). No source changes were needed
  across pforge's 18 pmcp call sites.
- **trueno-db -> aprender-db.** `trueno-db` was consolidated into the aprender
  monorepo (APR-MONO, 2026-06-12) and is no longer published standalone; the
  crates.io copy is 0.4.0, last touched 2026-04-07, against aprender-db 0.63.0.
  Note for anyone doing the same migration: the PACKAGE renamed, the CRATE did
  not. `aprender-db` declares `[lib] name = "trueno_db"`, so `use trueno_db::...`
  stays correct and changing it to `aprender_db` gives E0433 even though
  `cargo tree` shows the dependency present.
- Every other dependency updated — 214 packages moved, including thiserror 1->2,
  rand 0.8->0.10, reqwest 0.12->0.13, notify 6->8, criterion 0.5->0.8. Only two
  code changes were required: reqwest 0.13 moved `RequestBuilder::query` behind a
  cargo feature, and criterion 0.8 deprecated its `black_box` re-export.

### Fixed

- **`pforge serve` corrupted its own protocol stream.** On a stdio transport
  stdout IS the MCP channel, and `serve` opened by writing five `println!` lines
  into it ahead of the first JSON-RPC frame ("Starting pforge server...",
  the config path, the server name, the transport, the tool count). A tolerant
  client skips them; a strict one fails to parse and reports the server as
  broken. `pforge dev` had the same defect and delegates to `serve`, so its
  output landed in the stream too. Both now write progress to stderr, which is
  what `McpServer::run` already did.
- **RUSTSEC-2026-0098, -0099, -0204**: `rustls-webpki` 0.103.10 (name-constraint
  bypasses for URI and wildcard names) and `crossbeam-epoch` 0.9.18 (invalid
  pointer dereference). Both transitive, so a library consumer resolving their
  own tree was already getting patched versions; this binds the lockfile for
  `cargo install --locked pforge`.
- Coverage no longer runs `cargo llvm-cov nextest`, which spawns a process per
  test binary and produces a profraw explosion. `PROPTEST_CASES` and
  `QUICKCHECK_TESTS` are pinned so a green property run means the same amount of
  searching on every machine.

### Added

- **Tests that prove pforge is an MCP server.** The suite had 228 tests and none
  of them had exchanged a JSON-RPC frame with a running server — every one
  stopped a layer below the protocol. `e2e_test.rs::test_stdio_transport_config`
  is the clearest case: its name says end-to-end, its body deserializes YAML and
  asserts an enum value. `mcp_protocol_test.rs` spawns the real binary, speaks
  MCP over stdin/stdout and asserts on the bytes returned. It found the stdout
  bug above on its first honest run.

## [0.1.4] - 2024-12-06

### Fixed
- **BREAKING**: Fixed pmcp 1.8.6 compatibility in pforge-runtime (#1)
  - `ToolInfo` struct is now non-exhaustive in pmcp 1.8.6
  - Updated to use `ToolInfo::new()` constructor instead of struct literal
  - Bumped pmcp dependency from 1.6 to 1.8

## [0.1.3] - 2024-12-06

### Added
- TTL support for TruenoKvStateManager with automatic key expiration
- Timeout configuration (`timeout_ms`) for CLI and HTTP handlers
- Pipeline handler registration with PipelineHandlerAdapter
- Schema generation for MCP tools from registry
- Pipeline code generation with full step configuration
- PMAT compliance configuration (`.pmat-metrics.toml`)
- Workspace-level lints configuration
- Clippy configuration (`.clippy.toml`) with disallowed methods
- Feature flags for optional dependencies

### Changed
- HttpHandler now accepts timeout_ms parameter for request timeouts
- PforgeToolAdapter now fetches actual schemas from registry
- Updated book documentation for trueno-db TTL and HTTP timeout features
- 228 tests passing with 90.70% coverage

## [0.1.2] - 2024-12-05

### Added
- MCP registry publishing automation
- Comprehensive MCP registry publishing documentation
- MCP registry verification queries

### Fixed
- CI failures with tool installs
- Tarpaulin timeout issues for slow compilation tests
- GitHub Actions workflow failures

### Changed
- Updated server.json to use latest MCP registry schema
- Added comprehensive crate documentation

## [0.1.1] - 2024-12-04

### Added
- Quality deep dive with 91% coverage
- A+ grade achievement
- EXTREME TDD methodology chapters

### Changed
- Bumped version for quality improvements release
- Updated ROADMAP for v0.1.1 release

## [0.1.0] - 2024-12-03

### Added
- Initial production-ready release
- Zero-boilerplate MCP server framework
- Declarative YAML configuration
- Native, CLI, HTTP, and Pipeline handler types
- Multi-transport support (stdio, SSE, WebSocket)
- Language bridges for Python, Go, and Node.js
- PMAT quality enforcement integration
- Comprehensive telemetry and observability infrastructure
- Package distribution infrastructure
- Example servers:
  - Hello World (minimal viable server)
  - Calculator (arithmetic operations)
  - REST API Proxy (HTTP handler example)
  - PMAT Analysis Server (code analysis integration)
  - Polyglot Multi-Language Server (bridge examples)
  - Production-Ready Full-Featured Server

### Performance
- Tool dispatch < 1μs (hot path)
- Cold start < 100ms
- Config parse < 10ms
- Memory baseline < 512KB
- Throughput > 100K req/s (sequential)
- Throughput > 500K req/s (concurrent, 8-core)

### Quality
- 80%+ test coverage
- TDG score: 96/100
- Cyclomatic complexity max: 9
- Zero SATD comments
- A+ PMAT grade

[Unreleased]: https://github.com/paiml/pforge/compare/v0.2.3...HEAD
[0.2.3]: https://github.com/paiml/pforge/compare/v0.2.2...v0.2.3
[0.1.2]: https://github.com/paiml/pforge/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/paiml/pforge/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/paiml/pforge/releases/tag/v0.1.0
