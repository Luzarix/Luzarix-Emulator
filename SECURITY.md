# Security

Luzarix Emulator runs untrusted code — Android and its apps — next to your data. A bug that lets a guest, an app or
another user's program reach the host, the service `luzd` or another device is a security issue.

## Reporting a vulnerability

Report it privately: on GitHub, **Security → Report a vulnerability** of this repository (private vulnerability
reporting). Please do not open a public issue, pull request or discussion for it.

Include what you can: the version (`luzctl --version`, `luzd` and the runtime pack), the Windows build, the device's
image, the steps or a proof of concept, and what an attacker gains. We confirm a report within 7 days, keep you
informed, and credit you in the release notes unless you prefer otherwise.

## What is in scope

- Escape from a guest to the host: crosvm and its devices, gfxstream, the virtio and LVMP surfaces, the runtime's
  host services (`docs/board.md`, `docs/lvmp.md`).
- The service and its API: access to `lea/1` or LVMP by another Windows user, path traversal through API parameters,
  image or layer import (`docs/api.md`, `docs/packs.md`).
- Network access (`docs/api.md`, "Network access"): getting in without a valid token, from a web page that was not
  allowed or past the certificate; a token in a log, an error or a file; a network client doing what is refused to it.
- Leaks around a device's upstream proxy (ADR 0024): traffic of a device that leaves the host other than through the
  proxy it was given.
- Packs and images: a runtime pack or image accepted with a wrong digest or signature.

Out of scope: an app inside Android detecting that it runs in an emulator (the emulator does not hide itself,
ADR 0009); Android vulnerabilities fixed upstream (report them to AOSP; we take the fixed images); denial of service
by a user against their own devices; what the holder of a valid token can do with the devices, and what
[ADR 0031](docs/adr/0031-network-access.md) lists under "What this does not protect against".

## Network access

The service listens on no port that other computers reach until you switch it on (`docs/api.md`, "Network access"). If you do: make one token
for each program, keep it like a password, let clients check the certificate, open the port in the firewall for your private
network only and never forward it from the internet. A lost token: `luzctl access remove <name>`.

## ADB of a running device

Every running device has an ADB port on `127.0.0.1` (7100–7299). Other computers cannot reach it. Android there asks for an
ADB key and knows one: that of the Windows user who runs the service (`%USERPROFILE%\.android\adbkey.pub`). So `adb` of this
user works at once, and a program of another user of the computer is refused. Every program of the same user can read the
key and use Android as a developer does, with root unless the device has root switched off. Android's own question "Allow USB
debugging?" can let another key in: do not agree to one you did not cause.

Inside the device ADB listens on no network port: apps cannot use it to become the shell user, nor can computers of the network.
"USB debugging" and the developer options are off.

This holds for the image of this project from version 2026.12.35 on (ADR 0051). An older image, or one you imported, may ask
for no key and may let its apps in: do not keep in such a device what others must not see. ADB cannot be switched off for a
device yet.

## Keys of the image

The images are Google's ready-made builds of Android with our parts. Our parts, the browser and the verified boot chain carry
keys of this project; the system's own apps still carry AOSP's test keys, which are public (`test-keys` in the build's name).
An app signed with them can ask Android for the rights of the system. Install apps in a device from sources you trust, as on
a phone with an unofficial Android.

## Supported versions

The project is in development (`0.x`, preview builds): only the latest preview release gets fixes.
