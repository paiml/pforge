# pforge Installation Guide

**Multiple installation methods for all platforms.**

---

## Quick Install (Recommended)

### Cargo (All Platforms)
```bash
cargo install pforge-cli
```

---

## Installation Methods

### 1. Cargo (crates.io)

**Prerequisites**: Rust 1.75+

```bash
# Install from crates.io
cargo install pforge-cli

# Verify installation
pforge --version
```

**Advantages**:
- ✅ Always latest version
- ✅ Works on all platforms
- ✅ Automatic updates with `cargo install --force`

### 5. From Source

**Prerequisites**: Rust 1.75+, Git

```bash
# Clone repository
git clone https://github.com/paiml/pforge.git
cd pforge

# Build release binary
cargo build --release

# Install
cargo install --path crates/pforge-cli

# Or copy binary
sudo cp target/release/pforge /usr/local/bin/
```

---

## Post-Installation

### Verify Installation

```bash
# Check version
pforge --version

# Run help
pforge --help

# Create test server
pforge new test-server
cd test-server
pforge serve
```

---

## Updating

### Cargo
```bash
cargo install pforge-cli --force
```

## Troubleshooting

### Command Not Found

**Problem**: `pforge: command not found`

**Solution**: Add cargo bin to PATH
```bash
# Add to ~/.bashrc or ~/.zshrc
export PATH="$HOME/.cargo/bin:$PATH"

# Reload shell
source ~/.bashrc
```

### Build Failures

**Problem**: Compilation errors

**Solution**: Update Rust
```bash
rustup update stable
cargo install pforge-cli --force
```

### Permission Denied

**Problem**: Cannot install to /usr/local/bin

**Solution**: Use sudo or install to user directory
```bash
# Option 1: Use sudo
sudo cargo install pforge-cli --root /usr/local

# Option 2: Install to user directory
cargo install pforge-cli
# Binary will be in ~/.cargo/bin/
```

---

## Uninstallation

### Cargo
```bash
cargo uninstall pforge-cli
```

## Next Steps

After installation:

1. **Quick Start**:
   ```bash
   pforge new my-server
   cd my-server
   pforge serve
   ```

2. **Read Documentation**:
   - [User Guide](./USER_GUIDE.md)
   - [Examples](./examples/)
   - [Architecture](./ARCHITECTURE.md)

3. **Join Community**:
   - GitHub: https://github.com/paiml/pforge
   - Issues: https://github.com/paiml/pforge/issues

---

**Last Updated**: 2025-10-03
**pforge Version**: 0.2.3
