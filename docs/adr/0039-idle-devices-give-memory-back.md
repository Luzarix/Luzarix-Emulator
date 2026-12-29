# 0039 — Idle devices give their file cache back when the computer runs short

- Status: accepted (stage B1); checked on a device 2026-12-23 (image `luz29`, 4 GiB, mode `gpu`, after 30 pages of Settings
  and nine apps): 100 s after the last use it held 3641 MiB instead of 4832, and no app had ended. It needs what ADR 0034 needs and an
  image whose agent knows `memory.give_back`
- Date: 2026-12-23

## Context

- Free page reporting (ADR 0034) returns what Android frees. Android frees little by itself: it keeps every file it has
  read as cache, up to several hundred MiB on a 2 GiB device.
- On a computer that runs short, Windows then writes pages of idle devices to the paging file, and the device in front
  waits for the disk.

## Decision

- **The guest drops its file cache, on request.** `memory.give_back` of the agent writes 1 to `drop_caches`: pages of
  files that nobody has mapped and that are written already become free. Then it asks the kernel to move free pages
  together, because reports name blocks of 2 MiB. The balloon reports the blocks as before.
- **No app is closed and nothing is lost.** What Android needs again it reads again.
- **Not by inflating the balloon.** An inflated balloon takes memory whether the guest can spare it or not: Android would
  close background apps, and the host would have to give the memory back in time.
- **When.** All of these at once:
  - the computer has less than an eighth of its memory left, on a big one less than 2 GiB
    (`LUZ_LOW_MEMORY_MIB` in the service's environment replaces the limit; 0 switches this off);
  - the device has been idle for more than a minute: nobody watches or hears it, no program works with it (ADR 0030);
  - it was not asked in the last ten minutes.
- **A device pinned to full performance keeps its cache**, as it keeps its share of the processor.
- **`devices.balloon` of `luz-config` is the switch** for this too: without the balloon the host would gain nothing.
- **Every runtime decides for its own device.** The service does not have to rank devices, and nothing is left undone when
  it is not running.

Since 2026-12-29 an idle device is also asked when the computer has enough memory, and gives more than its file cache
([ADR 0054](0054-idle-devices-rest.md)).

LVMP `vm.stats` tells how much the device holds (`host_resident_mib`), so the effect can be seen. The members it cannot
fill on this VMM (`disk`, `net`, `exits_per_second`, `balloon_mib`) are now optional; no released program read them.

## The first boot (2026-12-28, image `luz35`)

- Android's `NetworkWatchlistService` read every installed app from end to end while the device booted for the first time, and
  would have done so once a day: 381 MiB of the browser and 307 MiB of the WebView alone, seen with a trace of the page cache.
  It makes checksums for a report about addresses of a list that the phone's maker brings; AOSP has none.
- It is off by Android's own setting (`network_watchlist_enabled`). The service looks at it when it is created, a tenth of a
  second after there are settings. Asking for them every 100 ms came 12 ms too late in one of 7 first boots (4192 MiB
  again), `cmd -w`, which asks once a second, 700 ms. So the agent writes `settings_global.xml` with this one setting before
  Android starts for the first time (`watchlist.rs`); Android reads the file and adds all its own.
- The device of 4 GiB held 4427 MiB of the computer after its first boot with the service and 3302 MiB without it (one
  device each, `block_check.py`, the settled number of the check `memory`).

## Consequences

- The first minute with a device after that is slower where it has to read files again.
- An image without the method keeps its cache; the runtime notices it at the first request and does not ask again.
- Memory of apps stays. When that is not enough, fewer devices is the answer, and that is the user's decision.
