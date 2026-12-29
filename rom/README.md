# ROM

Android images without a build server: prebuilt AOSP Cuttlefish builds from Google CI, re-signed with
our keys and extended with our overlay. Runs in WSL2 Ubuntu on `C:`; outputs never go into this repository.

- `pipeline/` — download, re-sign, overlay, image build, conformance check (stage A3).
- `overlay/` — properties, init fragments, permissions, disabled packages.
- `packages/luzarix-agent/` — sources of the privileged agent APK (Gradle, no AOSP tree).
- `kernel/` — the guest kernel built from source: pinned revisions, configuration fragment, build script.
