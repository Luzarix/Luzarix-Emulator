# 0025 — A public tree: machine paths from one setting, no links to private documents, checked by CI

- Status: accepted (publication track, WU-PUB-02 / 03)
- Date: 2026-12-19

## Context

The repository will be public (ADR 0010). It grew on one PC: tools default to that PC's folders, the Cargo
configurations name its disks, comments cite sections of a private planning document, agent notes point at a
private progress journal, and some spikes import code of a private program. A scan of the tree on 2026-12-19 found
136 lines with machine paths in 67 files and 162 lines with links to private documents or sibling projects in 95
files; secrets: none.

## Decision

- **One setting for the developer's work folder.** Everything a tool downloads, builds or writes outside the
  repository (tools, downloads, build output, reports, scratch files, the developer's test keys) lives under the
  *dev root*: the environment variable `LUZARIX_DEV_ROOT`, else `dev_root` in `host/runtime/local.json` (not
  tracked, machine-specific), else `~/LuzarixDev`. Python tools ask `tools/devroot.py`; shell and PowerShell
  scripts read the variable or take the path as an argument. No tracked file names a machine path; examples in
  documents and tests use obviously generic ones (`C:/images`, `D:/data`).
- **Cargo output folders are the developer's choice.** Tracked `.cargo/config.toml` files carry only what every
  build needs (linkers, `rustflags`; for the musl targets one file above the workspaces: `rom/packages/.cargo/`,
  `tests/spikes/a1-digitalis/.cargo/`). A workspace's own `.cargo/config.toml` is not tracked: a developer whose
  sources sit on a slow disk sets `target-dir` there or uses `CARGO_TARGET_DIR`; `docs/building.md` says so.
- **Spikes stay public.** `tests/spikes/**` are the evidence behind ADRs and measurements; they take their paths
  from the dev root and `host/runtime/local.json`, and use the repository's own LVMP client
  (`tests/spikes/lvmp_client.py`), never code of another program.
- **No links to private documents.** References to sections of the private plan are replaced by the sentence they
  stood for, an ADR or a document of this repository: `CONTRIBUTING.md` and `docs/code-rules.md`. A maintainer's
  private notes live in untracked files.
- **Other programs are named as clients only.** Public texts may say that Luzarix's own programs are clients of
  the API (ADR 0010), never name private folders, repositories or code of them; the brand images come from a folder
  the developer names (`--source`), not from a sibling project's path.
- **A CI check keeps it so.** `ci/public_tree.py` (in `ci/check.ps1`) fails on links to private plans or progress
  files, drive paths outside a short list of generic examples, Unix home folders, e-mail addresses other than
  placeholders (`*.invalid`, `example.*`), and on private-key markers. Its patterns are generic (they name no private folder), so the check can live in the tree.

## Consequences

- A new developer needs no machine of a particular shape: defaults work under the home folder, and one variable
  moves them. The maintainer's PC keeps its folders through `local.json` and untracked Cargo configurations.
- Builds of the maintainer's PC do not change: target folders, linkers and flags stay the same.
- The rewrite of plan references touches the doc comments the schemas are generated from: `api`, `config` and
  `lvmp` schemas are regenerated with it (their contract versions do not change: descriptions only).
- The git history of this working repository keeps the old texts; the public repository starts with a fresh
  history (WU-PUB-04).
