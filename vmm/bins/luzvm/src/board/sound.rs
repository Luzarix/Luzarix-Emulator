// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device's sound on this computer (ADR 0036): the service crosvm plays into, and its state in the words of LVMP.

use std::sync::Arc;

use luz_agent::Log;
use luz_control::protocol::Event;
use luz_control::protocol::types::audio::{AudioSource, AudioStatus};
use luz_device::spec::{DeviceSpec, SoundPath};
use luz_sound::{Input, Sound, Status};

use super::DeviceSlot;

/// The sound service of a device whose sound comes to this runtime.
pub fn open(spec: &DeviceSpec, log: &Log, slot: &DeviceSlot) -> Result<Option<Sound>, String> {
    if spec.sound != SoundPath::Runtime {
        return Ok(None);
    }
    let slot = slot.clone();
    let changed = Arc::new(move |now: Status| {
        if let Some(device) = slot.get() {
            device.notifier.notify(Event::AudioChanged(status(now)));
        }
    });
    let (pipe, folder) = (spec.sound_pipe(), &spec.device_dir);
    Sound::serve(&pipe, &spec.name, folder, log.clone(), changed)
        .map(Some)
        .map_err(|error| format!("sound pipe: {error}"))
}

/// A client over the network hears this too: of a file it gets the name, not the path.
pub fn status(now: Status) -> AudioStatus {
    let (input, input_file) = match now.input {
        Input::Silence => (AudioSource::Silence, None),
        Input::Microphone => (AudioSource::Microphone, None),
        Input::File { path, .. } => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (AudioSource::File, Some(name.into_owned()))
        }
    };
    AudioStatus {
        playing: now.playing,
        recording: now.recording,
        volume: now.volume.percent,
        muted: now.volume.muted,
        input,
        input_file,
    }
}
