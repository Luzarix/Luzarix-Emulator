# 0040 — A device that goes on where it was: suspending and snapshots

- Status: accepted (stage B1); suspending, going on and snapshots of a running device work on a device; open: the times on a
  computer without other work ("Evidence"). Snapshots of the disk work with every runtime pack, saving a running Android needs a
  pack with `snapshots` (crosvm patches 0020–0023; 0025 for the console after a restore, 0027–0029 for a
  device saved in the middle of its work) and image `luz33` for sound that goes on after every save (kernel patch 0003)
- Date: 2026-12-24

## Context

- A prepared image (ADR 0029) starts in about 20 s, an ordinary boot in 40 s. Who keeps ten devices does not need ten of them all
  day, and wants each back as it was: the app open, logged in, on the same page.
- crosvm can save a virtual machine and go on from it in a **new** process (`suspend`, `snapshot take`, `--restore`). On Windows
  this was never finished: the processors' state on WHPX was incomplete, time ran on while the machine stood still, the display's
  process wrote nothing, and memory was written whole.
- gfxstream saves its state only with `VulkanSnapshots`, which turns off the paths that make mode `gpu` quick (calls without a
  reply, direct memory). Devices would be slower all the time for something they do rarely.
- A running Android holds its identity in memory: serial number, Android ID, the keys of its session. Two devices that went on
  from one state would be the same device twice.

## Decision

**Two uses, one format** ([`docs/snapshot.md`](../snapshot.md)).

- **`devices.suspend`** writes the running Android beside the device's disk and ends the device; the next `devices.start` goes on
  from there. The state is used **once**: the disk moves on with Android, and memory with a later disk ruins the file system.
- **`snapshots.save` / `load` / `list` / `delete`** keep the device under a name, with a sparse copy of its disk, and can be loaded
  as often as wanted. Of a running device the snapshot holds Android and the device goes on after it; of a stopped one it holds
  the disk (and Android, when the device was suspended).
- **A running Android is saved in the mode `guest-cpu` only.** In `gpu` and `host-cpu` both calls answer `not_supported` with the
  reason; a snapshot of the stopped device works in every mode.
- **No golden snapshot of memory.** `snapshot.golden.prepare` of LVMP refuses and names `images.prepare`: a disk that every device
  of the image can start from, with an identity of its own each.

**crosvm saves, the runtime decides.** The runtime talks to crosvm through crosvm's own commands and its control pipe, which exists
only on devices that can be saved. The guest's processors stop, the queues are drained, memory, processors and devices are written,
the disk is copied while nothing moves. Memory leaves out what is zero and is packed with LZ4 on several processors, which crosvm
has already; zstd would have saved some room for a new dependency and a slower load.

**Only the same machine goes on.** The manifest names what the guest has seen: the hash of crosvm, the processor and the Windows
build, the device's settings, its layers and a hash of crosvm's command line. The first difference is the answer
(`the device's setting `cpus` changed since the state was saved`). The proxy is left out of it: it is the host's business, may
change between two starts, and may hold a password.

**A state that does not fit never keeps a device from starting.** A refused, damaged or failed state leads to an ordinary boot, and
`restored` of `vm.status` and `DeviceInfo` says why. What is dropped is what a power cut would have cost: data Android had not
written to its disk yet. The load runs in a process of its own, because a crosvm that fails half-way leaves pipes behind that the
boot needs. A loaded Android counts as running when its shell answers, not when crosvm started.

**Time.** The guest's clocks stand still between saving and going on, so no timer fires a day late at once. The wall clock is set
through the agent as soon as it is connected again, and looked at again 3, 8, 18, 38 and 78 s later: Android keeps the answer of its last
NTP question with the elapsed time of then, and puts that old time back as soon as Wi-Fi has returned. Since image `luz32` the cause
is gone as well: with every `time.set` the agent tells Android's time service (`cmd time_detector suggest_external_time`), and the
overlay `time-from-host` puts that source (`external`) before `network`. The runtime sets the time once at the beginning of every
run, so that Android always has it. The agent does not wait for Android before it answers the host.
Every connection over vsock is told that it ended, as after a cable was pulled.

