# pforge Release Process

**Last Updated**: 2025-10-03
**Version**: 0.1.0

---

## Table of Contents

1. [Overview](#overview)
2. [Release Schedule](#release-schedule)
3. [Release Process](#release-process)
4. [Versioning](#versioning)
5. [Quality Gates](#quality-gates)
6. [Post-Release](#post-release)
7. [Hotfix Releases](#hotfix-releases)

---

## Overview

pforge follows [Semantic Versioning 2.0.0](https://semver.org/).

### Release Artifacts

A release is the crates on crates.io and their API docs on docs.rs. No workflow
builds release binaries or creates a GitHub release.
The [book](https://paiml.github.io/pforge) follows `main`, not the release: read the page back after a release.

---

## Release Schedule

### Regular Releases

| Release Type | Frequency | Example | Breaking Changes |
|--------------|-----------|---------|------------------|
| **Major** | As needed | 1.0.0 → 2.0.0 | ✅ Yes |
| **Minor** | Monthly | 1.0.0 → 1.1.0 | ❌ No |
| **Patch** | As needed | 1.0.0 → 1.0.1 | ❌ No |

### Pre-1.0 Releases

During 0.x.x phase:
- **Minor** releases (0.1.0 → 0.2.0) may include breaking changes
- **Patch** releases (0.1.0 → 0.1.1) are backwards compatible
- Aim for 1.0.0 when API is stable

---

## Release Process

A release is made with `scripts/release.sh`, in four steps. It tags and publishes
only a commit whose required check `gate` is green.

**Step 1**: Prepare, on a branch

```bash
./scripts/release.sh X.Y.Z
```

The script checks the version format and that the working directory is clean,
sets the version in the Cargo.toml files, updates Cargo.lock, runs the tests,
clippy and the format check, and commits. It makes no tag. Update `CHANGELOG.md`
yourself, push the branch, open a pull request and merge it.

**Step 2**: Check the merged commit

```bash
./scripts/release.sh check <sha>   # the full 40-character sha
```

It exits 0 only if `gate` is green on exactly that commit.

**Step 3**: Tag, on the merged `main`

```bash
git checkout main && git pull
./scripts/release.sh tag X.Y.Z
```

The tag `vX.Y.Z` is made only on a clean tree at the freshly fetched
`origin/main`, with that workspace version and a green `gate`. Build the tagged
commit in a clean environment, then `git push origin vX.Y.Z`. A `v*` tag starts
no workflow.

**Step 4**: Publish the crates

```bash
./scripts/release.sh publish X.Y.Z
```

It needs a clean tree, `HEAD` at the commit of the tag and a green `gate`. It
publishes `pforge-config`, `pforge-macro`, `pforge-runtime`, `pforge-codegen` and
`pforge-cli` in that order, with the locked versions, and uses only cargo's own
credentials file. It skips a version that crates.io already has and stops at the
first failure.

`publish-mcp.yml` is a separate path: a tag `mcp-v*` starts it, and it publishes
the crates and the MCP registry entry.

---

## Versioning

### Semantic Versioning

Given version **MAJOR.MINOR.PATCH**:

1. **MAJOR**: Incompatible API changes
2. **MINOR**: Backwards-compatible functionality
3. **PATCH**: Backwards-compatible bug fixes

### Examples

**Patch Release** (0.1.0 → 0.1.1):
- Bug fixes
- Performance improvements
- Documentation updates
- No API changes

**Minor Release** (0.1.0 → 0.2.0):
- New features
- Deprecations (with warnings)
- Internal refactoring
- API additions (backwards-compatible)

**Major Release** (0.9.0 → 1.0.0):
- Breaking API changes
- Removed deprecated features
- Architectural changes

### Version Constraints

**Cargo.toml**:
```toml
[dependencies]
pforge-runtime = "0.1"      # ^0.1.0 (any 0.1.x)
pforge-runtime = "0.1.5"    # ^0.1.5 (>= 0.1.5, < 0.2.0)
pforge-runtime = "~0.1.5"   # >= 0.1.5, < 0.2.0
pforge-runtime = "=0.1.5"   # Exactly 0.1.5
```

---

## Quality Gates

All releases must pass:

### 1. Test Suite (Required)

```bash
cargo test --all --release
```

- Unit tests
- Integration tests (54 tests)
- Property-based tests (120K cases)
- Doc tests

**Failure = Release Blocked**

### 2. Linting (Required)

```bash
cargo clippy --all-targets --all-features -- -D warnings
```

- Zero clippy warnings
- All lints enforced

**Failure = Release Blocked**

### 3. Formatting (Required)

```bash
cargo fmt --all -- --check
```

- Consistent formatting
- rustfmt config enforced

**Failure = Release Blocked**

### 4. Security Audit (Required)

```bash
cargo audit
```

- Zero critical vulnerabilities
- Zero high-severity vulnerabilities

**Failure = Release Blocked**

### 5. Coverage (Recommended)

```bash
cargo tarpaulin --out Html
```

- Target: ≥80% line coverage
- Informational (doesn't block)

### 6. Benchmarks (Recommended)

```bash
cargo bench --package pforge-runtime
```

- Verify no performance regressions
- Informational (doesn't block)

---

## Post-Release

### Verification

After publishing:

1. **Check crates.io**
   - Visit: https://crates.io/crates/pforge-cli
   - Verify new version published
   - Check all 5 crates published successfully

2. **Check docs.rs**
   - Visit: https://docs.rs/pforge-runtime
   - Verify docs built for new version

3. **Test Installation**
   ```bash
   cargo install pforge-cli
   pforge --version  # Should show new version
   ```

### Announcement

1. **Social Media** (Optional)
   - Twitter/X announcement
   - Reddit (r/rust)
   - Discord community

2. **Documentation Updates**
   - Update README badges if needed
   - Update version references in docs

### Monitor

Track for 24-48 hours:
- GitHub Issues (bug reports)
- crates.io download stats
- docs.rs build status

---

## Hotfix Releases

A hotfix is a patch release. Fix the bug on a branch from `main`, with a test,
merge it through a pull request, and then follow the
[Release Process](#release-process). The script tags only the head of `main`.

---

## Troubleshooting

### Crates Not Publishing

**Symptoms**: the publish step of `publish-mcp.yml` fails

**Causes**:
- Missing `CARGO_TOKEN` secret (the workflow)
- Version already published
- Dependency not available yet

**Solutions**:
```bash
# Verify token is set in GitHub Secrets
# Settings → Secrets → CARGO_TOKEN

# Check crates.io manually
# Dependency publishing order: config → macro → runtime → codegen → cli

# The workflow waits for each crate to appear before the next one
```

### Version Mismatch

**Symptoms**: Installed version doesn't match release

**Causes**:
- Cargo cache
- crates.io index delay

**Solutions**:
```bash
# Clear cargo cache
cargo clean
rm -rf ~/.cargo/registry/cache
rm -rf ~/.cargo/git

# Update index
cargo search pforge-cli

# Force specific version
cargo install pforge-cli --version 0.2.0 --force
```

---

## Rollback

If a release has critical issues:

### 1. Yank from crates.io

```bash
cargo yank --vers 0.2.0 pforge-cli
cargo yank --vers 0.2.0 pforge-runtime
# ... (all crates)
```

**Note**: Yanking prevents new downloads but doesn't break existing users

### 2. Create Fix Release

Fix the problem on `main` and make the next patch version with the
[Release Process](#release-process).

---

## Checklist

Before releasing, ensure:

- [ ] All tests pass (`cargo test --all --release`)
- [ ] No clippy warnings (`cargo clippy --all-targets --all-features -- -D warnings`)
- [ ] Formatting correct (`cargo fmt --all -- --check`)
- [ ] No security issues (`cargo audit`)
- [ ] Version and Cargo.lock set by `scripts/release.sh X.Y.Z`
- [ ] CHANGELOG.md updated
- [ ] Working directory clean (`git status`)
- [ ] `gate` green on the commit to tag (`scripts/release.sh check <sha>`)

After releasing, verify:

- [ ] Crates published to crates.io (all 5)
- [ ] Docs built on docs.rs
- [ ] Installation works (`cargo install pforge-cli`)
- [ ] Version correct (`pforge --version`)

---

## References

- [Semantic Versioning](https://semver.org/)
- [Cargo Publishing](https://doc.rust-lang.org/cargo/reference/publishing.html)
- [GitHub Releases](https://docs.github.com/en/repositories/releasing-projects-on-github)

---

**Last Updated**: 2025-10-03
**Maintained by**: pforge team
