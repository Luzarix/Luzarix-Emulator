# CI

| What | Where | Runs |
|---|---|---|
| `check.ps1` | any Windows machine: `powershell -NoProfile -File ci/check.ps1 [-Coverage] [-Fuzz]` | rustfmt, clippy (host + `aarch64-apple-darwin`), build, nextest, doc tests, cargo-deny, `check_code_rules.py`, `spdx.py` (licence headers), `public_tree.py` (no private links, machine paths or addresses), pytest, actionlint |
| `.github/workflows/check.yml` | GitHub cloud runners (`windows-latest`, `ubuntu-latest`) | `check.ps1` on Windows; every fuzz target for 60 s on Linux |
| `.github/workflows/check-macos.yml` | GitHub cloud runner (`macos-latest`) | fmt, clippy, tests, code rules natively on macOS arm64; a run without a runner within 15 minutes is cancelled by GitHub |
| Release checks | the maintainer's computer, by hand | `check.ps1` and everything that starts a device: [`tests/spikes/release`](../tests/spikes/release) |

Cloud runners have no nested virtualization, so nothing on GitHub starts a device. There is no self-hosted runner: with a public
repository, a pull request could run its own code on that computer.

## Tools

| Tool | Version | Install |
|---|---|---|
| Rust | `vmm/rust-toolchain.toml` | rustup installs it on first use |
| cargo-nextest | 0.9.152 | release binary into `~/.cargo/bin` |
| cargo-deny | 0.22.2 | release binary into `~/.cargo/bin` |
| cargo-llvm-cov | 0.9.2 | release binary into `~/.cargo/bin` (`-Coverage`) |
| actionlint | 1.7.12 | `PATH` or `<dev root>/tools/actionlint.exe` (ADR 0025) |
| Python packages | `ci/requirements.txt` | `python -m pip install -r ci/requirements.txt` |
| cargo-fuzz + nightly | cargo-fuzz 0.13 (`cargo install`), nightly toolchain | `-Fuzz`; the CI `fuzz` job runs every target for 60 s on Linux |
