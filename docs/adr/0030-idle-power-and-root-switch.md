# 0030 — An idle device gives way to the user's programs, and root can be switched off (LVMP 1.11, luz-config 1.4, lea/1 1.9)

- Status: accepted (task W1); checked by tests without a device, the live measurements are still to be made. The root
  switch needs an image with the feature `root_switch`
- Date: 2026-12-23

## Context

- ADR 0022 lowers the render rate of a device nobody watches and leaves the processor to a later step. `crosvm` and
  `luz-net` run at the normal priority all the time, so several idle devices compete with the program the user works in.
- Images are `userdebug` builds: `adb root` and `/system/xbin/su` give root to anyone who has a shell. That is what most
  users of an emulator want, but not all: an app that is being tested, or a script from somewhere else, may do more in
  the device than intended.
- Every client keeps its own copy of the numbers behind the profiles (`minimal`, `testing`, …) to show them.

## Decision: the processor

- **What changes.** The priority class of `crosvm`'s processes and of `luz-net`, and with the mode `eco` also Windows'
  EcoQoS (a low clock, the efficient cores where there are any). `luzvm` keeps its priority: the guest's hardware
  services wait for its answers on deadlines.

  | Lowest mode (`power_mode`, or the pinned one) | The device is in use | The device is idle |
  |---|---|---|
  | `performance` | usual | usual |
  | `balanced` | usual | `reduced`: below-normal priority |
  | `eco` | usual | `economy`: below-normal priority and EcoQoS |

- **In use** is what ADR 0022 calls watched or driven, with two additions: a running `device.call` counts for as long as
  it runs, and ADB counts. So a device behind a window, a video stream, an automation script or an `adb pull` has all of
  its speed. Sound that somebody hears, a camera an app uses and a video an app has open in the graphics card's decoder
  ([ADR 0041](0041-video-decoding.md)) count too: they stop or drop pictures when the processor is late. So does a
  device that is being saved ([ADR 0040](0040-saved-states.md)): it stands still until its memory is written.
- **ADB without LVMP.** The runtime carries the ADB connection and reads the headers of its messages, not what is in them. A
  service being opened and data sent to the device are work, and so is 1 MiB a second or more from it. An open
  connection and a `logcat` that somebody left running are not. A device stays in use for 30 s after the last of these;
  a scenario with longer pauses that must not slow down gets `power_mode: performance`.
- **When.** Never in the first two minutes after the boot, when Android still works; down after 10 s of being idle; up
  within 100 ms. The usual share returns before the device shuts down.
- **LVMP 1.11:** `vm.status` `power.processor`: `usual`, `reduced` or `economy`. A pin (`vm.power_mode.set`) replaces
  the lowest mode here too; it does not slow a device that is in use.
- The memory, ADB, the agent and the network of an idle device stay as they are. Nothing in the guest is told.
- macOS: the same policy runs, the host part answers "not supported" until the port sets thread QoS classes.
- **Not decided: pausing the VM of an idle device.** It would save more, but the guest's clock stands still, so alarms,
  push messages and open connections break, and something has to wake the device for each ADB or network packet. That
  needs measurements and a decision of its own.

## Decision: root

- **`root` in `luz-config` 1.4**, optional. Absent or `true`: as before. `false`: `adb root` and `su` give nothing. It
  takes effect at the next start, in both directions, and leaves nothing on the device's disk.
- **How.** The runtime passes `androidboot.luzarix.root=off`. Before any program of the user runs, init has the agent bind
  a file that cannot be executed over `su`, and it answers every `adb root` by setting `service.adb.root` back to 0 and
  restarting `adbd`. Host code that used `su` on the console has other ways for such a device: `adb.trust` of the agent
  for the host's ADB key, `reboot -p` as the shell user for the clean shutdown.
- **It is a safety switch, not a disguise** (ADR 0009). The build type, the build tags, the fingerprint and every other
  property stay as they are, the file over `su` says what it is, and an app that asks learns that this is a `userdebug` build
  of an emulator.
- **What it does not close.** The agent runs as root, because it is the device's own hardware service, and answers only
  the host. `run-as` and debuggers attach to any app as on every `userdebug` build. A user who changes the image or the
  kernel command line can open root again: the switch protects a device from what runs in it, not from its owner.
- **An older image cannot do it** and must not pretend to: without the feature `root_switch` in the image's
  `android.features`, `devices.create` and `devices.update` answer `not_supported` with the detail `config.root`.
- **Prepared disks (ADR 0029)** are always made with root on. The switch is applied at every start and nothing of it is
  kept in `userdata`, so devices with and without root may start from the same disk.
- `agent.root.set` stays reserved in LVMP: switching at run time would leave the programs that already became root.

## Decision: `profiles.list` (lea/1 1.9)

`profiles.list` → `{profiles: [{id, cpu_limit, defaults}]}`, computed from the table `luz-config` resolves with.
`defaults` has the shape of the configuration's own members, so a client can show it or write it into a `config` as it is.

## Consequences

- Present devices change without anybody asking: `minimal` is `eco`, `automation` and `testing` are `balanced` by default.
- On a busy host an idle device gets little processor time, and apps in it may be reported as not responding. A device
  that must work unwatched and undriven gets `power_mode: performance`.
- The gain is not known yet: nothing was measured. An idle device uses little to begin with (0.02–0.08 cores,
  ADR 0022), so expect it mostly where apps keep working in the background, and in the priority itself.
- `adb root` prints "restarting adbd as root" on such a device, because the client prints what the device's `adbd`
  announces; the shell after it is still the `shell` user. Between the property's change and init's answer there is a short moment in
  which a starting `adbd` could read 1; the restart that follows ends it.
- `userdebug` stays the only build type of our images; a `user` build would be another image to build and test.

## Evidence

- Tests without a device: the policy and its waits (`luzvm`, `board/power.rs`), priorities and EcoQoS of real processes
  and of their children on Windows (`luz-platform`), the messages of ADB in pieces of any size (`luz-links`), the boot
  property, the shutdown and the console without `su` (`luz-device`), the refusal for an older image (`luz-server`), the
  host's ADB key written by the agent (`luzarix-agentd`, `root.rs`).
- `adbd` reads `service.adb.root` once when it starts, and the shell user may ask init to power off: read in AOSP's
  sources, not tried on our image.
- No device was started and no image was built for this record.
