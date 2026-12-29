# 0036 — The device's sound goes through its runtime

Status: accepted (2026-12-23). LVMP 1.12, `luz_pack` 1.3. Android plays and the device says so (2026-12-23, image
`luz28`); how it sounds, and recording, have only been checked without Android.
It needs a runtime pack with `host_sound`.

## Context

crosvm played what Android plays on the default output of Windows by itself. Nothing on this computer could make one
device quieter, `devices.sound: false` had no effect, and an app that records heard nothing: crosvm on Windows offers the
guest no microphone. With several devices running, all of them sounded at once.

## Decision

- **crosvm hands the sound over** (patch 0016). `LUZ_SOUND` names a pipe: what Android plays goes there, and what its apps
  record is read from `<pipe>-in`. crosvm opens no sound device of Windows then.
- **The card keeps its own time.** Its periods follow the computer's clock and never wait for the program at the other end:
  a late reader loses sound, a late writer gives silence. A runtime that hangs must not hang Android's sound service.
- **The runtime plays** (`luz-sound` in `luzvm`), on the default output of Windows and under the device's name in the volume
  mixer. A queue of 40 ms takes up the difference between the two clocks by playing up to 0.5 % faster or slower. The
  output is open only while something is to be heard, so a silent device costs nothing and lets the computer sleep.
- **A volume of its own.** 0 to 100 and mute, beside the volume Android has. It is kept in the device's folder
  (`sound.json`), not in its configuration: it is a control, not a property of the device.
- **What apps record is chosen:** silence, the computer's microphone, or a WAV file.
  - Every start of a device begins with silence. The choice of the microphone is never kept, so no device listens because
    of a choice made days ago.
  - The microphone is open only while it is chosen **and** an app records. `audio.status` and `audio.changed` say both, for
    a client to show.
  - `audio.input.set` is refused to clients over the network (ADR 0031): they would open the microphone of the service's
    computer, or its files. They hear the name of a chosen file, never its path.
- **`devices.sound` of `luz-config` works.** Off: Android has its sound card, plays into nothing and has no microphone.
- **The pack says that it can:** `runtime.features` with `host_sound`, read from `crosvm.exe` itself. With an older pack
  crosvm plays by itself as before, and `audio.*` fails with `not_supported`.
- **A device that is heard is in use:** it keeps its share of the host's processor (ADR 0030) while it plays, or music would
  stutter behind a closed window.

## Consequences

- Devices of the profiles `minimal` and `automation` are silent now, as these profiles always said.
- The delay grows by the queue's 40 ms. Games that need less are stage B7.
- The screen streams (ADR 0023) carry no sound yet; the runtime now has it to give.
- macOS needs its own two ends: a speaker and a microphone in `luz-platform`, and the patch's pipe as a socket.
