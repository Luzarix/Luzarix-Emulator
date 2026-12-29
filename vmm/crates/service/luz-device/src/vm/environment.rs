// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What crosvm is told through its environment: the variables of our patches (`host/crosvm/README.md`) and of gfxstream.

use super::{
    ADB_GUEST_PORT, AGENT_GUEST_PORT, CAMERA_GUEST_PORT, EVENTS_GUEST_PORT, TRANSFER_GUEST_PORT,
};
use crate::crash;
use crate::spec::{DeviceSpec, Graphics, SoundPath};

/// The guest's ports several clients of this computer use at once (crosvm patch 0026): a device may have several ADB
/// servers and the freeze probe beside them, and an app is installed while a file is copied (ADR 0032).
const SHARED_PORTS: [u32; 2] = [ADB_GUEST_PORT, TRANSFER_GUEST_PORT];

fn listed<'a>(ports: impl IntoIterator<Item = &'a u32>) -> String {
    let ports: Vec<String> = ports.into_iter().map(u32::to_string).collect();
    ports.join(",")
}

/// Variables crosvm gets on top of the runtime's environment.
pub fn environment(spec: &DeviceSpec) -> Vec<(String, String)> {
    let ports = [
        ADB_GUEST_PORT,
        AGENT_GUEST_PORT,
        TRANSFER_GUEST_PORT,
        EVENTS_GUEST_PORT,
        CAMERA_GUEST_PORT,
    ];
    let ports = ports
        .iter()
        .filter(|&&port| spec.camera || port != CAMERA_GUEST_PORT);
    let mut env = vec![
        ("LUZ_VSOCK_FORWARD_PORTS".into(), listed(ports)),
        ("LUZ_VSOCK_SHARED_PORTS".into(), listed(&SHARED_PORTS)),
        ("LUZ_BATTERY_PIPE".into(), spec.pipe("battery")),
        ("LUZ_FRAME_RING".into(), spec.frame_ring()),
        (
            crash::VARIABLE.into(),
            spec.device_dir.display().to_string(),
        ),
    ];
    if spec.own_network {
        // crosvm patch 0014: frames to luz-net (ADR 0024).
        env.push(("LUZ_NET_PIPE".into(), spec.net_pipe()));
    }
    match spec.sound {
        SoundPath::Crosvm => {}
        SoundPath::Off => env.push(("LUZ_SOUND".into(), "off".into())),
        SoundPath::Runtime => env.push(("LUZ_SOUND".into(), spec.sound_pipe())),
    }
    if spec.graphics == Graphics::HostCpu {
        env.push(("ANDROID_EMU_VK_ICD".into(), "swiftshader".into()));
    }
    if let (Graphics::Gpu, Some(index)) = (spec.graphics, spec.gpu_index) {
        env.push(("ANDROID_EMU_VK_SELECT_GPU".into(), index.to_string()));
    }
    env
}
