<p align="center"><img src="docs/pictures/logo.png" width="112" alt="Luzarix Emulator"></p>

<h1 align="center">Luzarix Emulator</h1>

<p align="center">
  Open-source Android emulator for Windows.<br>
  Android 17 on real virtualization, a desktop manager, and an API for everything it can do.
</p>

<p align="center">
  <a href="https://github.com/Luzarix/Luzarix-Emulator/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/Luzarix/Luzarix-Emulator?label=release&color=2f5bff"></a>
  <a href="https://github.com/Luzarix/Luzarix-Emulator/actions/workflows/check.yml"><img alt="Checks" src="https://github.com/Luzarix/Luzarix-Emulator/actions/workflows/check.yml/badge.svg?branch=main"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4">
  <img alt="Android 17" src="https://img.shields.io/badge/Android-17-3ddc84">
  <a href="LICENSE"><img alt="Apache-2.0" src="https://img.shields.io/badge/licence-Apache--2.0-6b7280"></a>
</p>

<p align="center">
  <a href="https://github.com/Luzarix/Luzarix-Emulator/releases/latest"><b>Download for Windows</b></a> ·
  <a href="#install">Install</a> ·
  <a href="CHANGELOG.md">What is new</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/api.md">API</a>
</p>

<p align="center"><img src="docs/pictures/devices.webp" alt="The Emulator Manager with five devices: one is running, one is booting, one is asleep"></p>

> **In development.** Versions `0.x` are previews: interfaces and file formats can still change, and it is not ready for
> production use.

## Features

- **Real virtualization.** Android runs directly on your processor through the Windows Hypervisor Platform. A device boots in
  about 12 seconds, its very first time in 26.
- **Smooth graphics.** The graphics card draws, through Vulkan and a guest driver of our own: 60 pictures a second in Settings
  and the list of apps, or up to 120 on a faster display. Without a suitable card the processor draws.
- **A clean Android.** Built from AOSP, with a dark theme, gestures and the everyday apps. No ads, no account, no telemetry.
- **Many devices at once.** Each has its own disk, screen size, network and look. Devices nobody uses give memory and processor
  time back to Windows.
- **A network for each device.** Wi-Fi or a mobile operator, and an HTTP or SOCKS proxy for all of the device's traffic, DNS
  included. The time zone follows the place the device goes online from.
- **Sensors, location and hardware.** GNSS routes, motion, battery, SIM with calls and SMS, a fingerprint reader, a gamepad,
  and cameras that show a webcam, a picture or a video.
- **Snapshots and sleep.** Keep a device as it is and bring it back later.
- **Made for automation.** A local API, a command line, and clients for Python and TypeScript. Taps, text, the UI tree
  and screenshots work without ADB; ADB works too.
- **The screen as a stream.** WebRTC with H.264, HEVC or AV1, with sound, to any WHIP server.

<p align="center">
  <img src="docs/pictures/android-home.webp" width="32%" alt="The home screen of a device">
  <img src="docs/pictures/android-apps.webp" width="32%" alt="The list of apps">
  <img src="docs/pictures/android-settings.webp" width="32%" alt="Android's settings in the dark theme">
</p>

## The manager

![A new device: its profile, screen, network, proxy and time zone](docs/pictures/new-device.webp)

Create a device in a few clicks, start several together, drop an APK on a window to install it, map keys to touches for games.

![The list of proxies with what their check found](docs/pictures/proxies.webp)

The manager checks a proxy before you use it: its city, network, speed, and whether its address changes by itself.

## Install

You need Windows 10 or 11 (64-bit), a processor with AVX2 and virtualization switched on in the firmware, 4 GB of free memory
for a usual device (2 GB for a small one), and about 5 GB on the disk.

