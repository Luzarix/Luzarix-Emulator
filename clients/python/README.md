# luzarix_emulator — Python client of the Luzarix Emulator

A client of `luzd`, the per-user service of the Luzarix Emulator, over its local API `lea/1`
([`docs/api.md`](../../docs/api.md)). No dependencies beyond the standard library on this computer (Windows for now, named pipes); over the network any
system, with the package `websockets`.

```python
from luzarix_emulator import ApiError, Client

client = Client.connect("my-tool/1.0", events=["device.state"])
client.call("devices.create", {"name": "Phone", "config": {
    "luz_config": "1.1", "profile": "testing", "image": {"id": "android-17-x86_64-luz"}}})
client.call("devices.start", {"device": "Phone"})
while (event := client.next_event(timeout=300)) and event[1].get("state") != "running":
    pass
client.call("device.call", {"device": "Phone", "method": "input.key",
                            "params": {"key": "KEY_HOMEPAGE", "action": "press"}})
client.call("devices.stop", {"device": "Phone"})
```

- `Client.connect(client, events, luzd=None, start=True)` — connects as `name/version`; when the service does not
  answer it starts `luzd` (the given path, else `LUZD_EXE`, else `luzd` on the `PATH`) without passing it any
  handle of the caller and outside of its process tree. `LUZD_ENDPOINT` points the client at another service.
- `call(method, params=None, request_id=None, timeout=…)` — the result as plain dictionaries (the shapes of
  `docs/api.schema.json`); a failure raises `ApiError` with `kind` (`not_found`, `conflict`, `force_required`,
  `vm_state`, …, or `transport` / `timeout`), `message` and `detail`. A `request_id` makes a retry answered once.
  Without `timeout` a call waits two minutes, one that copies a disk or boots an image twenty; `None` waits on.
- `next_event(timeout)` — the events listed in `connect`, as `(name, payload)`.
- Downloads (lea/1 1.8): `catalog_list(refresh)`, `runtime_list()`, `runtime_pull(version, on_progress)`,
  `image_pull(image, version, on_progress)`, `pull_cancel(item)`. A pull returns once the pack is installed and ends
  with its connection; `on_progress` gets each `pull.progress` payload, so list `"pull.progress"` in `connect`:

  ```python
  client = Client.connect("my-tool/1.0", events=["pull.progress"])
  client.runtime_pull(on_progress=lambda p: print(p["item"], p["stage"], p["percent"]))
  ```

Calls may come from any thread; one thread per connection does the I/O. Tests:
`tests/clients/test_python_client.py` (needs `LUZD_EXE`),
`tests/clients/test_python_downloads.py` (a scripted service, no `luzd`) and
`tests/clients/test_python_network.py` (`websockets`; TLS also `LUZD_EXE`).

## From another computer

Access is off until switched on (the Manager's Settings, or `docs/api.md`, "Network access"), which also gives the
token and the certificate's SHA-256. Install `python -m pip install "websockets>=13"`.

```python
client = Client.connect_network("my-tool/1.0", "192.168.1.20:7440", token,
                                certificate_sha256="9f86d081…")
print(client.call("devices.list")["devices"])
```

- `address`: `host:port` (TLS) or `wss://…`; `ws://…` only for a loopback address.
- `certificate_sha256` or `certificate_file` trusts exactly this certificate (a file also needs the name
  `luzarix-emulator` in it) and checks it before the token leaves this computer. With neither, the usual
  authorities. There is no way to switch the check off.
- What the token allows: `client.rights` (`view`, `control`, `manage`; `None` over the pipe) and `client.may(method)`.
  Anything else raises `ApiError` with the kind `not_permitted`; a token for some devices gets `not_found` for the others.
- Further `ApiError` kinds: `unauthorized`, `forbidden`, `untrusted`. A lost connection, a removed token or a changed
  network setting ends pending calls with `transport`; connect again.
