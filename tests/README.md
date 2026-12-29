# Cross-component tests

Tests that drive a running `luzvm` from outside: `lvb/1` conformance, LVMP contract (recorded sessions),
performance bench, soak, faults, and one test per row of `docs/conflicts.md`.
Rust unit and integration tests live next to the code in `vmm/`.

- `stability/stability_check.py` — the 30-minute stability check of an image (idle + reference scenario, verdict
  from the device's health, ADR 0014); step 6 of the image pipeline (`rom/pipeline/README.md`).
