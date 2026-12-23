# pforge Installation Guide

pforge needs Rust 1.91 or newer. There are two ways to install it.

## From crates.io

```bash
cargo install pforge-cli
pforge --version
```

The installed command is `pforge`.

## From Source

```bash
git clone https://github.com/paiml/pforge.git
cd pforge
cargo install --path crates/pforge-cli
pforge --version
```

## Updating

```bash
cargo install pforge-cli --force
```

For a source install, run `git pull` in the clone and then
`cargo install --path crates/pforge-cli --force`.

## Troubleshooting

If the shell reports `pforge: command not found`, add Cargo's bin folder to your
`PATH`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

If the build fails, update Rust with `rustup update stable` and install again.

## Uninstallation

```bash
cargo uninstall pforge-cli
```

## Next Steps

The [README](README.md) has a quick start.
