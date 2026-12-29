// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Assembles a device for direct boot: the GPT OS disk once, the initrd with bootconfig on
//! every start, the kernel command line.
//!
//! Boot properties are the Cuttlefish set for software graphics found in the A1 spike
//! (`docs/cuttlefish-host-services.md`), with the vendor APEX choices that need no host `secure_env`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use crate::bootconfig;
use crate::disk;
use crate::spec::{DeviceSpec, Graphics};
use crate::wallpaper;

const VULKAN_1_3: u32 = (1 << 22) | (3 << 12);
pub const LIGHTS_PORT: u32 = 6900;
pub const TOMBSTONE_PORT: u32 = 6600;
/// Marker in a cloned device's folder until its first boot completes.
pub const IDENTITY_RESET: &str = "identity-reset";
pub const OS_DISK: &str = "os_disk.img";
pub const INITRD: &str = "initrd.img";

const BOOT_PROPERTIES: &[(&str, &str)] = &[
    ("androidboot.force_normal_boot", "1"),
    ("androidboot.slot_suffix", "_a"),
    ("androidboot.boot_devices", "pci0000:00/0000:00:01.0"),
    ("androidboot.modem_simulator_ports", "9600"),
    ("androidboot.fstab_suffix", "cf.f2fs.hctr2"),
    ("androidboot.verifiedbootstate", "orange"),
    ("androidboot.vbmeta.device_state", "unlocked"),
    ("androidboot.console", "ttyS0"),
    ("androidboot.serialconsole", "1"),
    ("androidboot.hardware.gralloc", "minigbm"),
    ("androidboot.hardware.hwcomposer", "ranchu"),
    ("androidboot.hardware.hwcomposer.display_finder_mode", "drm"),
    (
        "androidboot.hardware.hwcomposer.display_framebuffer_format",
        "rgba",
    ),
    ("androidboot.hardware.egl", "angle"),
    ("androidboot.hardware.vulkan", "pastel"),
    ("androidboot.opengles.version", "196609"),
    (
        "androidboot.vendor.apex.com.android.hardware.keymint",
        "com.android.hardware.keymint.rust_nonsecure",
    ),
    (
        "androidboot.vendor.apex.com.android.hardware.gatekeeper",
        "com.android.hardware.gatekeeper.nonsecure",
    ),
    (
        "androidboot.vendor.apex.com.android.hardware.secure_element",
        "com.android.hardware.secure_element",
    ),
    (
        "androidboot.vendor.apex.com.android.hardware.strongbox",
        "none",
    ),
    (
        "androidboot.vendor.apex.com.android.hardware.graphics.composer",
        "com.android.hardware.graphics.composer.ranchu",
    ),
    (
        "androidboot.vendor.apex.com.google.emulated.camera.provider.hal",
        "com.google.emulated.camera.provider.hal",
    ),
    ("androidboot.wifi_impl", "virt_wifi"),
    ("androidboot.hw_timeout_multiplier", "3"),
    ("androidboot.setupwizard_mode", "DISABLED"),
    ("androidboot.enable_bootanimation", "1"),
    ("androidboot.hypervisor.vm.supported", "0"),
    ("androidboot.hypervisor.protected_vm.supported", "0"),
    ("androidboot.vsock_lights_cid", "2"),
    ("androidboot.openthread_node_id", "1"),
];

/// Graphics rendered on the host: the guest's ANGLE runs on the gfxstream Vulkan driver `ranchu` over virtio-gpu
/// (Cuttlefish `gfxstream_guest_angle`); SwiftShader of the guest is off.
const GFXSTREAM_PROPERTIES: &[(&str, &str)] = &[
    ("androidboot.cpuvulkan.version", "0"),
    ("androidboot.hardware.vulkan", "ranchu"),
    ("androidboot.hardware.gltransport", "virtio-gpu-asg"),
    (
        "androidboot.hardware.angle_feature_overrides_enabled",
        "mapUnspecifiedColorSpaceToPassThrough",
    ),
];

/// SwiftShader of the host has no geometry or tessellation shaders: ANGLE must not expose GLES 3.2.
const HOST_CPU_PROPERTIES: &[(&str, &str)] = &[(
    "androidboot.hardware.angle_feature_overrides_disabled",
    "exposeES32ForTesting",
)];

fn put(params: &mut BTreeMap<String, String>, values: &[(&str, &str)]) {
    for (key, value) in values {
        params.insert((*key).into(), (*value).into());
    }
}

/// The device's OS disk; built on the first start (userdata and metadata start empty).
pub fn os_disk(spec: &DeviceSpec) -> io::Result<PathBuf> {
    let target = spec.file(OS_DISK);
    if !target.exists() {
        let building = spec.file("os_disk.img.part");
        disk::build_os_disk(
            &spec.image_dir.join("img"),
            &building,
            spec.userdata_mib,
            &spec.uuid,
        )
        .inspect_err(|_| {
            let _ = fs::remove_file(&building);
        })?;
        fs::rename(&building, &target)?;
    }
    Ok(target)
}

