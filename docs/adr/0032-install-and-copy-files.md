# 0032 — Installing apps and copying files through the agent

Status: accepted (2026-12-23). LVMP 1.12. Checked on devices the same day (image `luz28`, `tests/spikes/release/block_check.py`):
files of 64 MiB arrive unchanged at 6–17 MiB/s on a busy computer, an app is updated in 0.7 s. It needs crosvm patch 0017.

## Context

A user drops a file on the device's window: an APK should be installed, any other file should appear in Download.
It must work without ADB, without root and without settings, and the same way for scripts.

## Decision

- **Through `luzarix-agent`, not ADB.** The agent already is the authenticated channel into the guest (ADR 0003) and
  works when root is switched off (ADR 0030) or when nobody enabled ADB. ADB would add a client program, its server
  on the host, a key to trust and a port.
- **The runtime reads the host files** (`app.install`, `file.put` take absolute paths) and sends them in parts of at
  most 256 KiB. The client runs as the same user, so no right is gained by naming a path.
- **Apps go through Android's package installer** (`pm install-create`, `install-write` from standard input,
  `install-commit`): nothing of an APK is stored twice, the splits of one app share a session, and Android makes every
  check it makes for any installation. A session without a part for 60 s is abandoned. Android keeps an unfinished
  session and its bytes for days, so the agent writes the open one down and abandons it after the next start.
  The bytes and the commit, which can take minutes, go over a second connection (vsock 9901, the same key), so the
  services that share the first one (health, clipboard, render rate) do not wait for them. Each transfer has a session
  of its own there, and the agent serves them at the same time: an app is installed while a large file is copied.
- **Other files go to Download only**, under a plain name without a path; an existing file is never overwritten, and
  nothing is run.
- **What is checked:** the host path is a regular file, an `.apk` starts with `PK`; the guest checks every name, size
  and order again and the free space of `/data`. Names reach programs only as arguments, never in a line a shell
  reads.
- **What is not checked:** the content of an APK. What the user installs is the user's choice.
- **Not over the network.** These methods name files of this computer, so `device.call` from a network client must
  refuse them (ADR 0031: a method the table does not list is refused).

## Consequences

An image built before this has an agent without the methods: the runtime answers `not_supported`, detail
`old_image`. `.apks` and `.xapk` archives are not read yet.
