// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A client over the network for the tests: raw requests, and a WebSocket that calls and waits for events.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::handshake::client::Response;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Error, Message, WebSocket};

const WAIT: Duration = Duration::from_secs(30);

pub const UPGRADE: &str = "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                           Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

pub fn dial(address: SocketAddr) -> TcpStream {
    let socket = TcpStream::connect(address).expect("connects");
    socket.set_read_timeout(Some(WAIT)).expect("timeout");
    socket
}

/// Everything the service answers to `bytes` until it closes the connection.
pub fn answer(address: SocketAddr, bytes: &[u8]) -> String {
    let mut socket = dial(address);
    // The service may close before it read everything.
    let _ = socket.write_all(bytes);
    let mut text = Vec::new();
    let _ = socket.read_to_end(&mut text);
    String::from_utf8_lossy(&text).into_owned()
}

/// The status of the answer to a WebSocket request with `headers`.
pub fn refused(address: SocketAddr, path: &str, headers: &str) -> String {
    let request = format!("GET {path} HTTP/1.1\r\n{UPGRADE}{headers}\r\n");
    let text = answer(address, request.as_bytes());
    assert!(text.contains("Connection: close"), "{text}");
    text.split(' ').nth(1).unwrap_or_default().into()
}

pub struct Ws<S> {
    pub socket: WebSocket<S>,
    pub response: Response,
    next_id: u64,
}

/// Opens a WebSocket over `stream` with `headers`.
pub fn upgrade<S: Read + Write>(
    stream: S,
    address: SocketAddr,
    headers: &[(&'static str, String)],
) -> Result<Ws<S>, String> {
    let mut request = format!("ws://{address}/lea/1")
        .into_client_request()
        .expect("request");
    for (name, value) in headers {
        let value = value.parse().expect("header");
        request.headers_mut().insert(*name, value);
    }
    let (socket, response) = tungstenite::client(request, stream).map_err(|e| e.to_string())?;
    Ok(Ws {
        socket,
        response,
        next_id: 1,
    })
}

/// Signs in with `token` in the `Authorization` header, without `session.hello`.
pub fn enter(address: SocketAddr, token: &str) -> Ws<TcpStream> {
    let header = ("authorization", format!("Bearer {token}"));
    upgrade(dial(address), address, &[header]).expect("signs in")
}

/// Signs in and greets as `name`.
pub fn connect(address: SocketAddr, token: &str, name: &str) -> Ws<TcpStream> {
    let mut ws = enter(address, token);
    ws.hello(name);
    ws
}

impl<S: Read + Write> Ws<S> {
    pub fn hello(&mut self, name: &str) -> Value {
        let events = ["device.added", "device.state", "device.removed"];
        let params = json!({ "client": name, "versions": ["1.9"], "events": events });
        self.call("session.hello", Some(params)).expect("hello")
    }

    pub fn send(&mut self, method: &str, params: Option<Value>, request_id: Option<&str>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut request = json!({ "jsonrpc": "2.0", "id": id, "method": method });
        if let Some(params) = params {
            request["params"] = params;
        }
        if let Some(request_id) = request_id {
            request["request_id"] = json!(request_id);
        }
        let message = Message::text(request.to_string());
        self.socket.send(message).expect("sends");
        id
    }

    /// The result of a call, or its `error`.
    pub fn call(&mut self, method: &str, params: Option<Value>) -> Result<Value, Value> {
        self.call_as(method, params, None)
    }

    pub fn call_as(
        &mut self,
        method: &str,
        params: Option<Value>,
        request_id: Option<&str>,
    ) -> Result<Value, Value> {
        let id = self.send(method, params, request_id);
        let answer = self.wait(|message| message["id"] == id);
        match answer.get("error") {
            Some(error) => Err(error.clone()),
            None => Ok(answer["result"].clone()),
        }
    }

    /// The next message that `matches`; the ones before it are dropped.
    pub fn wait(&mut self, matches: impl Fn(&Value) -> bool) -> Value {
        loop {
            if let Message::Text(text) = self.socket.read().expect("a message") {
                let message = serde_json::from_str(&text).expect("JSON");
                if matches(&message) {
                    return message;
                }
            }
        }
    }

    /// Reads until the service ends the connection: the code of its close frame, `None` without one.
    pub fn ended(&mut self) -> Option<CloseCode> {
        loop {
            match self.socket.read() {
                Ok(Message::Close(frame)) => return frame.map(|frame| frame.code),
                Ok(_) => {}
                Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::TimedOut => {
                    panic!("the connection goes on")
                }
                Err(_) => return None,
            }
        }
    }
}
