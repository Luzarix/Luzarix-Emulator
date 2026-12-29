# 0044 — Tokens with fewer rights

Status: accepted (2026-12-23), built (2026-12-24), checked by tests over loopback with a runtime without VMs. lea/1 1.9. Extends ADR 0031.

## Context

Whoever has a token of the network API has every device: reads, starts, changes and deletes them, reads the passwords of
their proxies. A wall display that shows ten screens and a test runner that taps in one device get the same power as the user.

## Decision

- **A token has a level and, if wanted, a list of devices.** `access.add {name, rights?, devices?}`; `access.list` shows both. They are fixed
  for the life of a token: whoever needs others makes another token.

  | `rights` | May |
  |---|---|
  | `view` | See the devices, their states and events, the screen as a stream with its sound (ADR 0043), statistics |
  | `control` | And work in them: input, clipboard, apps' files the agent reads, position, network conditions, start and stop |
  | `manage` | And everything else a remote client may do (ADR 0031): create, change, clone, delete, images, layers, downloads |

  Each level contains the one before it. Absent: `manage`, as tokens were until now, and tokens already kept stay what they are. The Manager and `luzctl` ask, and offer `control` first.
- **One table decides**, the one of ADR 0031. Every method of `lea/1` and every LVMP method in `device.call` gets the level it needs and whether it is about one device;
  what has no row is refused, and a test fails until somebody decides. The check stays before the kept answers are looked at.
- **`devices` names device ids.** For such a token no other device exists: it is missing in lists, its events are not sent, and naming it answers `not_found`, as an id that never was.
  Methods that are not about one device are refused with `not_permitted`, except those that say what the service is (`session.hello`, `service.info`, `host.check`) and the filtered lists.
  A token with `devices` cannot be `manage`: creating and deleting is about all of them.
- **`session.hello` lists what this token may call**, so a client can hide the rest. Its answer names the level.
- **No secrets below `manage`.** User name and password of a proxy are left out of a device's configuration, `service.info` and `runtime.list` answer without the folders of this computer.
- **`force`** (working on a device another client started) needs `manage`. Below `manage` it is not a client's name that decides who
  started a device, because a client can say any name, but its token: `devices.stop` and `devices.kill` end what this token
  started since the service runs. `vm.kill` and `vm.shutdown` in `device.call` would go around that and need `manage`.
- `stream.start` belongs to `view`, because a viewer without the picture is none. It still makes the service connect to an address the client names, so for `view` and `control` the address must be
  one of `network.stream_hosts` in `settings.json` (host names or addresses, compared whole) or the client's own address. `manage` may name any, as before.
  The service reads the host once, looks a name up once, takes of its addresses the first one the server answers on (never an IPv6 link-local one while there are others), and gives the stream that address as the only one it may talk to:
  otherwise a redirect, a name that changes its address, the resource the media server names or a candidate in its
  answer would lead it elsewhere. Of a stream's address such a client reads the scheme, host and port only: the path often is the
  media server's secret.
- Refusals name the level that is needed, never whether a device exists.
- **What was not obvious in the table**: reading images, layers, profiles, operators and runtime packs is `view` (a client shows a
  device with them), the catalog is `manage` (it goes to the network and serves downloads only); `host.check` with `refresh`
  is `manage` (it runs a virtual machine); the UI tree and the clipboard, also the event that it changed, are `control`; the
  proxy, root, boot properties, the power mode and the volume on this computer are settings of the user, so `manage`; progress
  events of imports, layers and downloads are `manage`, an import's names a folder.
- **A kept answer is cut before it is kept**, and the id it is kept under holds the method: an id used for another method
  would hand out what that method does not cut.
- A level or a list the service does not understand (`tokens.json` of a later version, a mistake by hand) lets nobody in with that token.
  The other tokens work, and the entry stays as it is.

## Consequences

- Somebody who has a `view` token still sees everything on the screens, also passwords that are typed, and hears what the devices play. The level protects the devices, not what they show. The microphone is never part of a stream.
- The pipe of this computer has no levels: whoever reaches it is the user.
- The limits and the late answer to a wrong token stay as they are. A client below `manage` has at most 32 streams.
- After a restart of the service a device that a `control` token started can be stopped with `manage` or on the computer only.
- A client behind a tunnel or a proxy on this computer has the address `127.0.0.1`, so `stream.start` lets it reach programs that
  listen on this computer. The service cannot tell such a client from one that runs here.
- A media server that answers from another address than its own is not reached by a token below `manage`.
