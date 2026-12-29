# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Downloads of ``lea/1`` 1.8 (``docs/api.md``, "Downloads"): the catalog, the runtime and image packs.

A pull belongs to the connection that asked for it: it ends when that connection ends. Keep the client open while a
pull runs, and stop one with ``pull_cancel`` (from any thread or connection).
"""

from __future__ import annotations

from typing import Any, Callable, Dict, Optional

Progress = Callable[[Dict[str, Any]], None]


class Downloads:
    """Mixed into ``Client``. Progress needs ``"pull.progress"`` among the events of ``connect``."""

    def catalog_list(self, refresh: bool = False) -> Dict[str, Any]:
        """The newest release's catalog (``source``, ``release``, ``channel``, ``items``)."""
        return self.call("catalog.list", {"refresh": True} if refresh else {})

    def runtime_list(self) -> Dict[str, Any]:
        """Installed runtime packs (``runtimes``) and the one devices start with (``in_use``)."""
        return self.call("runtime.list")

    def runtime_pull(self, version: Optional[str] = None, on_progress: Optional[Progress] = None) -> Dict[str, Any]:
        """Downloads and installs the runtime pack; returns once installed (``RuntimeInfo``)."""
        params = {"version": version} if version else {}
        return self._pull("runtime.pull", params, lambda event: event.get("kind") == "runtime", on_progress)

    def image_pull(self, image: str, version: Optional[str] = None,
                   on_progress: Optional[Progress] = None) -> Dict[str, Any]:
        """Downloads and installs a catalog image; returns once installed (``ImageInfo``)."""
        params = {"image": image, "version": version} if version else {"image": image}
        return self._pull("images.pull", params,
                          lambda event: str(event.get("item", "")).startswith(f"{image}@"), on_progress)

    def pull_cancel(self, item: str) -> None:
        """Ends the running pull of ``item`` (``<id>@<version>``, as ``pull.progress`` names it)."""
        self.call("pull.cancel", {"item": item})

    def _pull(self, method: str, params: Dict[str, Any], mine: Callable[[Dict[str, Any]], bool],
              on_progress: Optional[Progress]) -> Dict[str, Any]:
        def listen(name: str, event: Dict[str, Any]) -> None:
            if name == "pull.progress" and mine(event):
                on_progress(event)

        if on_progress is not None:
            self._listeners.append(listen)
        try:
            return self.call(method, params, timeout=None)
        finally:
            if on_progress is not None:
                self._listeners.remove(listen)