/// The bootconfig of one start.
pub fn boot_properties(spec: &DeviceSpec) -> io::Result<BTreeMap<String, String>> {
    let mut params = bootconfig::parse(&fs::read_to_string(spec.image_dir.join("bootconfig.txt"))?);
    put(&mut params, BOOT_PROPERTIES);
    params.insert(
        "androidboot.cpuvulkan.version".into(),
        VULKAN_1_3.to_string(),
    );
    params.insert(
        "androidboot.vsock_lights_port".into(),
        LIGHTS_PORT.to_string(),
    );
    params.insert(
        "androidboot.vsock_tombstone_port".into(),
        TOMBSTONE_PORT.to_string(),
    );
    if spec.graphics.on_host() {
        put(&mut params, GFXSTREAM_PROPERTIES);
    }
    if spec.graphics == Graphics::HostCpu {
        put(&mut params, HOST_CPU_PROPERTIES);
    }
    let serial: String = spec.uuid.replace('-', "").chars().take(12).collect();
    params.insert(
        "androidboot.serialno".into(),
        format!("LUZ{}", serial.to_uppercase()),
    );
    params.insert("androidboot.lcd_density".into(), spec.dpi.to_string());
    params.insert(
        "androidboot.ddr_size".into(),
        format!("{}MB", spec.memory_mib),
    );
    if spec.file(IDENTITY_RESET).exists() {
        // A clone's first boot: the image drops Android's per-app IDs before system_server starts
        // (luzarix-board.rc), so the clone gets its own (the source's userdata came with the disk).
        params.insert("androidboot.luzarix.identity_reset".into(), "1".into());
    }
    let wallpaper = wallpaper::boot_property(
        &spec.device_dir,
        &spec.image_dir,
        spec.width,
        spec.height,
        &spec.wallpaper,
    );
    params.extend(wallpaper);
    params.extend(switches(spec));
    params.extend(spec.extra_boot.clone());
    if !spec.root {
        // After the user's own properties: the switch holds whatever they say (ADR 0030, luzarix-root.rc).
        params.insert("androidboot.luzarix.root".into(), "off".into());
    }
    Ok(params)
}

/// What this device switches on in software its image has.
fn switches(spec: &DeviceSpec) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    // Framework overlays of the image enabled for this device (rom/packages/luzarix-overlays, ADR 0007).
    if !spec.lock_screen {
        params.insert("androidboot.luzarix.lockscreen".into(), "none".into());
    }
    if spec.keep_screen_on {
        params.insert("androidboot.luzarix.screen".into(), "kept_on".into());
    }
    // The image keeps the others off the device (luzarix-apps.rc, ADR 0051).
    if !spec.apps.is_empty() {
        params.insert("androidboot.luzarix.apps".into(), spec.apps.join(","));
    }
    // The device's layers, attached read-only after the OS disk; the image mounts them (ADR 0012).
    if !spec.layers.is_empty() {
        params.insert(
            "androidboot.luzarix.layers".into(),
            spec.layers.len().to_string(),
        );
    }
    if spec.video_decoding {
        // Without it the image's codec service offers nothing and asks nobody (ADR 0041).
        params.insert("androidboot.luzarix.video".into(), "on".into());
    }
    params
}

/// vendor ramdisk + generic ramdisk + bootconfig trailer, rewritten on every start.
pub fn initrd(spec: &DeviceSpec) -> io::Result<PathBuf> {
    let target = spec.file(INITRD);
    let mut data = fs::read(spec.image_dir.join("vendor_ramdisk"))?;
    data.extend(fs::read(spec.image_dir.join("generic_ramdisk"))?);
    data.extend(bootconfig::trailer(&boot_properties(spec)?));
    fs::write(&target, data)?;
    Ok(target)
}

/// Words of an image's command line that a device does without. With `audit=1` the kernel adds the whole system call to
/// every denial SELinux reports, a third of what a boot writes to the console, and every system call takes longer; the
/// denials are reported without it.
const LEFT_OUT: &[&str] = &["audit=1"];

/// How long the sound driver waits for an answer, instead of 1 s. A computer whose disk is busy can keep the sound device
/// longer than that. The driver then takes the stream for stopped and frees its buffers, though the device may still write
/// a recording into them. Seen once: three such timeouts in a device that had just woken, and its kernel ended at the
/// moment the recording did. That the buffers were the cause is likely, not proved.
const PATIENT_SOUND: &str = "virtio_snd.msg_timeout_ms=60000";

/// The kernel command line: the image's, then what every device adds and the serial console.
pub fn kernel_cmdline(spec: &DeviceSpec) -> io::Result<String> {
    let base = fs::read_to_string(spec.image_dir.join("cmdline.txt"))?;
    let words = base
        .split_whitespace()
        .filter(|word| !LEFT_OUT.contains(word));
    let words: Vec<&str> = words
        .chain([PATIENT_SOUND, "console=ttyS0", "earlycon=uart8250,io,0x3f8"])
        .collect();
    Ok(words.join(" "))
}
