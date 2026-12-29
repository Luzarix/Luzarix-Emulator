# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Several checks on one booted device: one boot on a mobile network instead of one per check.

    python tests/spikes/a5-signals/shared_run.py IMAGE_DIR OUT_DIR [CHECK ...]

A CHECK is a script of `tests/spikes` without `.py` (all of CHECKS without one); each report goes to
OUT_DIR/CHECK.json as the script itself would print it. `network_modes_check` runs its mode `mobile` only: the other
modes need their own boots.
"""

import importlib
import json
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
for folder in ("a3-image", "a4-net", "a5-signals"):
    sys.path.append(str(HERE.parent / folder))
from spike_device import SpikeDevice  # noqa: E402

CHECKS = ["agent_check", "net_check", "network_modes_check", "telephony_check", "gnss_check", "battery_check",
          "motion_check", "ear_check"]
NETWORK = {"mode": "mobile", "mobile": {"country": "RU", "rat": "4g"}}


class Shared:
    """The booted device as a check sees it: starting and stopping it belong to the run."""

    def __init__(self, device: SpikeDevice):
        self.device = device

    def __call__(self, *args, **kwargs) -> "Shared":
        return self

    def __getattr__(self, name: str):
        return getattr(self.device, name)

    def start(self) -> "Shared":
        return self

    def stop(self) -> None:
        pass


def run_check(name: str, image_dir: str, shared: Shared):
    module = importlib.import_module(name)
    module.SpikeDevice = shared
    if hasattr(module, "dev_path"):                    # what a check builds stays with this run
        module.dev_path = lambda *parts: Path(tempfile.gettempdir()).joinpath(*parts)
    sys.argv = [name, image_dir]
    if name == "network_modes_check":
        return [module.check(image_dir, "mobile")]
    if name in ("agent_check", "net_check", "gnss_check"):
        return module.main()
    return module.main(image_dir)


def main() -> int:
    image_dir, out = sys.argv[1], Path(sys.argv[2])
    names = sys.argv[3:] or CHECKS
    out.mkdir(parents=True, exist_ok=True)
    device = SpikeDevice(image_dir, adb_port=6660, name="shared", network=NETWORK)
    failed = 0
    try:
        device.start()
        print(f"booted in {device.boot_seconds} s (busy host), device folder {device.dir}", flush=True)
        for name in names:
            started = time.time()
            try:
                report = run_check(name, image_dir, Shared(device))
            except Exception as error:
                report = {"error": f"{type(error).__name__}: {error}"}
            failed += '"error": "' in json.dumps(report)
            (out / f"{name}.json").write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
            print(f"{name} done in {time.time() - started:.0f} s", flush=True)
    finally:
        started = time.time()
        device.stop()
        code = device.process.returncode if device.process else None
        print(f"stop took {time.time() - started:.1f} s, runtime exit {code}", flush=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
