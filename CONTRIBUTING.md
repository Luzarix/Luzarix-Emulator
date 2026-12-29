# Contributing

Thank you for helping. Luzarix Emulator is in development (`0.x`): interfaces still change, and every change of a
contract goes through a written decision. Please read this page before a pull request.

## Before you start

- **Small fixes** (a bug, a document, a test): open a pull request directly.
- **Features and changes of a contract** (`lea/1`, LVMP, `lvb/1`, `luz-config`, packs, snapshots): open an issue
  first. A contract changes only by a new version and an ADR ([`docs/adr/`](docs/adr/README.md)); a feature starts as
  an API contract with its schema, then a `luzctl` command, then the Manager's UI.
- **Security issues**: never in public — see [`SECURITY.md`](SECURITY.md).
- What the project is not: it ships no Google apps, no profiles of real phone models and nothing that hides the
  emulator from apps (ADR 0009). Pull requests in that direction are closed.

## Building and checking

[`docs/building.md`](docs/building.md) lists the tools and where files go. Before you push:

```
powershell -NoProfile -File ci/check.ps1
```

It runs rustfmt, clippy, the tests, cargo-deny, the code rules, the licence headers, the public-tree check and the
Python tests. Changes of the VM, an image or graphics come with a measurement (`docs/performance.md`): say what you
measured, on which machine and when.

## Code

The rules are in [`docs/code-rules.md`](docs/code-rules.md) and ADR 0000: English everywhere,
plain names, one file — one responsibility, `unsafe` only where allowed and explained, no GPL code linked into
`luzvm`, every dependency pinned. Generated schemas are regenerated from the Rust sources, never edited by hand.
Nothing machine-specific in the tree: paths come from the dev root or settings (ADR 0025).

## Licences and sign-off

By contributing you agree that your contribution is licensed as the files it changes: Apache-2.0 for the project's
code and documents, BSD-3-Clause for the crosvm patches (`host/crosvm/patches`), GPL-2.0-only for the kernel parts
(`rom/kernel`), MIT for the Mesa patches. Every file names its licence (`ci/spdx.py`).

Every commit carries a `Signed-off-by:` line (`git commit -s`): with it you certify the
[Developer Certificate of Origin 1.1](https://developercertificate.org/) — that you wrote the change or have the right
to submit it under the project's licences. There is no CLA.

## Pull requests

- One topic per pull request; the description says what changes for a user and which `docs/conflicts.md` rows it keeps
  passing.
- Tests with the change; a new contract version with its schema, `docs/` page and ADR.
- Pull requests from forks run the checks on GitHub's runners; tests that boot a VM run on the maintainers' hardware.

Conduct: [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md).
