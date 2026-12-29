# 0004 — lvmp 1.1: signal models of stage A5

- Status: accepted (owner requests 2026-12-01: own network per device, mobile network with operators; full
  access to carry out the plan)
- Date: 2026-12-01

## Context

`docs/lvmp.md` reserved `sensor.model.*`, `battery.*`, `modem.signal.*`, `modem.network.*` and `net.conditions.*`
for stage A5, to be added in a minor version with an ADR. Stage A5 built them in the interim runtime `luzrt`
(the board's hardware paths: goldfish battery fed by a charge model, sensors from one body pose, the modem simulator
behind the radio HAL, netem / policer queues in the guest) and the engine's `lvb` backend uses them; `luzvm` (A4)
must serve the same.

## Decision

lvmp **1.1** adds, all optional for a board without the hardware (`not_supported`):

| Method | Params | Result |
|---|---|---|
| `sensor.model.set` | `MotionParams`: `model` (`auto`, `table`, `hand`, `walk`, `drive`), `heading_deg?` | `MotionState` |
| `sensor.model.status` | — | `MotionState`: `model`, `active`, `heading_deg`, `gravity`, `steps`, `at_ear` (in a call, phone in the hand), `pinned`, `rate_hz` |
| `battery.set` | `BatteryParams`: `level?`, `plugged?` (`none`, `ac`), `usage?` (`idle`, `active`, `heavy`, `auto` — follows the screen, the default), `auto?`, `temperature_c?` | `BatteryState` |
| `battery.status` | — | `BatteryState`: `level`, `status`, `plugged`, `usage`, `auto`, `temperature_c`, `voltage_mv`, `current_ma`, `full_mah`, `design_mah`, `cycle_count` |
| `modem.signal.set` | `percent` | — |
| `modem.network.set` | `rat` (`2g` … `5g`, capped by the operator) | `rat` in use (`gsm`, `umts`, `lte`, `nr`) |
| `net.status` | — | `mode` (`wifi`, `mobile`, `none`), `ssid?`, `mobile?` (operator, name, country, rat, rats, registered, signal) |
| `net.conditions.set` | `preset?` (`auto`, `gsm`, `edge`, `umts`, `hspa`, `lte`, `nr`, `wifi_poor`, `offline`, `none`), `auto?`, or values `latency_ms`, `jitter_ms`, `loss_pct`, `down_kbps`, `up_kbps`, `offline` | `ConditionsStatus`: `choice`, `auto`, `applied`, `generation` |
| `net.conditions.status` | — | `ConditionsStatus` |

`SensorKind` gains `accelerometer_uncalibrated`, `gyroscope_uncalibrated`, `magnetometer_uncalibrated` (additive).
The interim names `network.status` and `modem.rat.set` of `luzrt` are replaced by `net.status` and
`modem.network.set`. `gnss.route.*` (routes are played by the engine through `gnss.location.set`; the runtime derives
speed and bearing from the moves) and `wifi.*` (access points with levels need the own netstack, A4) stay reserved.

## Consequences

- Types in `vmm/crates/control/luz-control/src/protocol/types/{signals,net}.rs`, `LVMP_VERSION` 1.1,
  `docs/lvmp.schema.json` regenerated; `luzrt` answers `session.hello` with 1.1; `tests/runtime/test_lvmp_1_1_shapes.py`
  validates luzrt's results and the engine's params against the schema.
- A 1.0 client keeps working (minor, additive); the engine needs 1.1 for the A5 actions.

## Evidence

- A real-VM cycle of the engine (a client of LVMP) drives every method on `luz11`.
- The spikes of `tests/spikes/a5-signals/` measure each signal on a running device.
