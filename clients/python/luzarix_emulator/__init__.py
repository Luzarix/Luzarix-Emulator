# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Python client of the Luzarix Emulator service API ``lea/1`` (``docs/api.md``).

    from luzarix_emulator import Client
    client = Client.connect("my-tool/1.0", events=["device.state"])
    device = client.call("devices.create", {"name": "Phone", "config": {
        "luz_config": "1.1", "profile": "testing", "image": {"id": "android-17-x86_64-luz"}}})
    client.call("devices.start", {"device": "Phone"})

Results and event payloads are the shapes of ``docs/api.schema.json`` as plain dictionaries.
"""

from luzarix_emulator.client import API_VERSION, ApiError, Client, endpoint

__all__ = ["API_VERSION", "ApiError", "Client", "endpoint"]
