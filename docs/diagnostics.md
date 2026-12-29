# Logs, traces and the diagnostic bundle

Errors are analysed from artifacts, not guessed. The bundle is the first thing anybody opens, an agent included.

## Logs

The files are in the device's folder (`devices/<id>/` in the service's data folder); the service's own `luzd.log` is in the
data folder.

| File | What writes it |
|---|---|
| `runtime.jsonl` | The device's runtime (`luzvm`): one JSON object per line, `ts` (UTC, seconds), `level` (`info`, `warn`, `error`), `target`, `device` (its name), `msg` |
| `runtime.err` | The runtime's error output: the reason of a start that failed |
| `crosvm.log` | The virtual machine monitor |
| `serial.log` | The guest's kernel from its first line on, `init`, and the serial console |
| `kernel.log` | Only when an image's kernel writes to the board's first virtio console (`hvc0`); ours does not |
| `logcat.log` | Android's log |
| `luz-net.log` | The device's own network stack |
| `modem.log` | The modem: numbers, calls and messages |
| `exit.json`, `crosvm-crash.log`, `crosvm-crash-*.dmp` | How the last run ended, and a crash of the virtual machine monitor |
| `tombstones/` | Android's reports of crashed native processes |
| `failed/<time>/` | Copies of these files for the last three runs that failed, kept before a restart writes new ones; the time in Unix milliseconds |

### The bound

A log does not fill the disk: at 16 MiB `<name>.log` becomes `<name>.1.log` (`runtime.jsonl` → `runtime.1.jsonl`), of which
one is kept, and a new one begins at a whole line. A line that does not fit even alone is cut a sixteenth over the bound.
Whoever reads a log reads both parts.

- `runtime.jsonl`, `kernel.log`, `serial.log` and `logcat.log` are written by `luzvm`: the guest's first virtio
  console (hvc0), its Android log (hvc2) and its serial console with the kernel's lines come to it through pipes. It always reads them: when the disk is full, lines are
  lost and the guest goes on. What a pipe still holds when the virtual machine monitor dies is read into the log.
- `luz-net.log` is written by `luz-net` itself: it is turned before that program starts, not while it runs.
- `crosvm.log` is written by the virtual machine monitor itself and begins anew at every start of the device; within one
  run it has no bound.

The writer and the names of the parts are in `vmm/crates/platform/luz-platform/src/log_file.rs`.

Rules for whoever writes a line:

- No keys, tokens or passwords. The address of a proxy may be logged here, where only the user reads it; the bundle hides it.
- `info` and above stay cheap: nothing per exit, per packet or per frame.

## The bundle

`devices.diagnose` ([`api.md`](api.md)) makes one file of all that, for a running and for a stopped device. The service writes
`diagnostics/<device name>-<time>.zip` in its data folder and keeps the newest 10. Nothing is sent anywhere.

```
luzctl device <device> diagnose [--out <folder>] [--trace <seconds>] [--memory]
```

| In the bundle | What it is |
|---|---|
| `versions.json` | Service, API, LVMP, runtime pack, image, the system's build, processor, graphics card and its driver |
| `host.json` | The result of `host.check` |
| `config.json` | The device's configuration |
| `state.json` | `device`: the `DeviceInfo`; `answers`: what a running device answers to `vm.status`, `vm.stats`, `vm.health`, `agent.health`, `net.status` and `net.stats`, or why it does not |
| `logs/` | The last 8 MiB of each log (of both its parts, the older first), whole lines; `luzd.log` with the lines that name the device |
| `crash/` | `exit.json`, `crosvm-crash.log`; with `memory`, the newest minidump up to 64 MiB |
| `tombstones/` | The newest 10 |
| `failed/<time>/` | The logs, `exit.json` and `crosvm-crash.log` of the last three failed runs, with the limits above; their minidumps with `memory` |
| `trace/` | With `trace`, the two files of a recording made now (below) |
| `manifest.json` | Every file with its size and SHA-256, and what was left out |

The answer has the same list (`files`) and names what is not in the bundle with the reason (`left_out`), so that a client can
show both **before** anybody passes the file on. What cannot be read or made — a trace of an older image, a device that does
not answer — is named there too and never keeps the bundle from being made.

### What it never holds

- Disks, memory and snapshots of the device, keys, the clipboard, screenshots. A minidump is memory of a process, so it goes in only
  when it is asked for (`memory`).
- `modem.log`: it holds the numbers of the SIM and what was sent to them.
- Hidden as `***` in every text file: passwords, addresses and user names of the device's proxies and of all in the service's list (also where a log has them without the URL),
  users and passwords in any URL, `Authorization` headers, bearer tokens, cookies, access tokens, the phone number of the SIM.
- The user's folder is written as `%USERPROFILE%`: its name is often that of a person.

Masking knows kinds of secrets, not every secret: an app can write anything into Android's log, and a trace names the programs that
ran. Look at the files before you publish them.

`vmm/crates/platform/luz-diag` makes the bundle. Its `mask` is the only way into a text file of it, with a test per kind of
secret.

## Traces

`agent.trace` ([`lvmp.md`](lvmp.md)) records 1 to 60 seconds with Android's own `perfetto`, for questions the logs do not answer: which
thread ran, which frame came late, what waited for whom. `luzctl device <device> diagnose --trace 10` puts one into a bundle.

| Category | What is recorded |
|---|---|
| `graphics` | The drawing of the apps and of SurfaceFlinger, which frame came late and why |
| `input` | Touches and keys on their way to the app, not what is typed |
| `scheduling` | Which thread runs when, what wakes it, the processor's clock and sleep |
| `memory` | Memory of the processes and of the system, reclaiming, garbage collection |
| `binder` | Calls between processes |

Without a choice all five are recorded. The guest keeps the newest 64 MiB: when they are full, the oldest events go, so name the
categories for a long recording.

- `<time>.perfetto-trace` opens in [ui.perfetto.dev](https://ui.perfetto.dev) (the page reads the file in the browser) or any other
  reader of perfetto's traces.
- `<time>.host.jsonl` is the host's side, one line every 100 ms:

| Member | Meaning |
|---|---|
| `boot_ns` | The guest's boot time in nanoseconds, the clock of the recording: lay both over each other with it |
| `frames` | Frames the display published since it started; `null` without a display |
| `processor_ms` | Processor time the device's processes used so far on the host |
| `resident_mib` | Their memory on the host |

Both stay in the device's folder `trace/`, the newest three recordings.
