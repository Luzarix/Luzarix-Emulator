// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! MediaMTX on loopback, and a player that reads a stream back from it (WHEP).

use std::fs::File;
use std::io::Write;
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::media::Codec;
use str0m::change::SdpAnswer;
use str0m::media::{Direction, MediaKind};
use str0m::{Candidate, Rtc};

use super::whip::{Media, datagrams, enable, message, pass};

pub struct MediaMtx {
    program: Child,
    folder: PathBuf,
    address: String,
}

impl Drop for MediaMtx {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl MediaMtx {
    /// The program `LUZ_MEDIAMTX` names, on ports of this computer that are free.
    pub fn start() -> MediaMtx {
        let program = std::env::var("LUZ_MEDIAMTX").expect("LUZ_MEDIAMTX names the program");
        let folder = std::env::temp_dir().join(format!("luz-mediamtx-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the test folder");
        let http = TcpListener::bind("127.0.0.1:0").and_then(|socket| socket.local_addr());
        let media = UdpSocket::bind("127.0.0.1:0").and_then(|socket| socket.local_addr());
        let (http, media) = (http.expect("a port"), media.expect("a port"));
        let settings = format!(
            "logLevel: error\nrtsp: no\nrtmp: no\nhls: no\nsrt: no\nwebrtc: yes\nwebrtcAddress: {http}\n\
             webrtcLocalUDPAddress: {media}\nwebrtcIPsFromInterfaces: no\n\
             webrtcAdditionalHosts: [127.0.0.1]\npaths:\n  all_others:\n"
        );
        let file = folder.join("mediamtx.yml");
        std::fs::write(&file, settings).expect("the settings");
        let mut command = Command::new(program);
        command.arg(&file).current_dir(&folder);
        let log = folder.join("mediamtx.log");
        let output = File::create(&log).expect("the log");
        command.stdout(output).stderr(Stdio::null());
        let mut server = MediaMtx {
            program: command.spawn().expect("MediaMTX starts"),
            folder,
            address: http.to_string(),
        };
        let end = Instant::now() + Duration::from_secs(30);
        while TcpStream::connect(&server.address).is_err() {
            let ended = server.program.try_wait().expect("its state");
            if ended.is_some() || Instant::now() > end {
                let said = std::fs::read_to_string(&log).unwrap_or_default();
                panic!("MediaMTX does not answer ({ended:?}): {said}");
            }
            thread::sleep(Duration::from_millis(50));
        }
        server
    }

    pub fn url(&self, what: &str) -> String {
        format!("http://{}/device/{what}", self.address)
    }

    /// Plays the stream, once the server knows it: a busy one takes a while after the first pictures.
    pub fn play(&self) -> Receiver<Media> {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("a port");
        let address = socket.local_addr().expect("a port");
        let config = enable(Rtc::builder(), &Codec::ALL);
        let mut rtc = config.enable_opus(true, false).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(address, "udp").expect("a candidate"));
        let mut change = rtc.sdp_api();
        for kind in [MediaKind::Video, MediaKind::Audio] {
            change.add_media(kind, Direction::RecvOnly, None, None, None);
        }
        let (offer, pending) = change.apply().expect("an offer");
        let (offer, end) = (
            offer.to_sdp_string(),
            Instant::now() + Duration::from_secs(20),
        );
        let (mut status, mut answer) = self.post(&offer);
        while status.contains("404") && Instant::now() < end {
            thread::sleep(Duration::from_millis(200));
            (status, answer) = self.post(&offer);
        }
        assert!(status.contains("201"), "{status}: {answer}");
        let answer = SdpAnswer::from_sdp_string(&answer).expect("an answer");
        rtc.sdp_api()
            .accept_answer(pending, answer)
            .expect("agrees");
        let (sends, media) = channel();
        let arrives = datagrams(&socket);
        thread::spawn(move || while pass(&mut rtc, &socket, &arrives, &sends).is_some() {});
        media
    }

    fn post(&self, body: &str) -> (String, String) {
        let mut stream = TcpStream::connect(&self.address).expect("connects");
        let (host, length) = (&self.address, body.len());
        let request = format!(
            "POST /device/whep HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/sdp\r\n\
             Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
        );
        stream.write_all(request.as_bytes()).expect("the offer");
        message(&stream)
    }
}
