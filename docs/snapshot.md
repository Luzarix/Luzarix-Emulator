# Snapshot format

Saved states of one device: its disk, and the running Android (memory, processors, devices) when it was running or suspended
([ADR 0040](adr/0040-saved-states.md)). The calls are `devices.suspend` and `snapshots.*` of `lea/1`
([`api.md`](api.md), "Snapshots"), `vm.suspend` and `snapshot.*` of LVMP ([`lvmp.md`](lvmp.md)).

- Manifest schema: [`snapshot.schema.json`](snapshot.schema.json); example:
  [`examples/snapshot-manifest.json`](examples/snapshot-manifest.json).
- Current format: **1**. The crate `vmm/crates/memory/luz-snapshot` reads, checks, lists and deletes.

## Layout

```
<device folder>/
├── os_disk.img              # the device's disk
├── suspended/               # what the next start goes on from; its disk is the one above
│   ├── manifest.json
│   ├── machine/…            # written and read by crosvm: memory (LZ4, zero pages left out), processors, devices
│   └── services/…           # what the runtime's services need: the agent's key
└── snapshots/<name>/        # the same, with a disk of its own
    ├── manifest.json
    ├── os_disk.img          # a sparse copy
    ├── machine/…            # absent when the device was off
    └── services/…
```

A folder whose name begins with a dot is being written or used; the next call removes what a crash left of one.
`manifest.json` is written last: a folder without it is no snapshot.

| Member | Content |
|---|---|
| `name` | Of the snapshot; absent in `suspended/` |
| `created_at`, `luzvm` | When, and by which version of the runtime |
| `disk` | `bytes`; for a state whose disk stayed in the device's folder also `modified_ms`: memory and disk belong together |
| `memory` | Absent: the disk alone, the device boots from it |
| `memory.guest_mib`, `memory.files` | The memory of the device; every file of the state with its size |
| `memory.machine` | What Android has seen of the machine: `crosvm_sha256`, `host`, `settings`, `layers`, `command_sha256` |

## Rules of a load

| Check | Rule | Otherwise |
|---|---|---|
| Format | Equal to the runtime's | `incompatible` |
| Files | Every listed file is there with its size | `incompatible`: damaged |
| Disk of `suspended/` | Not written since | The device boots |
| `machine` | Equal member by member: runtime pack, processor and build of Windows, the device's settings, layers, command line | The device boots |
| The load itself | Android's shell answers within 45 s | The device boots |

- "The device boots" is never an error: `restored` of `vm.status` and `DeviceInfo` is `{resumed: false, refused: "<why>"}`. With
  `{resumed: true, ready_ms}` Android went on.
- A state in `suspended/` serves **one** start. Loading a snapshot puts its disk and its state into the device's folder; the snapshot stays
  as it is and can be loaded again.
- What Android had not written to its disk when it was suspended exists in the saved memory only. When that is dropped, the device boots as
  after a power cut.
- After a load the guest's clocks go on from where they stopped, the wall clock is set through the agent, and connections
  over vsock are new.
- A running Android is saved in the graphics mode `guest-cpu` with a runtime pack that has the feature `snapshots`
  ([`packs.md`](packs.md)). A snapshot of a device that is off needs neither.

**Privacy.** Memory contains everything apps had in it, passwords and session keys among them, and the disk everything on it. A
snapshot is as private as its device, belongs to this computer and is not made to be passed on.

## Versioning

`format_version` is an integer; a change of the layout or of the meaning of a member raises it. Files in `machine/` are crosvm's: a
state is read only by the crosvm that wrote it (`crosvm_sha256`), so a change there needs no new format. Another format is refused by
name, never read halfway, and can still be listed and deleted.

## Checks

| Where | What |
|---|---|
| `vmm/crates/memory/luz-snapshot/src/` | Layout, a damaged or foreign state, the first difference of two machines, a state used once, what a crash leaves |
| `vmm/crates/service/luz-device/tests/run/saved_cases.rs` | Suspend, go on, a snapshot of a running device, a refused and a failed load, against a stand-in for crosvm |
| `vmm/crates/service/luz-server/tests/snapshots.rs`, `vmm/bins/luzctl/tests/cli.rs` | The methods of the service, `luzctl` |
| `tests/contracts/test_formats.py` | Schema and example |
