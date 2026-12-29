# luzarix-agent

The guest side of device control without ADB (ADR 0003). Two parts:

- `agentd/` — **luzarix-agentd** (v1, stage A3): native root daemon, static musl, in `/product/bin`, SELinux domain
  `luzarix_agent` (`rom/overlay/product-append/etc/selinux/product_sepolicy.cil`, permissive until A8 apart from the
  rules system_server needs). Listens on vsock 9900, on 9901 for files the host sends (ADR 0032) and on 9902 for
  the host that waits for the next change (ADR 0035), for the host only (peer CID 2); the host proves the per-instance
  key it hands over on console port 13 (HMAC-SHA256 of a nonce). Protocol `luzarix-agent/1`: JSON lines; fixed
  operations (`health`, `time.get` / `time.set`, which also tells Android's time service (ADR 0040), `timezone.set`, `settings.get` / `settings.put`, `prop.set` on an
  allow-list; stage A5: `network.setup`, `net.conditions`, `power.state`; A6: `ui.tree`, the screen's UI tree
  from `luzarix-ui`, ADR 0005; `health.read`, ADR 0014; `memory.give_back`: the file cache of an idle device,
  ADR 0039; `input.text` and `ime.setup`: text of any language through the board's input method
  `rom/packages/luzarix-ime`; `root.state` and `adb.trust` for a device with root switched off, ADR 0030, which
  init closes with `luzarix-agentd root-off`; `package.install_*` and `file.put_*`: apps and files the host sends, ADR 0032;
  `trace.*`: a recording by the image's `perfetto`, ADR 0045;
  `events.next`, `display.rotate`, `clipboard.*`: the turned picture and the clipboard, ADR 0035) — no command chosen by the host ever runs. What a layer made from a recipe asks
  of the device (properties, settings, apps, scripts; ADR 0033) it reads from the layer's `setup/` and applies: `setup.rs`, with
  what is done kept in `/data/luzarix/setup`. `luzarix-agentd ui dump [--windows|--all]`
  is the same tree for adb shell. `luzarix-agentd apps` and `apps.rs`: the optional apps the owner of the device picked
  (ADR 0051). At its start it loads the image's `virtio_balloon.ko` when the board has the device, so that
  free memory goes back to the host (ADR 0034). `luzarix-agentd first-settings` and `watchlist.rs` switch off Android's network
  watchlist, which reads every app from end to end (ADR 0039). Host side: `vmm/crates/services/luz-agent`.
- The input method is its own package, `rom/packages/luzarix-ime` (`build_ime.py`: javac, D8, aapt2, apksig without
  the AOSP tree); it connects to the agent's abstract socket `@luzarix-ime`, which serves only its uid. It also
  reports the rotation and the clipboard there (ADR 0035). Later Java parts follow the same way.

Build for an image: `python rom/packages/build_guest.py` (this program and `luzarix-binfmt-arm64`; no folder of the
building computer in them). By hand: `cargo build --release --target x86_64-unknown-linux-musl` in `agentd/` (toolchain
1.100.1, `rust-lld`);
tests: `cargo test --release --target x86_64-unknown-linux-musl --no-run`, then run the test binary in WSL.
The image pipeline takes the binary with `--agent`.
