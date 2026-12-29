# 0014 — Device health: issues inside Android (LVMP 1.6, lea/1 1.2)

- Status: accepted
- Date: 2026-12-03

## Context

A device that boots is not yet a device that works. Android 17 on the board kept its phone process in a loop
("isn't responding" every ~20 s, `system_server` busy) because the radio HAL it waits for was stopped in Wi-Fi mode;
`system_server` and the Bluetooth app waited forever for the Bluetooth, UWB and Thread HALs; the GNSS HAL crashed
whenever an app started GPS. Nobody saw it from outside: the service reported `running`. Stability is a requirement
on a par with speed.

## Decision

- **Who watches.** The device's runtime. `luzarix-agent` keeps a journal (`health.read`): Android's event log
  (`am_anr`, `am_crash`, a second `boot_progress_system_run` = the framework started again) and the kernel log (init
  services ending with an error or a signal); the runtime reads it every 5 s, together with the tombstones the guest
  sends (native crashes; the text copy counts) and `/proc/meminfo`.
- **What counts.** One entry per kind and process, with `count`, `first_ms`, `last_ms` and the last `reason`. Kinds:
  `anr`, `crash`, `native_crash`, `system_restart`, `service_restarts` (from the third failing exit of one init
  service within 5 minutes), `low_memory` (available memory below 300 MB in 6 samples in a row, again only after it
  was back above 400 MB).
- **LVMP 1.6:** method `vm.health` → `{issues, memory?}` (the newest first; `memory` `{total_mib, available_mib}`);
  event `vm.health_issue` with the issue whose count changed, at most once per issue per poll.
- **lea/1 1.2:** event `device.health` `{device, issue}`; `DeviceInfo.health` holds the issues of the running
  instance (at most 32) and keeps them after the device stops, until its next start. `luzctl device <d> health`
  prints `vm.health`.
- **What fails an image.** The stability check (`tests/stability/stability_check.py`, step 6 of the image pipeline):
  30 minutes idle and 30 minutes of the reference scenario; any ANR, framework restart, init service restart loop or
  crash of a system process fails it.
- **Board rules that came with it** (image `luz21`): the RIL runs in every network mode, the host's modem has no
  SIM card without a mobile network, airplane mode is the `none` mode; Bluetooth, UWB and Thread are unavailable
  features until their host sides land; the GNSS answer starts with the `Fix` line the AIDL HAL parses.
- **Bluetooth is there and off** (image `luz29`, 2026-12-23). Without an adapter two pages of Android 17's Settings ended
  as soon as they were opened, Accessibility and Connected devices: their code does not expect a phone without
  Bluetooth. The features are declared again and the adapter is off on a new device, so nothing waits for the missing
  controller. Turned on by hand it stays at "turning on" and can be turned off again.

## Consequences

- Clients show trouble the moment it happens (the manager's device card) and scripts can gate on it.
- An image whose agent has no `health.read` still reports native crashes from tombstones.
- Counting is per running instance: a restart of the device starts from zero; a restart of `luzd` adopts the counts
  through `vm.health`.
