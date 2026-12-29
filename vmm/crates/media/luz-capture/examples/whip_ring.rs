// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Streams a running device's screen to a WHIP server (transport spike S2): frame ring → H.264 encoder → WebRTC
//! (`str0m`, sans-IO) over one loopback UDP socket.
//!
//!     cargo run --release -p luz-capture --example whip_ring -- RING WHIP_URL SECONDS [FPS] [BITRATE]
//!
//! WHIP_URL: e.g. `http://127.0.0.1:8889/emulator/whip` of a local MediaMTX.

use std::process::ExitCode;

#[cfg(windows)]
mod spike {
    use std::net::UdpSocket;
    use std::time::{Duration, Instant};

    use luz_frames::{FrameMeta, FrameReader};
    use luz_platform::media::encoder::{Encoder, Settings, Which};
    use luz_platform::media::{Codec, rgbx_to_nv12};
    use str0m::change::SdpAnswer;
    use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
    use str0m::net::{Protocol, Receive};
    use str0m::{Candidate, Event, Input, Output, Rtc};

    /// Offers a send-only H.264 track to the WHIP endpoint; returns the session and the resource URL.
    fn connect(url: &str, socket: &UdpSocket) -> Result<(Rtc, Mid, Option<String>), String> {
        let mut rtc = Rtc::builder()
            .clear_codecs()
            .enable_h264(true)
            .build(Instant::now());
        let local = socket.local_addr().map_err(|e| e.to_string())?;
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut change = rtc.sdp_api();
        let mid = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        let (offer, pending) = change.apply().ok_or("no offer")?;
        let mut response = ureq::post(url)
            .header("Content-Type", "application/sdp")
            .send(offer.to_sdp_string())
            .map_err(|e| format!("WHIP POST: {e}"))?;
        let location = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let answer = SdpAnswer::from_sdp_string(&body).map_err(|e| format!("answer: {e}"))?;
        rtc.sdp_api()
            .accept_answer(pending, answer)
            .map_err(|e| format!("accept: {e}"))?;
        Ok((rtc, mid, location))
    }

    /// Sends what the session has to send; returns when it next wants to be called, and whether it connected.
    fn drive(
        rtc: &mut Rtc,
        socket: &UdpSocket,
        connected: &mut bool,
        key: &mut bool,
    ) -> Result<Instant, String> {
        loop {
            match rtc.poll_output().map_err(|e| e.to_string())? {
                Output::Transmit(t) => {
                    socket
                        .send_to(&t.contents, t.destination)
                        .map_err(|e| e.to_string())?;
                }
                Output::Timeout(at) => return Ok(at),
                Output::Event(Event::Connected) => *connected = true,
                Output::Event(Event::KeyframeRequest(_)) => *key = true,
                Output::Event(_) => {}
            }
        }
    }

    fn receive(rtc: &mut Rtc, socket: &UdpSocket, until: Instant) -> Result<(), String> {
        let wait = until
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        socket
            .set_read_timeout(Some(wait))
            .map_err(|e| e.to_string())?;
        let mut buffer = vec![0u8; 2000];
        let input = match socket.recv_from(&mut buffer) {
            Ok((n, source)) => {
                let contents = buffer[..n].try_into().map_err(|_| "unreadable datagram")?;
                let destination = socket.local_addr().map_err(|e| e.to_string())?;
                Input::Receive(
                    Instant::now(),
                    Receive {
                        proto: Protocol::Udp,
                        source,
                        destination,
                        contents,
                    },
                )
            }
            Err(_) => Input::Timeout(Instant::now()),
        };
        rtc.handle_input(input).map_err(|e| e.to_string())
    }

    fn first_frame(reader: &FrameReader) -> FrameMeta {
        loop {
            if let Some(meta) = reader.newest() {
                return meta;
            }
            reader.wait(0, Duration::from_millis(100));
        }
    }

