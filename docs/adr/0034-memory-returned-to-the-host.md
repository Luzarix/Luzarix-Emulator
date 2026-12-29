# 0034 — Memory Android frees goes back to the host (luz_pack 1.3)

- Status: accepted (stage B1); checked with the board's kernel and with Android (2026-12-23). It needs a runtime pack with `memory_return` and an image whose agent loads the driver
- Date: 2026-12-23

## Context

- A device's `crosvm` keeps every page the guest has touched once. After an hour of use a 2 GiB device holds close to
  2 GiB, however little Android uses then. On a computer with 8 GiB this decides how many devices run.
- The board has an optional device for it: `virtio-balloon` with free page reporting. The guest's kernel names blocks of
  free memory by itself, a few seconds after they are freed. crosvm has the device, but on Windows it ended with an access
  violation at the first report.
- Windows cannot take pages out of guest memory in the way crosvm tried. The memory is a section shared by crosvm's
  processes, and `DiscardVirtualMemory` and `OfferVirtualMemory` refuse a section (error 87, measured on Windows 11 build
  26200).

## Decision

- **How memory goes back** (crosvm patch 0015). WHPX maps guest memory in blocks of 2 MiB. A block is absent until the
  guest touches it, then it is mapped and populated at once. When the guest reports it free, it is unmapped, its
  content is given up (`MEM_RESET`) and it leaves the working set (`VirtualUnlock`): Windows reuses the pages without
  writing them to the paging file. The next touch brings the block back.
- **Reports only.** The host never inflates the balloon, so no app is closed to make room. Taking memory from idle
  devices when the computer runs short is a later step with its own decision.
- **`devices.balloon` of `luz-config` is the switch.** It is on in every profile, now in `minimal` too: that is the
  profile of weak computers, where the memory is needed most.
- **The pack says that it can:** `runtime.features` with `memory_return` in `pack.json` (`luz_pack` 1.3). `build_pack.py`
  reads it from `crosvm.exe` itself. With an older pack the device starts without the balloon and keeps its memory;
  that is no error, because nothing the user asked for is missing from the device.
- **The guest's driver** is a module of the image that no list loads. The agent loads it when the board has the device.
- **PCI addresses stay.** The balloon is the last device on the bus: the image's policy names some of the others by
  address.
- **Helper processes.** crosvm's disk and network processes map guest memory too, and Windows counts what they touched.
  They empty their working set when it passes 128 MiB.
- `LUZ_GUEST_BLOCKS=0` in the service's environment maps all memory at the start, as before, to compare the two.

## Measured

2026-12-23, `tests/spikes/b1-memory/memory_check.py`: the kernel of the image with a small init, 2 GiB, 600 MiB written,
checked and freed, twice; the working set of all crosvm processes. The computer was busy with other work, so the times
are left out.

| | Booted | Filled | Freed | Filled again | Freed again |
|---|---|---|---|---|---|
| With `memory_return` | 171 MiB | 741 MiB | 161 MiB | 747 MiB | 161 MiB |
| Runtime pack 0.2.9 | 159 MiB | 734 MiB | 734 MiB | 740 MiB | 740 MiB |

No byte was wrong in any run.

The same day with Android (image `luz28` and `luz29`, 4 GiB, `tests/spikes/release/block_check.py`): 600 MiB written into a
memory file system and freed. What the device already had free is used first, so it grows by less than 600 MiB.

| Graphics | Before | Filled | Freed |
|---|---|---|---|
| `gpu` | 4108 MiB | 4466 MiB | 4140 MiB |
| `host-cpu` | 3888 MiB | 4515 MiB | 3824 MiB |
| `guest-cpu` | 3621 MiB | 4057 MiB | 3645 MiB |

## Consequences

- The first touch of a block costs more than a page that is already there. Populating the block costs less than letting
  the guest fault its 512 pages one by one (1.6–4.3 µs against 14–28 µs a page), so the boot should not become slower;
  this is to be measured with Android.
- What Android uses as cache is not free and does not go back (since ADR 0039 and 0054 an idle device frees it first). The saving on a real device is therefore smaller than in
  the table.
- Released packs carry `luz_pack` 1.3. Programs that read 1.x ignore the new member.
