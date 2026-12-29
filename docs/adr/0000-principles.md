# 0000 — Principles of Luzarix Emulator

- Status: accepted
- Date: 2026-11-29

## Context

An earlier device backend built on Google's Android Emulator was rejected ("not trusted, not adaptive, raw, no
low-level emulation"); an own emulator of the Nox / LDPlayer / MEmu class was planned and approved on 2026-11-29.
The rules must be written down once and checked by machines where possible.

## Decision

1. **Own VMM directly on the OS hypervisor**: `luzvm` on Windows Hypervisor Platform and Hypervisor.framework.
   The guest CPU is never emulated; only guest exits are handled. The one exception is ARM-to-x86_64 translation
   inside one guest process (Digitalis). QEMU and Google's emulator are excluded; there is no fallback backend.
2. **Contracts before code**: `lvb/1` ([`../board.md`](../board.md)), `lvmp/1` ([`../lvmp.md`](../lvmp.md)),
   `luz-config` ([`../config.md`](../config.md)), packs ([`../packs.md`](../packs.md)), snapshots
   ([`../snapshot.md`](../snapshot.md)), the host readiness report. A contract changes only
   by a new version and an ADR. Generated schemas are never edited by hand.
3. **Process boundary with the engine**: the engine talks to `luzvm` over LVMP; no native code is linked into the
   engine build.
4. **Modular code**: one file — one responsibility (about 300 lines per file, 60 per function); one
   crate — one subsystem; dependencies only down the layers; devices plug in through traits; the hypervisor is
   hidden behind traits; `unsafe` only in platform, hypervisor and memory crates with `// SAFETY:` comments.
   `ci/check_code_rules.py` and the workspace lints enforce it.
5. **Performance is a requirement**: every change of the VM, an image or graphics is measured
   ([`../performance.md`](../performance.md)); a regression above 5 % blocks it.
6. **Phases with gates**: phase A proves feasibility on Windows and macOS with software graphics (gates G1,
   G1-mac, G2); expansion (phase B) starts only after G2; games come last.
7. **Images without a build server**: prebuilt AOSP Cuttlefish builds, re-signed with our keys and extended by our
   overlay; signing keys never live in the repository.
8. **Scope**: a coherent device of its class; no impersonation of real devices or subscribers, no hiding of
   virtualization, no bypass of Play Integrity, anti-cheat or anti-fraud.
9. **User consent for system changes**: the readiness check shows the exact commands first, asks once (UAC),
   journals every change and can revert it; a restart happens only on the user's button.
10. **Dependencies**: any tool or library whose licence allows distribution; no GPL code linked into `luzvm`;
    versions pinned (`rust-toolchain.toml`, `Cargo.lock`, `ci/requirements.txt`); licences checked by `cargo-deny`.
11. **Observability from day one**: structured logs with `request_id`, the diagnostic bundle
    ([`../diagnostics.md`](../diagnostics.md)).
12. **Conflicts are tested**: every row of [`../conflicts.md`](../conflicts.md) gets its own test by stage A8.

## Consequences

- This record, the other ADRs and [`code-rules.md`](../code-rules.md) are read instead of re-deriving decisions; a decision that
  contradicts this record needs a new ADR first.
- The VM base (crosvm fork or own VMM on rust-vmm crates) is decided by measurement in ADR 0001 at stage A1.
- Some convenient shortcuts are closed: no QEMU fallback, no elevated helper of our own, no GPL codecs in `luzvm`.

## Evidence

The approved plan and the owner's answers of 2026-11-29.
