# 0035 — The turned picture and the shared clipboard

Status: accepted (2026-12-23). LVMP 1.12. Checked on devices the same day (image `luz28`): Android turns within 0.3 s, a touch in
the turned picture lands where the table says, text with Cyrillic letters and emoji comes back unchanged and is in no log.

## Context

A window on the host has to know how Android turned the picture, and people expect copy and paste between the device and
the computer. LVMP names `display.rotate` and `agent.clipboard.*` since 1.0; nothing served them.

Android gives the clipboard only to the app with the focus and to the current input method. The rotation is known to any
app that has a display listener.

## Decision

- **The board's input method watches both.** `luzarix-ime` is the current input method of every device and runs all the
  time, so no further service or permission is needed. It reports to `luzarix-agent` over the socket they already share.
- **The host waits, it does not ask again and again.** The agent has one more port, vsock 9902, with the same key: a call
  of `events.next` there is answered when the next change happens, or after 30 s. The other sessions are not held up. The
  greeting names the port (`events_port`), so the runtime leaves an older image alone.
- **LVMP events** `display.changed` (the display as in `display.info`) and `agent.clipboard_changed` (`characters`,
  `sensitive`).
- **The panel does not turn.** Frames and touches stay in the panel's coordinates, as with a real phone. `turns` in
  `DisplayInfo` is the number of quarter turns clockwise of the picture on the panel; a client turns the picture back by
  as many and its touches the other way. The guest's touchscreen driver would otherwise have to be told of every turn,
  and a frame would sometimes come with the wrong one.
- **`display.rotate` locks the rotation** as the user's own setting does; `rotation: null` gives it back to the sensors.
  Apps that fix their orientation are not forced: the answer says how the picture is turned then.
- **The event carries no text.** A client fetches it with `agent.clipboard.get` when it wants it. The text is in no log,
  neither the host's nor the guest's.
- **Which way text goes is the client's decision, and the user's.** The rules for our own clients:
  - device → computer: only while the device's window has the focus, never a text the app marked as sensitive;
  - computer → device: only when the user pastes. The device never learns what is copied on the computer.
- A text that came from the host is not reported back as a change.
- At most 262144 characters: Android passes the clipboard between its processes in one message of 1 MiB.

## Consequences

An image built before this has neither: `display.rotate` and `agent.clipboard.*` fail with `not_supported`, and
`display.info` answers the panel's own orientation. Pictures and files on the clipboard are not passed; files have
`file.put` (ADR 0032). A client that runs with a user's own input method in place of the board's gets no events.