- "Set time automatically" switched off: Android keeps what it is told and does not use it; the clock itself is still the computer's,
  the runtime puts it back at its next look (up to 10 minutes later). This was so before; a time of one's own in a device does not last.
- Images without the overlay (`luz26` to `luz31`, a user's own system) and an older agent: only the repeated look, so the clock may
  be wrong for some seconds after a standstill.
- What Android was told counts for a day; then `network` counts again until the next correction, which tells it anew.

**Sensors.** Android's sensor driver asks for its channel once, when it starts, and reads whole messages with its lock held: a message
cut in two would stop it, and Android with it. So the runtime ends the message it is writing before the machine stands still, and
sends again as soon as Android runs, also from a loaded state, where the driver does not ask. While the driver starts, nothing is
sent until its first order: before that it closes the channel once and loses what is in it.

**Files.** States are written in a folder whose name begins with a dot and renamed when they are whole, with the manifest last.
Memory files are only read once written, so a snapshot and the suspended state made from it share them (hard links). The agent's key,
which the running Android holds, is kept with the state in a file only the user can read. A state contains everything that was in
Android's memory: it is as private as the device's folder, and is not made to be passed on.

**Format 1 is rewritten.** Nothing ever wrote the format of the first draft (a file per processor and per device). crosvm's folder is
now one part of a snapshot with its files and sizes listed.

**In the service** one call at a time works on the files of a device (`busy` for another). A suspended device is not cloned
(`vm_state`): its disk alone would be the disk of a machine that lost its power; start and stop it first. The new methods
work over the network like `devices.clone` and `devices.delete` do; LVMP's `snapshot.*` stay closed there (ADR 0031), the service has its own.

## Consequences

- A device in `gpu` mode still boots; faster starts there are a matter of the boot itself.
- After an update of Windows or of the runtime pack a suspended device boots once.
- A suspended device takes room on the disk: the memory it used, packed. The room is checked before anything is written
  (`resource`), and 1 GB stays free for the other devices.
- macOS: the at-rest snapshots work as they are; its VMM brings its own way to save a running Android and its own `machine`.

## Evidence

- Unit tests of the patches: two partitions of the Windows hypervisor, the second gets the registers and the time of the first;
  memory with holes, easy and hard to pack, comes back unchanged, and a file cut off is refused.
- `luz-device/tests/run/saved_cases.rs` runs suspending, going on, saving, a refused and a failed state against a stand-in for
  crosvm; `luz-server/tests/snapshots.rs` runs the methods against a stand-in for the runtime.
- On a device (Android 17, `guest-cpu`, 2 vCPU, 2 GB, a computer under full load of other work): suspended for 69 s, it went on with
  the same processes, the app in front and the right time, and its services connected again; loaded from a snapshot it went on too.
  753 MiB packed. The first try took 20 s to come back, 17 s of them for the memory; the cause was threads started anew for every few
  pieces, and the same file loads in 1.3 to 3.1 s since then (measured outside of a device).
- The same try showed two mistakes in crosvm that only a device shows, both corrected with a unit test: a device ended after a
  snapshot of it while it ran (the sound device could not start its queues again), and the display kept no picture that lay in guest
  memory. Both corrections were seen working on 2026-12-24: the device went on after a snapshot of it, and the picture after a restore
  was the same (99.9 % of its points). 20 rounds of suspending and going on (2 vCPU, 2 GB) came back to the same Android, no app and no
  service ended.
- The time (2026-12-24, image `luz30`): with the repeated look alone the clock was 35 s behind once, about 3 s long, after a standstill
  of 35 s. With the new agent and the overlay, put into the running device by bind mounts, it stayed right within 0.2 s for 90 s, after
  60 s suspended and after 74 s of saving while the device ran, though Android asked its old NTP answer again 6 s after the restore.
  With "Set time automatically" off, a time one hour ahead was put back by the runtime's next look.
