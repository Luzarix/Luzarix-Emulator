// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A WHIP server on loopback that keeps what it gets: HTTP by hand, WebRTC by the library the stream uses too.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::media::Codec;
use str0m::change::SdpOffer;
use str0m::format;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcConfig};

/// What the server does with the sound in an offer.
#[derive(Clone, Copy, PartialEq)]
pub enum Sound {
    Takes,
    /// Answers with a track that is switched off.
    Refuses,
    /// Answers the whole offer with an error.
    FailsAt,
}

/// A picture or 20 ms of sound as it arrived.
pub struct Media {
    pub sound: bool,
    /// Microseconds of its track.
    pub time_us: u64,
    pub data: Vec<u8>,
}

pub struct Server {
    pub url: String,
    /// Every request: its method and its body.
    pub requests: Receiver<(String, String)>,
    pub media: Receiver<Media>,
}

/// A server that takes H.264 alone.
pub fn serve(sound: Sound) -> Server {
    serve_codecs(sound, &[Codec::H264])
}

/// A server that takes `codecs`; none: it refuses the picture.
pub fn serve_codecs(sound: Sound, codecs: &'static [Codec]) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!(
        "http://{}/test/whip",
        listener.local_addr().expect("a port")
    );
    let ((told, requests), (sends, media)) = (channel(), channel());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("a client");
            let (first, body) = message(&stream);
            let method = first.split(' ').next().unwrap_or_default().to_string();
            let answer = match method.as_str() {
                "POST" => answer(sound, codecs, &body, &sends),
                _ => "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            };
            if told.send((method, body)).is_err() {
                return;
            }
            stream.write_all(answer.as_bytes()).expect("the answer");
        }
    });
    Server {
        url,
        requests,
        media,
    }
}

/// The first line and the body of a request or an answer.
pub fn message(stream: &TcpStream) -> (String, String) {
    let mut reader = BufReader::new(stream);
    let (mut first, mut length) = (String::new(), 0);
    reader.read_line(&mut first).expect("a message");
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).expect("a header");
        let line = line.trim().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().expect("a length");
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).expect("the body");
    (first, String::from_utf8(body).expect("text"))
}

/// Takes `codecs`, in this order.
pub fn enable(config: RtcConfig, codecs: &[Codec]) -> RtcConfig {
    let config = config.clear_codecs();
    codecs.iter().fold(config, |config, codec| match codec {
        Codec::H264 => config.enable_h264(true),
        Codec::Hevc => config.enable_h265(true),
        Codec::Av1 => config.enable_av1(true),
    })
}

fn answer(sound: Sound, codecs: &[Codec], offer: &str, media: &Sender<Media>) -> String {
    if sound == Sound::FailsAt && offer.contains("m=audio") {
        let body = "one track, please";
        let length = body.len();
        return format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
        );
    }
    let socket = UdpSocket::bind("127.0.0.1:0").expect("a port");
    let address = socket.local_addr().expect("a port");
    let mut rtc = enable(Rtc::builder(), codecs)
        .enable_opus(sound == Sound::Takes, false)
        .build(Instant::now());
    rtc.add_local_candidate(Candidate::host(address, "udp").expect("a candidate"));
    let offer = SdpOffer::from_sdp_string(offer).expect("an offer");
    let answer = rtc.sdp_api().accept_offer(offer).expect("an answer");
    let (arrives, media) = (datagrams(&socket), media.clone());
    thread::spawn(move || while pass(&mut rtc, &socket, &arrives, &media).is_some() {});
    let body = answer.to_sdp_string();
    format!(
        "HTTP/1.1 201 Created\r\nLocation: /test/whip/1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// What arrives at `socket`, and from where. Read without a time limit: on Windows a receive that runs out of time can lose
/// the datagram that comes at that moment, and after the last picture nothing follows that would show the gap.
pub fn datagrams(socket: &UdpSocket) -> Receiver<(Vec<u8>, SocketAddr)> {
    let socket = socket.try_clone().expect("a second handle");
    let (sends, arrives) = channel();
    thread::spawn(move || {
        let mut buffer = [0; 2_000];
        loop {
            // An error is about a datagram sent before, to a port that is closed by now.
            if let Ok((n, source)) = socket.recv_from(&mut buffer)
                && sends.send((buffer[..n].to_vec(), source)).is_err()
            {
                return;
            }
        }
    });
    arrives
}

/// One turn of the session; `None` once it is over.
pub fn pass(
    rtc: &mut Rtc,
    socket: &UdpSocket,
    arrives: &Receiver<(Vec<u8>, SocketAddr)>,
    media: &Sender<Media>,
) -> Option<()> {
    let until = loop {
        match rtc.poll_output().ok()? {
            Output::Timeout(until) => break until,
            Output::Transmit(t) => {
                let _ = socket.send_to(&t.contents, t.destination);
            }
            Output::Event(Event::MediaData(data)) => {
                let time = data.time;
                let ticks = u128::from(time.numer()) * 1_000_000;
                let got = Media {
                    sound: data.params.spec().codec == format::Codec::Opus,
                    time_us: (ticks / u128::from(time.denom())) as u64,
                    data: data.data.to_vec(),
                };
                media.send(got).ok()?;
            }
            Output::Event(_) => {}
        }
    };
    let wait = until.saturating_duration_since(Instant::now());
    let wait = wait.clamp(Duration::from_millis(1), Duration::from_millis(100));
    let arrived = arrives.recv_timeout(wait);
    let input = match &arrived {
        Ok((datagram, source)) => Input::Receive(
            Instant::now(),
            Receive {
                proto: Protocol::Udp,
                source: *source,
                destination: socket.local_addr().ok()?,
                contents: datagram.as_slice().try_into().ok()?,
            },
        ),
        Err(_) => Input::Timeout(Instant::now()),
    };
    rtc.handle_input(input).ok()
}
