# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "rom" / "pipeline"))
sys.path.insert(0, str(REPO / "tools"))
from devroot import dev_path  # noqa: E402
from luzrom import bootconfig  # noqa: E402

S = dev_path("spike", "cf-16968706", "boot")
params = bootconfig.parse((S / "bootconfig.txt").read_text())
params.update({
    "androidboot.force_normal_boot": "1", "androidboot.slot_suffix": "_a",
    "androidboot.boot_devices": sys.argv[1], "androidboot.fstab_suffix": "cf.f2fs.hctr2",
    "androidboot.verifiedbootstate": "orange", "androidboot.vbmeta.device_state": "unlocked",
    "androidboot.selinux": "permissive", "androidboot.serialno": "LUZSPIKE0001",
    "androidboot.console": "ttyS0", "androidboot.cpuvulkan.version": str((1 << 22) | (3 << 12)),
    "androidboot.hardware.gralloc": "minigbm", "androidboot.hardware.hwcomposer": "ranchu",
    "androidboot.hardware.hwcomposer.display_finder_mode": "drm",
    "androidboot.hardware.hwcomposer.display_framebuffer_format": "rgba",
    "androidboot.hardware.egl": "angle", "androidboot.hardware.vulkan": "pastel",
    "androidboot.opengles.version": "196609",
    "androidboot.lcd_density": "320", "androidboot.vsock_tombstone_port": "6600",
    "androidboot.vendor.apex.com.android.hardware.keymint": "com.android.hardware.keymint.rust_nonsecure",
    "androidboot.vendor.apex.com.android.hardware.gatekeeper": "com.android.hardware.gatekeeper.nonsecure",
    "androidboot.vendor.apex.com.android.hardware.secure_element": "com.android.hardware.secure_element",
    "androidboot.vendor.apex.com.android.hardware.strongbox": "none",
    "androidboot.vendor.apex.com.android.hardware.graphics.composer": "com.android.hardware.graphics.composer.ranchu",
    "androidboot.vendor.apex.com.google.emulated.camera.provider.hal": "com.google.emulated.camera.provider.hal",
    "androidboot.wifi_impl": "virt_wifi", "androidboot.hw_timeout_multiplier": "3",
    "androidboot.setupwizard_mode": "DISABLED", "androidboot.enable_bootanimation": "1",
    "androidboot.ddr_size": "2048MB", "androidboot.hypervisor.vm.supported": "0",
    "androidboot.hypervisor.protected_vm.supported": "0", "androidboot.serialconsole": "1", "androidboot.vsock_lights_port": "6900", "androidboot.vsock_lights_cid": "2",
    "androidboot.openthread_node_id": "1",
})
data = (S / "vendor_ramdisk").read_bytes() + (S / "generic_ramdisk").read_bytes()
(S / "initrd.img").write_bytes(data + bootconfig.trailer(params))
print("boot_devices =", sys.argv[1])
