# A1 spike: ARM64 translation by Digitalis

`bench/` — the same CPU-heavy workload (sieve, hash loop, float matrix multiply) built as static musl binaries for
x86_64 and aarch64 (`cargo build --release --target <triple>`, linker `rust-lld`). In the guest the x86_64 build
runs natively and the aarch64 build through `berberis_program_runner_arm64` of the Digitalis prebuilt bundle
(`DigitalisX64/digitalis_prebuilts`, release `android17-2026-11-23-5d66dd11`, SHA-256 checked). The ratio is the
translation cost. Session: `../a1-crosvm/digitalis_session.py` (payload = raw tar on a second disk).
