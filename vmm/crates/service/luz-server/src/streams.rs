// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `stream.*` (lea/1 1.6, `latency` 1.7, `sound` and `codec` 1.9; ADR 0023, 0043, 0048): the streams of the service, each owned by the connection that started it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::access::Rights;
use luz_api::types::devices::DeviceState;
use luz_api::types::stream::{
    EndReason, StartParams, StreamInfo, StreamLatency, StreamList, StreamSource, StreamState,
    StreamTarget,
};
use luz_library::ids::{now_ms, random_device_id};
use luz_stream::{End, Options, Stream, Update};

use crate::hub::Hub;
use crate::methods::Context;
use crate::remote::Place;
use crate::service::{Failure, fail};
use crate::{stream_codec, stream_sound};

const FPS: u8 = 30;
const BITRATE_KBPS: u32 = 4000;
/// Streams of one client whose token is below `manage`: each has a thread and an encoder of this computer.
const MAX_LIMITED: usize = 32;

struct Entry {
    info: StreamInfo,
    client: u64,
    stream: Option<Stream>,
    /// Why it was asked to stop: `stopped` or `client_gone`.
    stopping: Option<EndReason>,
}

#[derive(Default)]
pub struct Streams {
    items: Arc<Mutex<HashMap<String, Entry>>>,
}

impl Streams {
    /// `stream.start`: the device must be running; the stream connects in its own thread.
    pub fn start(&self, ctx: &Context, params: StartParams) -> Result<StreamInfo, Failure> {
        // First, so that a refusal says nothing about the device.
        let place = place(ctx, &params.url)?;
        let record = ctx.resolve(&params.device.0)?;
        if ctx.service.info(&record).state != DeviceState::Running {
            return Err(fail(ErrorKind::VmState, "the device is not running"));
        }
        let only = place.address()?;
        let (fps, bitrate_kbps) = (
            params.fps.unwrap_or(FPS),
            params.bitrate_kbps.unwrap_or(BITRATE_KBPS),
        );
        let codec = stream_codec::named(ctx, &record.id, params.codec)?;
        let sound = stream_sound::endpoint(ctx, &record.id, params.sound)?;
        let id = random_device_id().map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        let info = StreamInfo {
            id: id.clone(),
            device: record.id.clone(),
            url: params.url.clone(),
            state: StreamState::Connecting,
            fps,
            bitrate_kbps,
            sound: sound.is_some(),
            sound_error: None,
            source: None,
            codec: None,
            encoder: None,
            hardware: None,
            frames: 0,
            started_at_ms: now_ms(),
            reason: None,
            error: None,
            latency: None,
        };
        let entry = Entry {
            info: info.clone(),
            client: ctx.client_id,
            stream: None,
            stopping: None,
        };
        self.keep(ctx, id.clone(), entry)?;
        ctx.service.hub.broadcast(Event::StreamState(info.clone()));
        let options = Options {
            ring: luz_stream::ring(&record.id),
            url: params.url,
            token: params.token,
            only,
            codec,
            fps: u32::from(fps),
            bitrate: bitrate_kbps * 1000,
            sound,
        };
        let (items, hub) = (self.items.clone(), ctx.service.hub.clone());
        let stream = Stream::start(options, move |update| changed(&items, &hub, &id, update));
        self.attach(&info.id, stream);
        Ok(info)
    }

    /// Keeps the handle of the stream `id`, which runs now.
    fn attach(&self, id: &str, stream: Stream) {
        if let Ok(mut items) = self.items.lock()
            && let Some(entry) = items.get_mut(id)
        {
            if entry.stopping.is_some() {
                stream.stop(); // stopped before its handle was kept
            }
            entry.stream = Some(stream);
        }
    }

    fn keep(&self, ctx: &Context, id: String, entry: Entry) -> Result<(), Failure> {
        let Ok(mut items) = self.items.lock() else {
            return Err(fail(ErrorKind::InternalError, "streams"));
        };
        let own = items.values().filter(|e| e.client == ctx.client_id);
        if ctx.limited().is_some() && own.count() >= MAX_LIMITED {
            let message = format!("at most {MAX_LIMITED} streams of one client: stop one first");
            return Err(fail(ErrorKind::Resource, message));
        }
        items.insert(id, entry);
        Ok(())
    }

