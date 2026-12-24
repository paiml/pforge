#!/bin/bash
# pforge Release Script. Contract: contracts/release-gate-v1.yaml
#
# Usage:
#   ./scripts/release.sh X.Y.Z          bump, test, commit (open a pull request)
#   ./scripts/release.sh tag X.Y.Z      tag origin/main once its gate is green
#   ./scripts/release.sh publish X.Y.Z  publish the tagged commit to crates.io
#   ./scripts/release.sh check <sha>    is `gate` green on this commit?

set -e

refuse() { echo "REFUSE: $*"; exit 1; }

check_gate() {
    local rows slug status conclusion seen=""
    [[ "$1" =~ ^[0-9a-f]{40}$ ]] || refuse "not a full commit sha: '$1'"
    rows=$(gh api --paginate "repos/paiml/pforge/commits/$1/check-runs?check_name=gate&filter=latest&per_page=100" \
        --jq '.check_runs[] | "\(.app.slug) \(.status) \(.conclusion)"') || refuse "cannot read the check runs of $1"
    while read -r slug status conclusion; do
        [ "$slug" = github-actions ] || continue
        [ "$status $conclusion" = "completed success" ] || refuse "gate on $1 is $status $conclusion"
        seen=yes
    done <<<"$rows"
    [ -n "$seen" ] || refuse "no gate run from github-actions on $1"
    echo "gate is green on $1"
}

require_release() {
    local dirty found
    dirty=$(git status --porcelain) || refuse "cannot read the working directory"
    [ -z "$dirty" ] || refuse "working directory not clean"
    found=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
    [ "$found" = "$1" ] || refuse "Cargo.toml has version '$found', not $1"
}

tag_release() {
    local head tagged
    require_release "$1"
    git fetch -q --tags origin || refuse "cannot fetch origin"
    head=$(git rev-parse HEAD)
    [ "$head" = "$(git rev-parse refs/remotes/origin/main)" ] || refuse "HEAD is not origin/main"
    check_gate "$head"
    if tagged=$(git rev-parse -q --verify "refs/tags/v$1^{commit}"); then
        [ "$tagged" = "$head" ] || refuse "tag v$1 is on another commit"
        echo "tag v$1 already exists on HEAD"
    else
        git tag -a "v$1" -m "Release v$1"
        echo "tag v$1 created"
    fi
    echo "Run a clean-room build of the tagged commit before publishing."
    echo "Then: git push origin v$1 && ./scripts/release.sh publish $1"
}

# Dependency order. pforge-integration-tests and the examples are publish = false.
# pforge-bridge is left out, as in publish-mcp.yml: publishing it is its own decision.
# The token comes from the credentials file of cargo only, the versions from Cargo.lock.
publish_release() {
    local head pkg code
    require_release "$1"
    head=$(git rev-parse HEAD)
    [ "$(git rev-parse -q --verify "refs/tags/v$1^{commit}")" = "$head" ] || refuse "HEAD is not the commit of tag v$1"
    check_gate "$head"
    for pkg in pforge-config pforge-macro pforge-runtime pforge-codegen pforge-cli; do
        code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 30 -A pforge-release \
            "https://crates.io/api/v1/crates/$pkg/$1") || code=000
        case "$code" in
            200) echo "skip $pkg $1 (already on crates.io)" ;;
            404) env -u CARGO_REGISTRY_TOKEN cargo publish --locked -p "$pkg" ||
                refuse "cargo publish -p $pkg failed, stopping" ;;
            *) refuse "crates.io lookup of $pkg $1 failed (HTTP $code), stopping" ;;
        esac
    done
}

case "$1" in
    check) check_gate "$2"; exit 0 ;;
    tag) tag_release "$2"; exit 0 ;;
    publish) publish_release "$2"; exit 0 ;;
