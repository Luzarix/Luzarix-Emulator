# @luzarix/emulator — TypeScript client of the Luzarix Emulator

A client of `luzd`, the per-user service of the Luzarix Emulator, over its local API `lea/1`
([`docs/api.md`](../../docs/api.md)). Node 20 or later, ES modules, no runtime dependencies. Not published to npm:
build it here and install the folder. Node needs one dependency, `ws`; the browser entry needs none.

```sh
npm ci --ignore-scripts
npm run build
```

## Create a device and boot it

```ts
import { Client } from "@luzarix/emulator";

const client = await Client.connect({ client: "my-tool/1.0", events: ["device.state"] });
await client.call("devices.create", { name: "Phone", config: {
  luz_config: "1.1", profile: "testing", image: { id: "android-17-x86_64-luz" } } });
const running = client.waitFor("device.state", (change) => change.state === "running", 300_000);
await client.call("devices.start", { device: "Phone" });
await running;
client.close();
```

## Control a running device

`deviceCall` is one LVMP method ([`docs/lvmp.md`](../../docs/lvmp.md)); its params and result are those of
`docs/lvmp.schema.json`.

```ts
import { ApiError, Client } from "@luzarix/emulator";

const client = await Client.connect({ client: "my-tool/1.0" });
try {
  await client.deviceCall("Phone", "input.key", { key: "KEY_HOMEPAGE", action: "press" });
  await client.call("devices.stop", { device: "Phone" });
} catch (error) {
  if (!(error instanceof ApiError)) throw error;
  console.error(error.kind, error.message, error.detail);
}
client.close();
```

## Download what a first run needs

```ts
import { Client } from "@luzarix/emulator";

const client = await Client.connect({ client: "my-tool/1.0", events: ["pull.progress"] });
const onProgress = (p: { item: string; stage: string; percent: number }) => console.log(p.item, p.stage, p.percent);
await client.runtimePull(undefined, { onProgress });
await client.imagePull("android-17-x86_64-luz", undefined, { onProgress });
client.close();
```

## From another computer

Access from other computers is off until it is switched on: in the Manager (Settings), or as `docs/api.md`,
"Network access", says. There you also get a token and the certificate's SHA-256.

```ts
import { Client } from "@luzarix/emulator";

const client = await Client.connectNetwork({ client: "my-tool/1.0", address: "192.168.1.20:7440",
  token: process.env["LUZARIX_TOKEN"]!, certificate: { sha256: "9f86d081…" } });
console.log((await client.call("devices.list")).devices);
client.close();
```

The same client, events and errors as over the pipe, without what the service keeps for its own computer
(`access.*` and more). What the token allows is in `client.rights` (`view`, `control`, `manage`; `undefined` over the
pipe) and `client.may(method)`; anything else fails with the kind `not_permitted`, and a token for some devices gets
`not_found` for the others.

- `address`: `host:port` (TLS) or `wss://…`; `ws://…` only for a loopback address.
- `certificate`: `{ sha256 }` or `{ file }` / `{ pem }` trusts exactly this certificate (a file or PEM also needs
  the name `luzarix-emulator` in it, as the service's own has). It is checked before the token leaves this computer.
  Without it the usual authorities decide. There is no way to switch the check off.
- Further `ApiError` kinds: `unauthorized` (token), `forbidden` (page or host name), `untrusted` (certificate).
  A connection that is lost, a removed token or a changed network setting ends pending calls with `transport`;
  connect again.

In a web page import `@luzarix/emulator/browser`: the same `Client.connectNetwork` without `certificate`, on the
browser's own `WebSocket`. The page's origin must be in the allowed web pages, and the browser must trust the
certificate. A browser does not say why a connection failed.

## Behaviour

- `Client.connect` connects to the user's named pipe (Windows) or socket (macOS), `LUZD_ENDPOINT` or the `endpoint`
  option for another service. When nothing answers it starts `luzd` — the `luzd` option, else `LUZD_EXE`, else `luzd`
  on the `PATH` — detached and outside of this program's process tree, and waits up to 10 s; `start: false` turns that off. Call `close()` when done: an open
  connection keeps Node running.
- `call(method, params, { requestId, timeoutMs })` is typed by the method. A call times out after 120 s;
  `runtime.pull`, `images.pull` and `images.prepare` have no timeout. A `requestId` makes a retry answered once.
- A failure is an `ApiError`: `kind` (`not_found`, `conflict`, `force_required`, `vm_state`, …, or `transport` /
  `timeout`), `message`, `code`, `retryable`, `data`, `detail`. A service without a common version fails with
  `incompatible`.
- Events listed in `connect` arrive through `on`, `onEvent` and `waitFor`. Register before the call that causes
  them; the `onEvent` option of `connect` misses none.
- A pull belongs to its connection and ends with it; `pullCancel(item)` ends it earlier.
- `Transport` is the interface a connection runs on; `Client.open(transport, options)` takes another one.

## Development

`src/generated/` comes from `docs/api.schema.json`: run `npm run generate` after the schema changes (a test fails
while the types are stale). `npm test` builds and runs Node's test runner against a scripted service; no `luzd` is
needed, except for the TLS tests of the network: `LUZD_EXE=<a built luzd>` (they use their own data folder and pipe).
