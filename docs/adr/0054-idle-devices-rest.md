# 0054 — A device nobody uses rests

- Status: accepted (2026-12-29); measured on one device, see "Measured". The frame signal needs an image with the feature
  `resting_frame_signal`, the sensors and the memory an image whose agent is made after this change; an older image keeps what it did
- Date: 2026-12-29

## Context

- An idle device took 4–5 % of a processor core and 2.4 GiB of memory (image `luz35`, 2 GiB for Android, 2026-12-29). The
  targets are 2 % and 1.2 GB ([`performance.md`](../performance.md)). A computer with several devices pays this for each.
- Thread by thread, nothing big was left. The time went to many small things that woke the device 700 times a second:

| What | Why | Processor |
|---|---|---|
| The frame signal, 60 times a second in two processes | Android's SurfaceFlinger switches it off only for a composer with reliable present fences; the image's composer says that its fences are not | about 0.75 % in the device, half of all wake-ups |
| The accelerometer, 15 times a second | Android follows how the phone is held, to turn the picture | about 1.1 %, half of it on the host |
| The host's questions | `dumpsys power` every 2 s (is the screen still on?), `dumpsys sensorservice` every 5 s | about 0.4 % |
| The graphics driver | NVIDIA's keeps threads awake for every Vulkan device, 0.15–0.2 % each, also in an empty program that only opens one. A home screen has four | about 0.6 % |

- The memory was Android's files and apps, kept as long as there is room; and of what Android had free, a third lay in pieces
  smaller than the 2 MiB that go back to the host (ADR 0034). 128 MiB were a buffer of the graphics library, almost empty.

## Decision

- **The frame signal rests while nothing is drawn.** The composer service of the image loads a small library of ours first
  (`rom/packages/luzarix-composer`). The thread of the signal then waits until SurfaceFlinger calls the composer again, once
  there was no call for a second. Neither program changes: as for the cameras (ADR 0038), one name in the list of
  libraries does, and init lays the files over the service's APEX. The times of the signal stay whole multiples of its period, so
  what SurfaceFlinger has calculated stays right.
- **Idle is what ADR 0030 calls idle**: nobody watches or hears the device, no program works with it over the API or ADB,
  no app uses a camera. A device pinned to full performance is never idle. The first use ends the rest at once.
- **The accelerometer goes to 2 Hz on an idle device while only Android itself listens.** The sensor driver repeats the last
  reading at the rate Android asked for, so Android misses nothing. The agent says whether every listener is Android's own
  (`system` in `sensors.active`); with any app among them the rate is the app's. A reading that is set, a changed model and
  the first use are sent without waiting.
- **The host asks less often**: for the screen every 20 s and for the sensors every 15 s on an idle device, every 2 s
  and 5 s as before on one in use.
- **An idle device gives memory back by itself**, two minutes after its last use, and again after half an hour. The agent
  asks the kernel to take what was used least, three fifths of the device's memory at most: files are dropped, pages of
  apps are packed into zram. Then free pages are moved together twice; one pass leaves half of the holes. No app is closed.
  This is the same `memory.give_back` that a computer short of memory asks for after a minute (ADR 0039).
- **The graphics library's buffer grows with what passes through it** (gfxstream patch 0006): 4 MiB at the start.
- **The processes are not emptied to look smaller.** Windows would show less memory for a while, with the pages of the device
  still in use: they come back one by one, each with a fault.

## Rejected

- **Android's own idle timer for the frame signal** (`support_kernel_idle_timer`) and the setting to trust the fences anyway
  (`debug.sf.vsync_reactor_ignore_present_fences`): SurfaceFlinger takes both back for this composer. Tried on a device.
- **Reading a sign instead of asking**: a property tells when the screen goes off, and the number of wake-ups of the sensor
  driver tells its rate. An app that listens at the same rate as Android would stay unseen, and asking less often costs less code.
- **A lower rate also on a device in use.** An app that reads the accelerometer for its first second would see steps.

## Consequences

- An app that starts by itself on an idle device, and listens to the accelerometer, sees readings that change twice a second for
  up to 15 s, until the host has asked again. Over the API or ADB nothing can be started without ending the rest.
- The first seconds with a device that has rested read files again and unpack pages of apps.
- What is left is mostly not ours to change: the threads of the graphics driver, and Android's own services.

## Measured

One device (2 processors, 2 GiB, graphics card, screen kept on) on the reference PC, 29 December 2026, left alone after its boot.
The processor time is counted by the cycles of the device's threads in windows of about a minute; one run each.

| | Before: `luz35`, pack 0.2.22 | After: `luz37`, pack 0.2.23 |
|---|---|---|
| Processor of the computer | 4.9 % of one core (4 min after the boot) | 2.2 % and 2.6 % (5.5 and 6.5 min after the boot) |
| Memory (private working set) | 2421 MiB | 1597 and 1585 MiB |

- Of the 2.2 %, 0.65 % are the threads of the graphics driver and 1.25 % the device's own processors.
- Right after the boot the device needs more: 4.6 % after 3 minutes, and about 4 % in the minute in which memory goes back.
- Giving memory back took about a second. No app was closed, and Android's low-memory killer had nothing to do.
- The targets, 2 % and 1.2 GB, are still missed: the processor by little, the memory by a third.
