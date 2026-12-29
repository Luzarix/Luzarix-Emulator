# 0037 — The fingerprint reader: ten fingers, one method

Status: accepted (2026-12-23). LVMP 1.12. Checked on a device 2026-12-23 (image `luz28`): a finger is added
through Android's own pages. It needs an image with the new agent.

## Context

People who test an app want to see what it does when the user confirms with a finger, and when the finger is refused. The
image already has a reader: Android's own virtual fingerprint HAL, made for emulators. It takes its orders from system
properties, in a format of its own, and `cmd fingerprint fingerdown` puts the finger down.

## Decision

- **`biometric.touch {finger}`** with a finger from 1 to 10, and `biometric.status` with those Android knows. The client does
  not say whether the touch succeeds: that follows from which fingers were added, as with a real reader. A refused finger
  is simply another one.
- **The same method adds a finger.** The reader is told which finger it is before every touch, for both cases; which of them
  applies depends on what Android waits for.
- **Through the agent**, in one operation with fixed commands. The agent does not offer the reader's properties to the host
  one by one: forced errors, lockouts and other sensor types are not in the contract until somebody needs them.
- **Clients over the network may use it** (ADR 0031): a token already gives them the screen and the touch input.
- **An instrument, no disguise** (ADR 0009): the reader calls itself virtual in Android's own dumps, and nothing hides that.

## Consequences

- The reader gives Android no signed proof of the finger (the sources pass an empty token). An app that only asks whether the
  user confirmed works. A key of the key store that needs a finger for every use stays locked.
- The reader works on debuggable builds only. Every image of the board is `userdebug`.
- The first touch sets Android's setting `biometric_virtual_enabled`, which the command needs.
- Face unlock has a virtual HAL in the image too. It can follow the same way.
