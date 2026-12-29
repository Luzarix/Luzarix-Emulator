// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `audio.*` (LVMP 1.12, ADR 0036, 0043): the device's volume on this computer, what its apps record, and where other
//! programs hear it.

use std::path::PathBuf;
use std::sync::Arc;

use luz_control::protocol::types::audio::{
    AudioInputParams, AudioListenInfo, AudioOutputParams, AudioSource, AudioStatus,
};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_device::spec::SoundPath;
use luz_sound::{Input, Sound};

use super::super::parts::Parts;
use super::super::{host_files, sound};
use super::invalid;

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_plain("audio.status", move || {
        served(&device).map(|sound| sound::status(sound.status()))
    });
    let device = parts.clone();
    table.add_params("audio.output.set", move |params: AudioOutputParams| {
        set_output(served(&device)?, &params)
    });
    let device = parts.clone();
    table.add_params("audio.input.set", move |params: AudioInputParams| {
        set_input(served(&device)?, params)
    });
    let device = parts.clone();
    table.add_plain("audio.listen", move || {
        served(&device).map(|sound| AudioListenInfo {
            endpoint: sound.endpoint().to_string(),
            rate: luz_sound::RATE,
            channels: luz_sound::CHANNELS,
            block_frames: luz_sound::BLOCK_FRAMES,
        })
    });
}

fn served(parts: &Parts) -> Result<&Sound, ErrorObject> {
    parts.sound.as_ref().ok_or_else(|| {
        let message = match parts.sound_path {
            SoundPath::Off => "the sound of this device is switched off (`devices.sound`)",
            _ => "the runtime pack does not hand the sound over; a newer one does",
        };
        ErrorObject::new(ErrorKind::NotSupported, message)
    })
}

fn set_output(sound: &Sound, params: &AudioOutputParams) -> Result<AudioStatus, ErrorObject> {
    let mut volume = sound.status().volume;
    if let Some(percent) = params.volume {
        if percent > 100 {
            return Err(invalid("volume: 0 to 100"));
        }
        volume.percent = percent;
    }
    volume.muted = params.muted.unwrap_or(volume.muted);
    sound.set_volume(volume);
    Ok(sound::status(sound.status()))
}

fn set_input(sound: &Sound, params: AudioInputParams) -> Result<AudioStatus, ErrorObject> {
    let input = match (params.source, params.path) {
        (AudioSource::File, None) => return Err(invalid("path: missing")),
        (AudioSource::File, Some(path)) => {
            // Refuses what is not a file of a disk before anything opens it.
            host_files::open(&path)?;
            Input::File {
                path: PathBuf::from(path),
                repeat: params.repeat,
            }
        }
        (_, Some(_)) => return Err(invalid("path: with the source `file` only")),
        (_, None) if params.repeat => {
            return Err(invalid("repeat: with the source `file` only"));
        }
        (AudioSource::Silence, None) => Input::Silence,
        (AudioSource::Microphone, None) => Input::Microphone,
    };
    sound
        .set_input(input)
        .map_err(|error| invalid(format!("path: {error}")))?;
    Ok(sound::status(sound.status()))
}
