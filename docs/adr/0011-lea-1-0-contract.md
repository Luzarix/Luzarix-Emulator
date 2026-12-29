# 0011 — lea/1 1.0: the service API contract; luz-config 1.1

- Status: accepted
- Date: 2026-12-03

## Context

ADR 0010 decided one per-user service, `luzd`, with a local API `lea/1` that every program uses, and named its
groups. Before any service code the contract has to be fixed (API first): what a device is to every client, who
may change whose device, how events reach clients, and which device settings the manager and the engine keep that
`luz-config` 1.0 cannot express (network, wallpaper, a screen that never goes dark).

## Decision

- **Contract** `docs/api.md` + `docs/api.schema.json`, generated from the new crate `luz-api` (group `api`). The
  method and event tables use the same catalog macro as LVMP, now exported by `luz-control` as `wire_catalog!`.
- **Envelope** as LVMP, but `request_id` is optional: a public API should not demand it; with it, retries are
  answered once and the id reaches LVMP and the logs.
- **Errors**: every LVMP kind with its LVMP code (so `device.call` passes LVMP errors through unchanged), plus
  `conflict` (-32009: taken name, image in use) and `force_required` (-32010: another client's device).
- **A device** = UUID + name unique ignoring case + labels + creator (the client's name from `session.hello`) +
  a `luz-config` document + state + an ADB port kept for its life (one service range, 7100–7299). Selectors take an
  id or a name.
- **Ownership**: update, delete, stop and kill of another client's device need `force`; start, clone, read and
  `device.call` do not. Events carry `by`, so the creator learns who did it.
- **Events** beyond ADR 0010's three: `device.added` and `device.updated` (clients follow events instead of
  polling), `device.event` (LVMP events of a device the connection subscribed to with `device.subscribe`, so a
  client needs no second connection), `image.added`, `image.removed`, `image.import_progress`.
- **Transport**: Windows pipe `\\.\pipe\luzarix-emulator-<user SID>` with an access list for that user only and
  remote clients rejected; macOS socket `luzd.sock` in the user's data folder, mode `0600`; the client starts the
  service when the endpoint is missing; the service exits after a quiet period.
- **luz-config 1.1** (adds optional members): `network` (`wifi` / `mobile` with country, operator, generation and
  SIM number / `none`, each with an optional upstream proxy URL), `wallpaper` (a variant the image offers),
  `display.keep_on` (ADR 0007, 0008).
- **Code rules**: groups `api` (rank 7) and `service` (rank 8) between `control` and `bins`; `bins` becomes 9,
  `harness` 10.

## Consequences

- WU-API-02 builds `luzd` against this contract; the manager's `manager.json` and the engine's records map onto
  `DeviceInfo` (the engine keeps only its own fields).
- `luzrt`'s device spec is written by the service from `luz-config` (network, wallpaper, screen kept on).
- Readers of `luz-config` 1.0 reject 1.1 files that use the new members, as `docs/config.md` says.

## Evidence

`cargo test -p luz-api` (schema in sync, wire names, examples decode, round-trip and answer once);
`tests/contracts/test_api_examples.py` (examples against `api.schema.json`, `device.call` against
`lvmp.schema.json`); `cargo test -p luz-config` with the 1.1 example `docs/examples/config-phone-mobile.json`.