1. Download `luzarix-emulator-<version>-x64-setup.exe` from the
   [latest release](https://github.com/Luzarix/Luzarix-Emulator/releases/latest) and run it. It needs no administrator rights.
2. Windows warns about an unknown publisher, because the installer is not code-signed yet. Choose "More info", then "Run
   anyway". `SHA256SUMS` of the release has the file's checksum.
3. Open Luzarix Emulator. The first run downloads the runtime and an Android image (a little over 1 GB), checks their signatures,
   and offers what Windows still lacks, such as the Windows Hypervisor Platform or Microsoft's Visual C++ runtime.
4. Choose "New device" and start it.

Uninstalling keeps your devices.

## Use it from a program

The command line is installed next to the manager, in `%LOCALAPPDATA%\Luzarix Emulator`, and is also a download of its own
(`luzarix-emulator-<version>-tools-windows-x86_64.zip`):

```
luzctl host check                                  # is this computer ready?
luzctl images list
luzctl devices create Phone --image <image id> --size 720x1280 --keep-on
luzctl devices start Phone --wait
luzctl device Phone tap 360 640
luzctl device Phone screenshot phone.png
luzctl devices stop Phone
```

The same from Python, with no dependencies beyond the standard library:

```python
from luzarix_emulator import Client

client = Client.connect("my-tool/1.0", events=["device.state"])
client.call("devices.start", {"device": "Phone"})
while (event := client.next_event(timeout=300)) and event[1].get("state") != "running":
    pass
client.call("device.call", {"device": "Phone", "method": "input.key",
                            "params": {"key": "KEY_HOMEPAGE", "action": "press"}})
```

The clients for [Python](clients/python/README.md) and [TypeScript](clients/typescript/README.md) are in this repository. They
also work from another computer, once you switch the access on and give it a token. More: the
[commands](luzctl/README.md) and the [API](docs/api.md).

## Performance

Measured on one computer (Intel i5-9400F, GeForce GTX 1660, 32 GB of memory) in December 2026:

| | Graphics card | Processor only |
|---|---|---|
| Boot, first and later | 26 s and 12 s | |
| Scrolling Settings | 60 pictures a second, 95 % ready within 5 ms | 51 a second, within 38 ms |
| Opening the list of apps | 60 a second, 95 % within 9 ms | 40 a second, with visible stutter |
| A device nobody uses | 2.2 to 2.6 % of one processor core, 1.7 GB of memory | |

[`docs/performance.md`](docs/performance.md) has all numbers, how they were taken, and our targets. Weaker computers have not
been measured yet.

## Architecture

```mermaid
flowchart LR
  manager[Emulator Manager] --> service
  cli[luzctl] --> service
  clients[Your programs] --> service
  service["Service luzd<br>devices, images, proxies"] --> a["luzvm<br>device A"]
  service --> b["luzvm<br>device B"]
  a --> whp[Windows Hypervisor Platform]
  b --> whp
  a --> gpu["Graphics card<br>(gfxstream, Vulkan)"]
  b --> gpu
```

The virtual machine is a fork of [crosvm](https://chromium.googlesource.com/crosvm/crosvm) with
[our patches](host/crosvm/patches), and the images are built from AOSP's Cuttlefish. The service, the virtual machine and the
command line are written in Rust, the manager with Tauri. Every program, the manager included, uses the same public API.

| Folder | Contents |
|---|---|
| [`apps/manager`](apps/manager) | The Emulator Manager |
| [`vmm`](vmm) | The virtual machine `luzvm`, the service `luzd` and the command line `luzctl` |
| [`clients`](clients) | Client libraries for Python and TypeScript |
| [`host`](host) | Recipes for the graphics and network libraries, patches for crosvm, the runtime pack |
| [`rom`](rom) | How the Android images and the kernel are built |
| [`docs`](docs/README.md) | Contracts, guides, measurements and [decisions](docs/adr/README.md) |
| [`tests`](tests), [`ci`](ci), [`tools`](tools) | Tests, repository checks, release tools |

To build it yourself, start with [`docs/building.md`](docs/building.md).

## Known limitations

- **No Google apps.** The images do not contain them, and the emulator is not certified by Play Protect. Apps that need Play
  Integrity do not run. You may add a package of your own as a [layer](docs/adr/0012-layers.md), under your own responsibility.
- **Tried on one computer so far**, with an Intel processor and an NVIDIA graphics card. If it does not start on yours, please
  [open an issue](https://github.com/Luzarix/Luzarix-Emulator/issues/new/choose).
- **Windows on x86-64 only.** macOS on Apple Silicon is planned.
- **Apps made only for ARM** run through a translation layer (Digitalis). How many of them work has not been measured.
- **No Bluetooth yet.** Android shows an adapter, but there is no radio behind it.
- **Suspending a device** to the disk works only while the processor draws; with the graphics card, a device has to be off for a
  snapshot.
- **Android can tell that this is an emulator.** It is a tool for developing, testing and automating apps, and does nothing to
  hide itself from them.

## Contributing

Bug reports and pull requests are welcome: [`CONTRIBUTING.md`](CONTRIBUTING.md). Please report security problems privately, as
[`SECURITY.md`](SECURITY.md) describes.

## Licence

Apache-2.0 ([`LICENSE`](LICENSE)); the crosvm patches are BSD-3-Clause and the kernel parts GPL-2.0-only. Third-party parts and
their licences are listed in [`docs/third-party.md`](docs/third-party.md). The name and the logo of Luzarix are not covered by
these licences ([`TRADEMARKS.md`](TRADEMARKS.md)).
