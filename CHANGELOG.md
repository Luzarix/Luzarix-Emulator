# Changelog

Notable changes for users of Luzarix Emulator. The format follows [Keep a Changelog](https://keepachangelog.com/);
versions follow [Semantic Versioning](https://semver.org/). While the version is `0.x`, any release may change an interface; each
contract carries a version of its own (`lea/1`, LVMP, `luz-config`, packs).

## 0.1.0 - 2026-12-29

The first preview, in development. What it contains:

### Devices

- Android 17 (AOSP, x86_64) on the Windows Hypervisor Platform. The virtual machine `luzvm` is a fork of crosvm.
- Many devices at once, each with its own disk, settings, network and look. `luzctl host check` and the manager say how many of
  each profile the computer runs and what runs out first.
- Prepared images: the work of the first start is done once, and new devices begin from its result.
- Snapshots and copies of a device, and sleep: its next start goes on where it was. With the graphics card in use, a device cannot
  sleep and has to be off for a snapshot.
- Devices nobody uses rest: they give memory back to Windows and take little of the processor. They are back at full speed as soon
  as a window, a stream, a script or ADB uses them, or an app plays a video. No app is closed for that.
- A device that fails starts again by itself, at most 3 times in half an hour. One used by scripts alone can also be restarted when it
  stops answering.
- Devices go on when the program that started them is closed, unless that program asked for the opposite.

### Android

- A dark theme, round icons, gestures or three buttons, and the everyday apps: calls, messages, contacts, photos, files, the
  camera and a browser (Chromium). More when you want them: clock, calendar, calculator, notes, music, recorder.
- The time zone follows the place the device goes online from, or is the one you choose.
- ADB works from your computer with your key only. Apps inside the device cannot reach it, and "USB debugging" shows as off.
- Root is there for tests and can be switched off for a device.

### Screen, graphics and sound

- Graphics on the graphics card through gfxstream and a guest Vulkan driver of our own, or on the processor (SwiftShader). The
  choice is automatic. Displays up to 120 Hz.
- The screen as a WebRTC stream to a WHIP server, in H.264, HEVC or AV1, with the device's sound if you want it.
- The graphics card can decode videos for apps (H.264, HEVC, VP9, AV1). This is off by default, because Android's own decoders need
  less of the processor today.
- A volume and mute of its own for each device. Apps that record hear silence, your microphone or a WAV file.

### Network

- A network stack for each device, with an HTTP, SOCKS4 or SOCKS5 proxy for all of its traffic, DNS included. Nothing goes around it.
- A list of proxies: import them, check them, change the exit address of mobile ones. The check finds their address, city, network
  and speed. Passwords are kept encrypted, and a changed proxy reaches running devices at once.
- Wi-Fi or a mobile operator, and network conditions you choose.

### Hardware you control

- Location and routes, motion, battery, SIM with calls and SMS, a fingerprint reader, a gamepad.
- Cameras that show a webcam, a picture or a video. A webcam and a microphone have to be chosen again after every start.

### The Emulator Manager

- Every device is a card with its state and main action. Search, filters, and actions for several devices together.
- A window for each device: rotate it, copy and paste, drop an APK to install it or any other file to put it into Download, map keys
  and the mouse to touches, play with a controller of the computer.
- It explains what the computer still lacks, switches the Windows Hypervisor Platform on, and says why a device ended.
- One file for a problem report. It hides proxies, passwords and tokens, lists what is in it, and is sent nowhere by itself.

### For programs

- The service `luzd` with the local API `lea/1` (1.9), the command line `luzctl`, and clients for Python and TypeScript. The manager
  uses the same API.
- Touch, keys, text in any language, the UI tree, screenshots, files and apps without ADB (LVMP 1.12).
- The API over the network: off until you switch it on, always with a token, encrypted beyond this computer. A token can allow less:
  only view, only some devices.
- Traces of Android and the computer for `ui.perfetto.dev`.

### Images of your own

- A recipe with your apps, files, settings and start scripts makes an image without compiling anything
  ([`docs/recipe.md`](docs/recipe.md)). The manager has an editor for it.
- Layers: a package of your own over an image, for example Google's apps.
- An Android system image of your own, such as a Generic System Image, over an installed image. Such an image has no agent of ours, so
  the clipboard, text in every language, dropped files and layers do not work there.

### Installation

- An installer for the current user, without administrator rights. The first run downloads the runtime and Android, and checks
  their signatures.
- The licence texts of all third-party code are next to the programs (`THIRD-PARTY-NOTICES.txt`).

### Not yet checked

- Everything has run on one computer only, with an Intel processor and an NVIDIA graphics card. AMD and Intel graphics have not been
  tried, nor have streams in AV1, which this card cannot encode.
- A webcam and a microphone of the computer. Pictures, videos and WAV files in their place have been checked.
- A real game controller. Android's gamepad has been checked with input from a program.
- The API and streams from a second computer. They have been checked from the same one, over its network address.
- A Generic System Image from Google. Only our own system has been imported over an installed image.
- The manager with a real screen reader. Names, spoken messages and the keyboard focus have been checked by a program.
- The installer on a real clean computer. In a clean Windows Sandbox, which cannot run Android, it has been checked.
