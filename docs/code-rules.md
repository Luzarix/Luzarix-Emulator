# Code rules

What a change of this repository keeps to. [`CONTRIBUTING.md`](../CONTRIBUTING.md) tells how to propose one, and
[ADR 0000](adr/0000-principles.md) why the rules are these. The Manager has a few more of its own:
[`apps/manager/CODE_RULES.md`](../apps/manager/CODE_RULES.md).

## Rules

- **Contracts before code**: `docs/api.md` + `docs/api.schema.json`, `docs/lvmp.md` + `docs/lvmp.schema.json`,
  `docs/board.md` + `docs/lvb.schema.json`, `docs/config.md`, `docs/packs.md`, `docs/snapshot.md`, `docs/frames.md`.
  A contract changes only by a new version and an ADR. Generated schemas are never edited by hand: change the Rust
  source, then `LUZ_WRITE_SCHEMAS=1 cargo test -p <crate> --test schema`.
- **API first**: a feature is a contract of `lea/1` or LVMP with its schema, then a `luzctl` command, then the
  Manager's UI. The Manager and every other program are clients of `luzd`.
- Do not reopen decisions recorded in [`docs/adr/`](adr/README.md). A new architecture decision → a new ADR.
- Code, comments, identifiers and UI strings in English. Neutral names: never `fix`, `universal`, `fast`, `super`,
  `new`, `v2`, `temp`.
- **Modular code** (ADR 0000): one file — one responsibility, about 300 lines per file and 60 lines per function at
  most; one crate — one subsystem; dependencies only go down the layers (platform → hypervisor → bus and devices →
  board → control → service); devices plug in through traits. `ci/check_code_rules.py` enforces it.
- `unsafe` only in the hypervisor, memory and platform crates (and the Manager's `src-tauri/src/screen/windows/`), each
  block with a `// SAFETY:` comment.
- The guest CPU is never emulated; only guest exits are handled.
- **Performance is a requirement**: a change of the VM, an image or graphics comes with a measurement
  (`docs/performance.md`); a regression above 5 % blocks it. Every number names its date and how it was measured.
- No GPL code linked into `luzvm`; every dependency pinned; licences checked by `cargo-deny`; every file names its
  licence (`ci/spdx.py`).
- **The tree is public** (ADR 0010, ADR 0025): no links to private documents, no personal data, no machine paths
  (use the dev root: `tools/devroot.py`, `LUZARIX_DEV_ROOT`), no code that only one client needs; never Google apps or
  other proprietary binaries (ADR 0009); signing keys never in the repository. `ci/public_tree.py` checks it.
- Every task names the rows of `docs/conflicts.md` it must keep passing.

## Environment

- Where files go: [`docs/building.md`](building.md) (the dev root, `host/runtime/local.json`, Cargo output folders).
- Toolchain pinned in `vmm/rust-toolchain.toml` (MSVC host on Windows).
- Before a commit: stop a running service (`luzctl service stop`), then `powershell -NoProfile -File ci/check.ps1`
  (fmt, clippy, tests, cargo-deny, code rules, licence headers, the public tree, pytest, actionlint).
- Long checks with a running VM (`tests/spikes/`, `tests/stability/`) need a Windows PC with WHP; they take their
  paths from `host/runtime/local.json` and the dev root.
