// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device costs a computer (ADR 0046): every number of `host.check` `limits`, with its date and how it was
//! measured. A number marked "careful value" was not measured for this purpose and waits for the final test phase.

/// Kept for Windows and the user's programs. Careful value (2026-12-24, not measured).
pub const HOST_RESERVE_MIB: u64 = 3072;

/// What a device takes of the host's memory beyond its guest memory. 2026-12-23, working set of all crosvm processes of a
/// 4 GiB device with Android (`tests/spikes/release/block_check.py`, ADR 0034): 3621–4108 MiB after the boot,
/// up to 4515 MiB with 600 MiB more written; rounded up.
pub const DEVICE_OVERHEAD_MIB: u64 = 512;

/// Processor time of a device in use, thousandths of a processor, guest and host together, when the GPU renders.
/// 2026-12-16, `gpu_check.py --mode gpu`, Settings scroll on an i5-9400F: 0.25 + 0.31 (`docs/performance.md`).
pub const BUSY_ON_GPU_MILLIS: u64 = 600;

/// The same when the processor draws. 2026-12-16, `gpu_check.py --mode guest-cpu`: up to 0.74 + 0.67.
pub const BUSY_ON_PROCESSOR_MILLIS: u64 = 1400;

/// Processors left for Windows and the user's programs. Careful value.
pub const HOST_PROCESSORS_MILLIS: u64 = 1000;

/// Video memory of one device. 2026-12-16, `vram_check.py --devices 4`, adapter delta: 124–220 MB; rounded up.
pub const DEVICE_VIDEO_MIB: u64 = 250;

/// Video memory left for the desktop and other programs. Careful value.
pub const HOST_VIDEO_MIB: u64 = 1024;

/// Disk space a device grows into (its system disk and what Android keeps). Careful value: not measured.
pub const DEVICE_DISK_MIB: u64 = 8192;

/// A computer with fewer processors gives a new device fewer than its profile's (ADR 0046).
pub const SMALL_PROCESSORS: u32 = 8;
/// A computer with less memory gives a new device less than its profile's (ADR 0046).
pub const SMALL_MEMORY_MIB: u64 = 12 * 1024;
/// The memory of a device on such a computer. Careful value: Android 17 runs with it (`minimal`).
pub const SMALL_DEVICE_MIB: u32 = 2048;
/// The least processors a device is given.
pub const SMALL_DEVICE_CPUS: u32 = 2;