    /// `stream.stop`; a token below `manage` stops the streams of its own connection.
    pub fn stop(&self, ctx: &Context, params: &StreamTarget) -> Result<(), Failure> {
        let mut items = self
            .items
            .lock()
            .map_err(|_| fail(ErrorKind::InternalError, "streams"))?;
        let found = items.get_mut(&params.stream);
        let found = found.filter(|entry| ctx.sees(&entry.info.device));
        let entry = found.ok_or_else(|| {
            fail(
                ErrorKind::NotFound,
                format!("no stream `{}`", params.stream),
            )
        })?;
        if let Some(remote) = ctx.limited()
            && entry.client != ctx.client_id
        {
            let what = "stopping the stream of another client";
            return Err(remote.needs(Rights::Manage, what, "stream.stop"));
        }
        ask_to_stop(entry, EndReason::Stopped);
        Ok(())
    }

    /// `stream.list`.
    pub fn list(&self, ctx: &Context) -> StreamList {
        let seen = |entry: &&Entry| ctx.sees(&entry.info.device);
        let streams = self
            .items
            .lock()
            .map(|items| items.values().filter(seen).map(current).collect())
            .unwrap_or_default();
        StreamList { streams }
    }

    /// The connection `client` closed: its streams end.
    pub fn client_gone(&self, client: u64) {
        if let Ok(mut items) = self.items.lock() {
            for entry in items.values_mut().filter(|entry| entry.client == client) {
                ask_to_stop(entry, EndReason::ClientGone);
            }
        }
    }
}

/// Where the client may send a screen with this `url`.
fn place(ctx: &Context, url: &str) -> Result<Place, Failure> {
    ctx.limited().map_or(Ok(Place::Anywhere), |remote| {
        remote.stream_place(url, &ctx.service.network.stream_hosts())
    })
}

fn ask_to_stop(entry: &mut Entry, reason: EndReason) {
    entry.stopping.get_or_insert(reason);
    if let Some(stream) = &entry.stream {
        stream.stop();
    }
}

fn current(entry: &Entry) -> StreamInfo {
    let mut info = entry.info.clone();
    if let Some(stream) = &entry.stream {
        info.frames = stream.frames();
        info.latency = stream
            .latency()
            .map(|(p50_us, p95_us, frames)| StreamLatency {
                p50_us,
                p95_us,
                frames,
            });
    }
    info
}

/// A step of a stream: its info changes, a new state (or the loss of its sound) goes out as `stream.state`, an ended stream is forgotten.
fn changed(items: &Mutex<HashMap<String, Entry>>, hub: &Hub, id: &str, update: Update) {
    let Ok(mut all) = items.lock() else {
        return;
    };
    let Some(entry) = all.get_mut(id) else {
        return;
    };
    match update {
        Update::Source {
            textures,
            codec,
            encoder,
            hardware,
        } => {
            entry.info.source = Some(if textures {
                StreamSource::Textures
            } else {
                StreamSource::Pixels
            });
            entry.info.codec = Some(stream_codec::typed(codec));
            entry.info.encoder = Some(encoder);
            entry.info.hardware = Some(hardware);
            return;
        }
        Update::Live => entry.info.state = StreamState::Live,
        Update::NoSound { reason } => {
            (entry.info.sound, entry.info.sound_error) = (false, Some(reason));
        }
        Update::Ended { end, error } => {
            entry.info.state = StreamState::Ended;
            entry.info.reason = Some(match end {
                End::Stopped => entry.stopping.unwrap_or(EndReason::Stopped),
                End::DeviceStopped => EndReason::DeviceStopped,
                End::Server => EndReason::Server,
                End::Error => EndReason::Error,
            });
            entry.info.error = error;
        }
    }
    let info = current(entry);
    if info.state == StreamState::Ended {
        all.remove(id);
    }
    drop(all);
    hub.broadcast(Event::StreamState(info));
}