esac

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Check if version argument provided
if [ -z "$1" ]; then
    echo -e "${RED}Error: Version argument required${NC}"
    echo "Usage: ./scripts/release.sh <version>"
    echo "Example: ./scripts/release.sh 0.2.0"
    exit 1
fi

NEW_VERSION="$1"

echo -e "${GREEN}╔═══════════════════════════════════════╗${NC}"
echo -e "${GREEN}║   pforge Release Automation          ║${NC}"
echo -e "${GREEN}║   Version: ${NEW_VERSION}                 ║${NC}"
echo -e "${GREEN}╚═══════════════════════════════════════╝${NC}"
echo ""

# Validate version format
if ! echo "$NEW_VERSION" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
    echo -e "${RED}Error: Invalid version format${NC}"
    echo "Version must be in format: X.Y.Z (e.g., 0.2.0)"
    exit 1
fi

# Check if working directory is clean
if [ -n "$(git status --porcelain)" ]; then
    echo -e "${RED}Error: Working directory not clean${NC}"
    echo "Please commit or stash changes before releasing"
    git status --short
    exit 1
fi

# The bump goes through a pull request, so ask before committing on main
CURRENT_BRANCH=$(git branch --show-current)
if [ "$CURRENT_BRANCH" = "main" ]; then
    echo -e "${YELLOW}Warning: on main; a release commit goes through a pull request${NC}"
    read -p "Continue anyway? (y/N) " -n 1 -r
    echo
    if [[ ! $REPLY =~ ^[Yy]$ ]]; then
        exit 1
    fi
fi

echo -e "${GREEN}✓${NC} Working directory clean"
echo -e "${GREEN}✓${NC} On branch: $CURRENT_BRANCH"
echo ""

# Update version in Cargo.toml files
echo -e "${YELLOW}→${NC} Updating version in Cargo.toml files..."

# Workspace Cargo.toml
sed -i "s/^version = \".*\"/version = \"$NEW_VERSION\"/" Cargo.toml

# Update all crate Cargo.toml files
for crate_toml in crates/*/Cargo.toml; do
    sed -i "s/^version = \".*\"/version = \"$NEW_VERSION\"/" "$crate_toml"
    echo "  Updated: $crate_toml"
done

echo -e "${GREEN}✓${NC} Version updated to $NEW_VERSION"
echo ""

# Update Cargo.lock
echo -e "${YELLOW}→${NC} Updating Cargo.lock..."
cargo check --quiet
echo -e "${GREEN}✓${NC} Cargo.lock updated"
echo ""

# Run tests
echo -e "${YELLOW}→${NC} Running tests..."
if cargo test --all --quiet; then
    echo -e "${GREEN}✓${NC} All tests passed"
else
    echo -e "${RED}✗${NC} Tests failed"
    echo "Please fix tests before releasing"
    exit 1
fi
echo ""

# Run quality gates
echo -e "${YELLOW}→${NC} Running quality gates..."
if ! cargo clippy --all-targets --all-features --quiet -- -D warnings; then
    echo -e "${RED}✗${NC} Clippy failed"
    exit 1
fi
echo -e "${GREEN}✓${NC} Clippy passed"

if ! cargo fmt --all -- --check &>/dev/null; then
    echo -e "${RED}✗${NC} Formatting check failed"
    exit 1
fi
echo -e "${GREEN}✓${NC} Formatting passed"
echo ""

# Create release commit
echo -e "${YELLOW}→${NC} Creating release commit..."
git add Cargo.toml Cargo.lock crates/*/Cargo.toml

git commit -m "chore: bump version to $NEW_VERSION

Release preparation for v$NEW_VERSION

This commit bumps all crate versions to $NEW_VERSION in preparation
for the release. All quality gates have passed.

🤖 Generated with release script"

echo -e "${GREEN}✓${NC} Release commit created"
echo ""

echo "No tag was made. Next: push this branch, open a pull request and merge it,"
echo "then on the merged main: ./scripts/release.sh tag $NEW_VERSION"
