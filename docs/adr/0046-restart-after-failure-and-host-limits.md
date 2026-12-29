# 0046 — A failed device starts again, and a computer knows its limits (lea/1 1.9, luz-config 1.4)

- Status: accepted
- Date: 2026-12-24

## Context

ADR 0021 starts a device again after a lost graphics card, and only then. A device used by a scenario all night stays down
after any other end, and one whose Android has stopped answering stays "running" for ever. On the other side, nothing tells
a person how many devices this computer can take: the profiles have one size for every computer, and the first sign of too
many is that all of them become slow.

## Decision

### Starting again

- **Configuration** `recovery: {after_failure?, when_frozen?}` (`luz-config` 1.4).
  - `after_failure`, absent = **on**: a booted device whose virtual machine ended by a failure is started again. A failure is
    `gpu_lost` (ADR 0021) and `vm_failed`: a process of crosvm ended with an error or crashed, or the runtime itself (`luzvm`) did. The
    runtime writes `exit.json` at every end it lives to see; a booted device whose connection ended without a word and that has no such file
    lost its runtime. The virtual machine is in the runtime's job and ends with it, but its processes need seconds for that:
    every start waits until they hold neither a pipe nor the disk of the device (at most 45 s). Android switching itself off, a guest that
    restarts itself, and everything a client asked for are no failures. An end during the boot is none either: it would fail again.
  - `when_frozen`, absent = **off**: a device that does not answer is ended and started again. Off, because a
    wrong guess costs a person's work; a scenario that runs alone turns it on.
- **Frozen** means: the virtual machine runs, is not paused, saved or restored, the device had booted, and the agent has answered
  nothing for 60 s though it was asked every 5 s — and for the last 30 s ADB's service in the guest did not answer either. Two
  independent paths, because an agent that crashed alone is no frozen device. A link to ADB opens before the guest accepts it, so
  the second path greets as an ADB host does and waits for the first byte. A guest that closes the link has ADB switched off and
  is not frozen. While another ADB client holds the port, or ADB was switched off when it answered last, the console is asked instead with
  an empty line, which the guest's terminal echoes; its silence counts only when it has answered before in the same run, and an answer that
  comes late counts for the next question: a guest on a busy computer is slow, not frozen. A device nobody uses has a lowered share of the
  processor (ADR 0030) and can stand still for seconds there: at the first silence of the second path it gets the usual share back, and the
  30 s count from then on. Where neither can be asked the device counts as not frozen.
  The runtime reports a freeze as the health issue `not_responding` (ADR 0014) for every device, and the service acts on it only
  with `when_frozen`. When the host itself slept or was so busy that the runtime's own loop came late by more than 5 s, the time
  counts from there anew.
- **Bounds** are those of ADR 0021 and shared by all causes: 3 starts in 30 minutes, after 5, 15 and 45 s; a client's start, stop
  or kill drops a pending one. The third failure leaves the device stopped with its reason.
- `device.state` says it: `cause` gains `vm_failed` and `not_responding`, with `restart {attempt, of, after_ms}` as before. The files of the
  failed run (`exit.json`, the crash record, the last logs) are kept as `failed/<time>/`, 3 of them, and go into the diagnostic
  bundle (ADR 0045): a restart must not wipe the trace of what it hides.

### The computer's limits

- **`host.check`** gains `limits` `{memory_mib, processors, performance_processors?, data_free_mib, disk_write_mib_s?, profiles: [{profile, cpus, memory_mib,
  fits_at_once, bound_by}]}`: for each profile, the size a device of it gets here and how many run at once before the computer
  gets slow, with the word that says why (`memory`, `processor`, `graphics_memory`, `disk`).
- It is **calculated from what Windows says and what a device costs**, with the costs measured by us and written in one table
  with date and method, not from a run of a minute at the first start: nobody waits for it, and its result does not depend on
  what else the computer did in that minute. One thing is measured, because nothing tells it: the writing speed of the data folder's disk
  (128 MiB, unbuffered, at most 2 s), only with `refresh: true`.
- **The size of a device is decided when it is created**, never at a start: the service writes `cpu.count` and `memory.size_mib` into the
  configuration when the caller left them out and this computer cannot give the profile's own (less than 8 processors or 12 GiB). An
  existing device keeps what it has, also on another computer.
- **Too many at once is a notice, not a refusal:** `devices.start` answers as always, and `DeviceInfo` gains `notices`
  `[{kind, message}]`, here `host_is_full` with the word that says why. It belongs to the running instance and goes with it. A start
  that cannot get its memory at all is refused, as before.

## Consequences

- A device in a scenario comes back by itself after a crash; the scenario sees `device.state` and goes on or starts over.
- A weak computer gets devices of a size it can run, and a person sees the number before trying it out.
- The table of costs must be measured again when a device's cost changes (ADR 0034, 0039); the final test phase does it.
