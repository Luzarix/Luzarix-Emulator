# 0009 — Product boundary: a tool for automation, open to the user, not a circumvention tool

- Status: accepted (owner, 2026-12-02)
- Date: 2026-12-02

## Context

The owner wants Google services on the devices, the most "trusted" device possible, optimisation and no limits on
changing the kernel and the hardware. Third-party emulators get Google sign-in without registration by shipping
Google's apps in their images and presenting themselves as certified phone models (their own support pages say so).
That carries legal risk (Google's apps distributed without a licence; other makers' trademarks and build
fingerprints), breaks whenever Google blocks the copied fingerprints, and exposes the users' accounts. Play Integrity
cannot be passed by any emulator except Google's own (ADR 0001 acceptance).

## Decision

Luzarix Emulator is an instrument. It provides everything that can be provided legitimately, and leaves the rest to the
user's own choices and responsibility.

What we ship:
- an AOSP-based image signed with our keys, under our own brand and model (Luzarix Phone);
- realistic hardware emulation (sensors, GNSS, SIM and modem, battery, network conditions, camera later) and an own
  identity per device (generated, never copied from real devices);
- full openness of the stack: the VMM (crosvm fork, ADR 0001), the board, the image pipeline and a guest kernel built
  from source by our pipeline, so the kernel and the hardware can be changed without limits.

What we do not ship and do not build:
- Google's proprietary apps (GMS), in images or downloads;
- profiles or fingerprints of real device models, and logic that hides the emulator or defeats attestation and
  integrity checks.

What the user can do with the tool (their content, their responsibility):
- add Google services: the user supplies a GMS package once, the manager installs it into the devices as an image layer;
  a helper reads each device's Google Services Framework ID and opens Google's own registration page when sign-in needs it;
- import their own system image, GSI or ROM (compatibility check, then it runs on our board);
- change the device configuration, system properties, the kernel (own build or config), install anything.

## Consequences

- The `gapps` image variant becomes a user-supplied layer of the manager (earlier than stage B3); `microg` stays
  for later. Importing an own image (GSI, ROM) moves earlier as "Import image" in the manager.
- An own guest kernel moves earlier: the kernel is built from the Android common kernel sources of the image's
  version, in WSL.
- Reports to users state the limits plainly: "not Play Protect certified", apps that require Play Integrity do not run.
