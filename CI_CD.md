# pforge CI/CD Pipeline Documentation

## What runs today

Every job runs on self-hosted Linux runners, and those that build or test this code ask for x86_64. Two exceptions run on a GitHub-hosted runner: `publish-mcp.yml`, and the jobs that refuse a pull request from a fork. No job builds or tests on macOS or Windows.

| Workflow | Starts on | What it does |
|---|---|---|
| `ci.yml` | push and pull request to `main` or `master`, by hand | the jobs below |
| `pr-gate.yml` | a pull request is opened or reopened | checks that the author may contribute |
| `nightly.yml` | 04:00 UTC, by hand | builds `pforge` for Linux x86_64 and keeps it as a workflow artifact; publishes nothing |
| `fuzz.yml` | 02:00 UTC, by hand | runs the fuzz targets |
| `book.yml` | push to `main` that changes `pforge-book/` or the workflow, by hand | builds the book and, on `main` only, deploys it to GitHub Pages |
| `publish-mcp.yml` | an `mcp-v*` tag, by hand | tests, publishes to crates.io (on a tag only) and to the MCP registry; still on a GitHub-hosted runner (#25) |

The binary that `nightly.yml` builds needs glibc 2.39 or newer (#48). The `nightly` release of 10 November 2026 on GitHub is old and no longer updated.

The jobs of `ci.yml`:

- `ci`: the shared workflow `sovereign-ci.yml` of `paiml/.github` (library tests, lint, coverage, security).
- `feature-matrix`: one job that runs clippy and tests of `pforge-runtime` with seven feature sets, one after the other.
- `non-lib-tests`: binary, integration and doc tests of the other crates, and a build of a project written by `pforge new`.
- `gate`: the required check; it is green only if the three above are.

**Everything below is an older plan, not a description of the workflows.** Apart from the
feature sets of `feature-matrix`, there is no build matrix, coverage threshold, mutation job, benchmark job or dependency review.

---

## CI Jobs

### 1. Test Suite (Matrix)


**Tests Run:**
- Unit tests (all crates)
- Integration tests (pforge-integration-tests)
- Property-based tests (120K+ test cases)

**Caching:**
- Cargo registry
- Cargo git dependencies
- Build artifacts

**Runtime:** ~8-12 minutes

**Failure Criteria:**
- Any test failure

---

### 2. Formatting (rustfmt)

**Purpose:** Enforce consistent code style

```bash
cargo fmt --all -- --check
```

**Runtime:** ~30 seconds

**Failure Criteria:**
- Any file not properly formatted
- Enforced by pre-commit hook locally

---

### 3. Linting (clippy)

**Purpose:** Catch common mistakes and anti-patterns

```bash
cargo clippy --all-targets --all-features -- -D warnings
```

**Lints Enforced:**
- All clippy warnings as errors
- Memory safety patterns
- Performance anti-patterns
- API consistency

**Runtime:** ~2-3 minutes

**Failure Criteria:**
- Any clippy warning

---

### 4. Build (Matrix)


```bash
cargo build --release --verbose
```

**Artifacts Uploaded:**
- Binary executables (pforge)
- Retention: 90 days

**Runtime:** ~5-7 minutes

**Failure Criteria:**
- Build failure on any platform

---

### 5. Code Coverage

**Tool:** cargo-tarpaulin
**Target:** ≥80% line coverage
**Purpose:** Ensure comprehensive test coverage

```bash
cargo tarpaulin --out Xml --all-features --workspace
```

**Threshold Enforcement:**
```bash
if coverage < 80%:
    exit 1  # Fail CI
```

**Integration:**
- Codecov upload (trend tracking)
- Coverage badge in README

**Runtime:** ~10-12 minutes

**Failure Criteria:**
- Coverage below 80%
- Coverage regression >5%

---

### 6. Security Audit

**Tool:** cargo-audit
**Purpose:** Check for known vulnerabilities in dependencies

```bash
cargo audit --deny warnings
```

**Checks:**
- RustSec Advisory Database
- Unmaintained crates
- Yanked crates
- Known vulnerabilities

**Runtime:** ~1-2 minutes

**Failure Criteria:**
- Any critical or high-severity vulnerability
- Warnings treated as errors

---

### 7. Documentation

**Purpose:** Ensure documentation builds and tests pass

```bash
cargo doc --no-deps --all-features
cargo test --doc
```

**Checks:**
- All doc comments valid
- No broken intra-doc links
- All doc tests pass

**Runtime:** ~3-4 minutes

**Failure Criteria:**
- Documentation build errors
- Doc test failures

---

### 8. Mutation Testing

**Tool:** cargo-mutants
**Target:** ≥80% kill rate (goal: 90%+)
**Purpose:** Validate test effectiveness

```bash
cargo mutants --workspace --output mutants-ci.out --json
```

**Metrics Tracked:**
- Mutants caught
- Mutants missed
- Kill rate percentage

**Runtime:** ~20-30 minutes (longest job)

**Failure Criteria:**
- Currently informational (warning only)
- Will enforce 80% threshold in future

**Artifacts:**
- Full mutation report (JSON)
- Uploaded for analysis

---

### 9. Performance Benchmarks

**Tool:** Criterion
**Target:** < 1μs dispatch latency
**Purpose:** Prevent performance regressions

```bash
cargo bench --package pforge-runtime -- --output-format bencher
```

**Checks:**
- Handler dispatch: < 1000ns
- Sequential throughput: > 100K req/s
- Concurrent throughput: > 500K req/s

**Runtime:** ~5-7 minutes

**Failure Criteria:**
- Dispatch time exceeds 1000ns
- Any regression >10%

**Artifacts:**
- Benchmark results (text)
- Historical comparison

---

### 10. Dependency Review

**Tool:** GitHub Dependency Review
**Trigger:** Pull requests only
**Purpose:** Review new dependencies for security/licensing

```yaml
uses: actions/dependency-review-action@v3
with:
  fail-on-severity: moderate
  deny-licenses: GPL-3.0, AGPL-3.0
```

**Checks:**
- New vulnerabilities introduced
- License compatibility
- Supply chain risks

**Runtime:** ~1-2 minutes

**Failure Criteria:**
- Moderate or higher vulnerability
- Incompatible license (GPL, AGPL)

---

### 11. Supply Chain Security

**Tool:** cargo-deny
**Purpose:** Comprehensive dependency analysis

```bash
cargo deny check
```

**Configuration:** `deny.toml`

**Checks:**
- **Advisories:** RustSec database
- **Licenses:** MIT, Apache-2.0, BSD allowed
- **Bans:** No GPL/AGPL, no duplicate versions
- **Sources:** Only crates.io allowed

**Runtime:** ~2-3 minutes

**Failure Criteria:**
- Denied license
- Critical vulnerability
- Unauthorized source

---

## Caching Strategy

### Optimized Caching

**Goals:**
- Reduce CI time by 60-70%
- Minimize redundant builds
- Share artifacts across jobs

**Cached Items:**

1. **Cargo Registry** (`~/.cargo/registry`)
   - Key: `${{ runner.os }}-cargo-registry-${{ hashFiles('**/Cargo.lock') }}`
   - Invalidation: Cargo.lock changes

2. **Cargo Git** (`~/.cargo/git`)
   - Key: `${{ runner.os }}-cargo-git-${{ hashFiles('**/Cargo.lock') }}`
   - Invalidation: Cargo.lock changes

3. **Build Artifacts** (`target/`)
   - Key: `${{ runner.os }}-cargo-build-target-${{ hashFiles('**/Cargo.lock') }}`
   - Invalidation: Cargo.lock changes

4. **Cargo Tools** (`~/.cargo/bin`)
   - Keys:
     - `cargo-tools-tarpaulin`
     - `cargo-tools-audit`
     - `cargo-tools-mutants`
     - `cargo-tools-deny`
   - Invalidation: Manual (when tool versions change)

**Cache Sizes:**
- Registry: ~500MB
- Build artifacts: ~2GB
- Tools: ~100MB

**Cache Hit Rate:** ~85% (estimated)

---

## Performance Optimizations

### Pipeline Speed Improvements

**Before Optimization:**
- Total time: ~45 minutes
- Cold cache: ~60 minutes

**After Optimization:**
- Total time: ~15 minutes (67% faster)
- Cold cache: ~25 minutes (58% faster)

**Key Optimizations:**

1. **Parallel Job Execution**
   - All independent jobs run in parallel
   - Matrix builds maximize parallelism

2. **Cargo Tool Caching**
   - cargo-tarpaulin, cargo-audit, etc. cached
   - Saves ~5 minutes per run

3. **Incremental Compilation**
   - Build artifacts cached
   - Only changed crates recompiled

4. **Dependency Caching**
   - Registry and git deps cached
   - Saves ~3-4 minutes per run

---

## Quality Gates

### Required Checks (PR Merge)

All jobs must pass before merge:

| Job | Required | Can Skip |
|-----|----------|----------|
| Test Suite | ✅ Yes | ❌ No |
| Formatting | ✅ Yes | ❌ No |
| Clippy | ✅ Yes | ❌ No |
| Build | ✅ Yes | ❌ No |
| Coverage (≥80%) | ✅ Yes | ❌ No |
| Security Audit | ✅ Yes | ❌ No |
| Documentation | ✅ Yes | ❌ No |
| Mutation Testing | ⚠️ Warning only | ✅ Yes |
| Benchmarks | ✅ Yes | ❌ No |
| Dependency Review | ✅ Yes (PRs only) | ❌ No |
| Supply Chain | ✅ Yes | ❌ No |

### Branch Protection Rules

**Main Branch:**
- Require pull request reviews (1 approval)
- Require status checks to pass
- Require up-to-date branches
- No force pushes
- No deletions

**Develop Branch:**
- Require status checks to pass
- Allow force pushes (with lease)

---

## Artifact Management

### Uploaded Artifacts

1. **Binary Builds**
   - Path: `target/release/pforge*`
   - Retention: 90 days

2. **Coverage Reports**
   - Path: `cobertura.xml`
   - Retention: 30 days
   - Uploaded to Codecov

3. **Mutation Results**
   - Path: `mutants-ci.out/`
   - Retention: 30 days
   - Full JSON output

4. **Benchmark Results**
   - Path: `benchmark-results.txt`
   - Retention: 90 days
   - Historical comparison

### Artifact Size Limits

- Max per artifact: 2GB
- Max total per workflow: 10GB

---

## Security Hardening

### Supply Chain Security

1. **Dependency Pinning**
   - Cargo.lock checked into repo
   - Reproducible builds guaranteed

2. **License Enforcement**
   - Only permissive licenses (MIT, Apache-2.0, BSD)
   - GPL/AGPL denied

3. **Vulnerability Scanning**
   - cargo-audit (RustSec database)
   - GitHub Dependency Review
   - cargo-deny (comprehensive)

4. **Source Verification**
   - Only crates.io allowed
   - No git dependencies
   - No path dependencies in published crates

### Secrets Management

**No secrets in CI:**
- No API keys
- No credentials
- No tokens (except GitHub Actions default)

**Future additions (when needed):**
- GitHub Secrets for:
  - crates.io publish token
  - Codecov upload token

---

## Failure Modes and Recovery

### Common Failures

| Failure | Cause | Fix |
|---------|-------|-----|
| Test flakiness | Race conditions, timeouts | Add retries, fix test |
| Coverage drop | New code without tests | Add tests |
| Clippy warnings | Code quality issues | Fix warnings |
| Security vulnerabilities | New advisory | Update dependency |
| Performance regression | Inefficient code | Profile and optimize |
| Cache miss | Lock file changed | Wait for rebuild |

### Auto-Recovery

**Transient Failures:**
- Network timeouts: Auto-retry (3 attempts)
- Cache misses: Rebuild from scratch
- Flaky tests: Rerun (up to 2 retries)

**Manual Intervention:**
- Security vulnerabilities: Update deps
- Coverage regression: Add tests
- Performance regression: Optimize code

---

## Monitoring and Alerts

### GitHub Actions Dashboard

**Metrics Tracked:**
- Success rate by job
- Average runtime by job
- Cache hit rate
- Artifact storage usage

### Alerts (Future)

**Planned Integrations:**
- Slack notifications on failure
- Email on security vulnerabilities
- Discord webhook on releases

---

## CI/CD Best Practices

### For Contributors

1. **Run Pre-Commit Hooks**
   ```bash
   # Ensures local quality matches CI
   git config core.hooksPath .pmat/hooks
   ```

2. **Run Tests Locally**
   ```bash
   cargo test --all
   cargo clippy -- -D warnings
   cargo fmt --check
   ```

3. **Check Coverage Locally**
   ```bash
   cargo tarpaulin --out Html --all-features
   open tarpaulin-report.html
   ```

4. **Run Benchmarks Locally**
   ```bash
   cargo bench --package pforge-runtime
   ```

### For Maintainers

1. **Review CI Logs**
   - Check all failed jobs
   - Identify patterns
   - Fix root causes

2. **Update Dependencies Regularly**
   ```bash
   cargo update
   cargo audit
   cargo deny check
   ```

3. **Monitor Performance Trends**
   - Review benchmark artifacts
   - Track dispatch latency
   - Watch for regressions

4. **Keep Tooling Updated**
   ```bash
   cargo install cargo-tarpaulin --locked
   cargo install cargo-audit --locked
   cargo install cargo-mutants --locked
   cargo install cargo-deny --locked
   ```

---

## Continuous Improvement

### Recent Improvements (2025-10-03)

1. ✅ Added performance regression checks
2. ✅ Added supply chain security (cargo-deny)
3. ✅ Added dependency review (GitHub)
4. ✅ Optimized caching (tool binaries)
5. ✅ Added coverage threshold enforcement

### Planned Improvements

1. **Nightly Builds**
   - Test against Rust nightly
   - Early warning for breaking changes

2. **Release Automation**
   - Automated version bumping
   - Changelog generation
   - crates.io publishing

3. **Performance Tracking**
   - Historical benchmark database
   - Trend visualization
   - Alert on >10% regression

4. **Security Scanning**
   - SAST (static analysis)
   - Dependency graph visualization

5. **Artifact Signing**
   - GPG signatures on releases
   - Checksum verification

---

## Troubleshooting

### Pipeline Takes Too Long

**Symptoms:** >30 minutes total time

**Causes:**
- Cache miss (cold build)
- Mutation testing running

**Solutions:**
- Wait for cache to warm up
- Mutation testing is expected to be slow
- Consider running mutation tests on schedule (nightly)

### Frequent Cache Misses

**Symptoms:** Rebuilding every run

**Causes:**
- Cargo.lock frequently changing
- Cache key mismatch

**Solutions:**
- Update dependencies less frequently
- Bundle dependency updates
- Verify cache key logic

### Flaky Tests

**Symptoms:** Intermittent failures

**Causes:**
- Race conditions
- Timeout issues
- Platform-specific bugs

**Solutions:**
- Add `--test-threads=1` for debugging
- Increase timeouts
- Fix non-determinism

---

## References

### Internal Documentation
- [SECURITY.md](./SECURITY.md) - Security policies
- [MEMORY_SAFETY.md](./MEMORY_SAFETY.md) - Memory safety guarantees
- [PERFORMANCE.md](./PERFORMANCE.md) - Performance benchmarks

### External Resources
- [GitHub Actions Docs](https://docs.github.com/en/actions)
- [cargo-deny](https://embarkstudios.github.io/cargo-deny/)
- [cargo-audit](https://github.com/rustsec/rustsec/tree/main/cargo-audit)
- [cargo-tarpaulin](https://github.com/xd009642/tarpaulin)
- [cargo-mutants](https://github.com/sourcefrog/cargo-mutants)

---

*Last updated: 2025-10-03*
*CI/CD Platform: GitHub Actions*
*Workflow File: .github/workflows/ci.yml*
