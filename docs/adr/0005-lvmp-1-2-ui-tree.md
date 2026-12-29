# 0005 — lvmp 1.2: the screen's UI tree from the guest (`agent.ui.tree`)

- Status: accepted (owner requests 2026-12-01: a low-level fast channel for UI elements instead of
  `uiautomator dump`; then: every element that is really on the screen)
- Date: 2026-12-01

## Context

The engine read the screen with `uiautomator dump` over ADB: a new Android VM and a new UiAutomation
connection per call, then an idle wait — 2.1–4.1 s on the reference PC, and it fails while the screen
animates. It also reads only the active window, and apps that build their accessibility tree only once a
client is connected (WebView, Flutter, React Native) are often empty for a fresh connection. Views an app
hides from accessibility and content drawn without views are never in it.

## Decision

- **luzarix-ui** (`rom/packages/luzarix-ui`, `/product/framework/luzarix-ui.jar`): a Java server in the
  guest that keeps one UiAutomation connection (flag: the user's accessibility services stay on) and
  answers on the abstract socket `@luzarix-ui` with the XML of `uiautomator dump` (same nodes and
  attributes, so the engine's readers stay). Started on the first request by `luzarix-agentd`
  (`app_process`, own session), it leaves after a minute without requests, so apps do not see an
  accessibility client while nothing automates the device. A generation counter (window / content /
  scroll / text events) answers `since` requests "unchanged".
- Modes: the active window; `windows` — every window (system bars, dialogs, keyboard, popups); `all` —
  every window plus the **view layer**: WindowManager's own view hierarchies of the visible windows
  (`cmd window dump-visible-window-views`, `ViewDebug` encoded dump, decoded in the guest); Views drawn
  but missing from accessibility are added as nodes with `source="views"` (class, id, bounds, clickable /
  enabled / focusable — Android leaves texts out of this dump).
- Clients: the agent operation `ui.tree` (vsock, no ADB needed — ADR 0003) behind lvmp **1.2**
  `agent.ui.tree` (`UiTreeParams`: `windows`, `all`, `since`, `idle_ms` ≤ 5000; `UiTree`: `generation`,
  `changed`, `ms`, `xml`); and `luzarix-agentd ui dump [--windows|--all] [--since N]` for adb shell. The
  engine prefers it on devices that have it (`android_device.py`, Go `adb.go`), `uiautomator` otherwise.
- SELinux (product policy): apps may call back into the server's domain over binder (as they do to
  uiautomator in `shell`); `shell` may run the agent binary and reach the server's socket.
- Pixels (canvas, games, Flutter without semantics) stay for OCR on the host frame (with the own video
  path of stage A4).

## Consequences

- crosvm patch 0008: the Windows vsock device dropped guest packets when a connection's queue (256
  packets) was full; a large agent answer written in many small pieces broke the session. The queue is
  now bounded by the guest's credit (bytes), not by packets; the agent writes each message at once.
- `luzrt` and the engine negotiate 1.2 / 1.1 / 1.0.

## Evidence

`tests/spikes/a6-ui/ui_modes_check.py` on image `luz14` (Settings with the volume panel open):
`uiautomator dump` 2243 ms, 52 nodes of one package; `agent.ui.tree` active 16–28 ms (46 nodes: the same
visible ones — uiautomator's six extra are off-screen with negative heights or under the taskbar window);
`windows` 171 ms, 96 nodes of 3 packages; `all` 102–241 ms, 114 nodes, 18 of them view-only; adb shell
client 90–126 ms. The decoder of the view dump: `tests/tools/view-dump/view_dump.py`.
