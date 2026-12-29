# Architecture decision records

One file per decision: `NNNN-<topic>.md` (`0000-principles`, `0001-vm-base`, `0002-gpu-path`, …).
A record is never edited after acceptance; a changed decision is a new record that supersedes the old one.

Format:

```
# NNNN — <title>
- Status: proposed | accepted | superseded by NNNN
- Date: YYYY-MM-DD
## Context
## Decision
## Consequences
## Evidence      (measurements, links to reports; required for decisions taken by measurement)
```

## Index

| ADR | Title | Status |
|---|---|---|
| [0000](0000-principles.md) | Principles of Luzarix Emulator | accepted |
| [0001](0001-vm-base.md) | VM base: fork of crosvm | accepted |
| [0002](0002-lvb-1-1-gpt-disk-and-pci-slots.md) | lvb 1.1: GPT OS disk and fixed PCI slots | accepted |
| [0003](0003-control-without-adb.md) | Device control without ADB | accepted |
| [0004](0004-lvmp-1-1-signal-models.md) | lvmp 1.1: signal models of stage A5 | accepted |
| [0005](0005-lvmp-1-2-ui-tree.md) | lvmp 1.2: the screen's UI tree from the guest | accepted |
| [0006](0006-frame-ring.md) | Own video path: the display's frame ring in shared memory (lvmp 1.3) | accepted |
| [0007](0007-boot-progress-and-screen-kept-on.md) | lvmp 1.4: boot progress; a device's screen kept on | accepted |
| [0008](0008-framework-overlays-per-device.md) | Framework resource overlays per device: no lock screen, screen kept on | accepted |
| [0009](0009-product-boundary.md) | Product boundary: a tool for automation, open to the user, not a circumvention tool | accepted |
| [0010](0010-public-api-and-open-source.md) | A public emulator: the `luzd` service with a local API, every program a client, open source under Apache-2.0 | accepted |
| [0011](0011-lea-1-0-contract.md) | lea/1 1.0: the service API contract; luz-config 1.1 | accepted |
| [0012](0012-layers.md) | Layers: a user's package over the image (lea/1 1.1, luz-config 1.2, lvmp 1.5) | accepted |
| [0013](0013-image-import.md) | Image import: accepted layouts and the compatibility check (lea/1 1.1) | accepted |
| [0014](0014-device-health.md) | Device health: issues inside Android (LVMP 1.6, lea/1 1.2); RIL in every mode, unavailable radios | accepted |
| [0015](0015-webview-and-browser.md) | A current WebView and a browser in every device: Chromium's own builds as a layer | accepted |
| [0016](0016-layer-refresh.md) | Refreshing a layer from a device (lea/1 1.3, LVMP 1.7) | accepted |
| [0017](0017-texture-frames.md) | Texture frames in the frame ring (`lfr` 1.1): the frame stays on the GPU | accepted |
| [0018](0018-graphics-choice-and-fallback.md) | Graphics choice, host check and fallback (lea/1 1.4, LVMP 1.8) | accepted |
| [0019](0019-third-party-binaries-from-pinned-sources.md) | Third-party binaries of the runtime pack are built from pinned sources | accepted |
| [0020](0020-own-guest-vulkan-driver.md) | Our own guest Vulkan driver, paired with the host gfxstream pin | accepted |
| [0021](0021-gpu-loss-restart.md) | A lost GPU restarts the device (lea/1 1.5) | accepted |
| [0022](0022-render-rate-by-viewers.md) | The render rate follows who watches the device (LVMP 1.9) | accepted |
| [0023](0023-screen-stream-whip.md) | The screen stream: the service sends a device's screen to a WHIP server (lea/1 1.6) | accepted |
| [0024](0024-device-network-own-stack.md) | The device's network: an own userspace stack per device, upstream proxy without leaks | accepted |
| [0025](0025-public-tree.md) | A public tree: machine paths from one setting, no links to private documents, checked by CI | accepted |
| [0026](0026-releases-on-github.md) | Everything is released on GitHub; the Visual C++ runtime is a system prerequisite | accepted |
| [0027](0027-device-runtime-in-rust.md) | The device runtime in Rust: `luzvm run` replaces `luzrt` | accepted |
| [0028](0028-downloads-from-releases.md) | Downloads of runtime packs and images from the releases (lea/1 1.8, luz_pack 1.2, luz_catalog 1.0) | accepted |
| [0029](0029-prepared-images.md) | Prepared images: the first boot is done once per image (lea/1 1.9) | accepted |
| [0030](0030-idle-power-and-root-switch.md) | An idle device gives way to the user's programs, and root can be switched off (LVMP 1.11, luz-config 1.4, lea/1 1.9) | accepted |
| [0031](0031-network-access.md) | The service API over the network: a token always, TLS beyond this computer (lea/1 1.9) | accepted |
| [0032](0032-install-and-copy-files.md) | Installing apps and copying files through the agent (LVMP 1.12) | accepted |
| [0033](0033-image-recipes.md) | Own images from a recipe: a folder becomes a layer (lea/1 1.9, `luz_recipe` 1.0) | accepted |
| [0034](0034-memory-returned-to-the-host.md) | Memory Android frees goes back to the host (luz_pack 1.3) | accepted |
| [0035](0035-rotation-and-clipboard.md) | The turned picture and the shared clipboard (LVMP 1.12) | accepted |
| [0036](0036-sound.md) | The device's sound goes through its runtime: volume, microphone, files (LVMP 1.12, luz_pack 1.3) | accepted |
| [0037](0037-fingerprint-reader.md) | The fingerprint reader: ten fingers, one method (LVMP 1.12) | accepted |
| [0038](0038-cameras.md) | The cameras show a webcam, a picture or a video of the computer (LVMP 1.12) | accepted |
| [0039](0039-idle-devices-give-memory-back.md) | Idle devices give their file cache back when the computer runs short | accepted |
| [0040](0040-saved-states.md) | Suspending and snapshots: a device goes on where it was (LVMP 1.12, lea/1 1.9, luz_pack 1.3) | accepted |
| [0041](0041-video-decoding.md) | The computer's graphics card decodes the videos of apps (LVMP 1.12, luz-config 1.4) | accepted; playing in a device not seen yet |
| [0042](0042-gamepad-and-refresh-rate.md) | Games: a gamepad of the board, 90 and 120 Hz, key maps in the client | accepted |
| [0043](0043-sound-in-streams.md) | Sound in the screen streams: listeners of the runtime's sound, Opus (LVMP 1.12, lea/1 1.9) | accepted |
| [0044](0044-rights-of-tokens.md) | Tokens with fewer rights: view, control, manage, and a list of devices (lea/1 1.9) | accepted |
| [0045](0045-diagnostic-bundle-and-traces.md) | The diagnostic bundle and traces (lea/1 1.9, LVMP 1.12) | accepted |
| [0046](0046-restart-after-failure-and-host-limits.md) | A failed device starts again, and a computer knows its limits (lea/1 1.9, luz-config 1.4) | accepted |
| [0047](0047-own-system-image.md) | An Android system image of the user's over our board (lea/1 1.9) | accepted |
| [0048](0048-hevc-and-av1-in-streams.md) | HEVC and AV1 in the screen streams (lea/1 1.9) | accepted |
| [0049](0049-list-of-proxies.md) | A list of proxies for the devices (lea/1 1.9, luz-config 1.4) | accepted |
| [0050](0050-service-outlives-its-clients.md) | The service outlives its clients, a device may go with one of them (lea/1 1.9) | accepted |
| [0051](0051-own-look-and-closed-adb.md) | An Android of our own look, with closed ADB (luz-config 1.4) | accepted |
| [0052](0052-what-sites-see-of-a-proxy.md) | What sites see of a proxy: place, system, how long its address lasts (lea/1 1.9) | accepted |
| [0053](0053-time-zone-and-place.md) | The time zone and the first place of a device follow its way to the internet (luz-config 1.4) | accepted |
| [0054](0054-idle-devices-rest.md) | A device nobody uses rests: frame signal, sensors, memory | accepted |