    /// Encodes one frame and writes its access units to the track; returns the bytes sent.
    fn send_frame(
        rtc: &mut Rtc,
        mid: Mid,
        encoder: &mut Encoder,
        pixels: &[u8],
        meta: &FrameMeta,
        time: MediaTime,
        key_frame: bool,
    ) -> Result<usize, String> {
        let nv12 = rgbx_to_nv12(
            pixels,
            meta.width as usize,
            meta.height as usize,
            meta.stride as usize,
        );
        let mut bytes = 0;
        for unit in encoder.encode(&nv12, meta.time_us, key_frame)? {
            bytes += unit.data.len();
            let writer = rtc.writer(mid).ok_or("no writer")?;
            let pt = writer
                .payload_params()
                .find(|p| p.spec().codec == str0m::format::Codec::H264)
                .ok_or("no H.264")?
                .pt();
            writer
                .write(pt, Instant::now(), time, unit.data)
                .map_err(|e| e.to_string())?;
        }
        Ok(bytes)
    }

    /// Ends the session at the server.
    fn end(url: &str, resource: String) {
        let base = url.split("/whip").next().unwrap_or(url);
        let _ = ureq::delete(if resource.starts_with("http") {
            resource
        } else {
            format!("{base}{resource}")
        })
        .call();
    }

    pub fn run(args: &[String]) -> Result<String, String> {
        let [ring, url, seconds, rest @ ..] = args else {
            return Err("usage: whip_ring RING WHIP_URL SECONDS [FPS] [BITRATE]".into());
        };
        let seconds: u64 = seconds.parse().map_err(|_| "SECONDS is a number")?;
        let fps: u32 = rest.first().and_then(|v| v.parse().ok()).unwrap_or(30);
        let bitrate: u32 = rest
            .get(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(4_000_000);
        let mut reader = FrameReader::open(ring).map_err(|e| format!("{ring}: {e}"))?;
        reader.subscribe().map_err(|e| e.to_string())?;
        let first = first_frame(&reader);
        let settings = Settings {
            codec: Codec::H264,
            width: first.width,
            height: first.height,
            fps,
            bitrate,
            gop: fps * 2,
        };
        let mut encoder = Encoder::open(&settings, Which::Any, None)?;
        let socket = UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let (mut rtc, mid, location) = connect(url, &socket)?;
        let (mut connected, mut key, mut frames, mut bytes) = (false, true, 0u64, 0usize);
        let (mut pixels, interval, started) =
            (Vec::new(), Duration::from_secs(1) / fps, Instant::now());
        let mut next_frame = started;
        let mut connected_at = None;
        while started.elapsed() < Duration::from_secs(seconds) {
            let wake = drive(&mut rtc, &socket, &mut connected, &mut key)?;
            if connected && connected_at.is_none() {
                connected_at = Some(started.elapsed());
            }
            if connected && Instant::now() >= next_frame {
                next_frame += interval;
                if let Some(meta) = reader
                    .newest()
                    .filter(|m| reader.copy_pixels(m, &mut pixels))
                {
                    let time =
                        MediaTime::new(frames * 90_000 / u64::from(fps), Frequency::NINETY_KHZ);
                    let key_frame = std::mem::take(&mut key);
                    bytes +=
                        send_frame(&mut rtc, mid, &mut encoder, &pixels, &meta, time, key_frame)?;
                    frames += 1;
                }
            }
            receive(&mut rtc, &socket, wake.min(next_frame))?;
        }
        if let Some(resource) = location {
            end(url, resource);
        }
        Ok(format!(
            "WHIP {url} with {}: connected after {:?}, {frames} frames in {seconds} s, {:.0} kbit/s",
            encoder.name,
            connected_at,
            bytes as f64 * 8.0 / seconds as f64 / 1000.0
        ))
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    let result = spike::run(&args);
    #[cfg(not(windows))]
    let result: Result<String, String> = Err(format!("Windows only for now ({} args)", args.len()));
    match result {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
