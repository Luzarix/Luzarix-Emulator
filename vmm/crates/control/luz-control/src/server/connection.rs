// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One client of the server: `session.hello` first, then requests answered through the method table and the
//! request-id cache (`docs/lvmp.md`, "Session", "Envelope", "Errors").

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::Instant;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::replies::keeps;
use super::{Shared, VERSIONS, lock};
use crate::protocol::types::session::{HelloParams, HelloResult};
use crate::protocol::{
    Call, ErrorKind, ErrorObject, Id, JsonRpcVersion, MAX_MESSAGE_BYTES, Outcome, Request,
    RequestId, Response, decode_request,
};

/// A connected client; dropping it removes the client from the server.
pub struct Connection {
    shared: Arc<Shared>,
    client: u64,
    greeted: AtomicBool,
    outbox: SyncSender<String>,
}

/// The envelope members read before `session.hello`, to refuse anything else with the request's ids.
#[derive(Deserialize)]
struct Peek {
    id: Option<Id>,
    request_id: Option<RequestId>,
    method: Option<String>,
}

/// The params of a request that was decoded before.
#[derive(Deserialize)]
struct Params {
    #[serde(default)]
    params: Option<Value>,
}

impl Connection {
    pub(crate) fn new(shared: Arc<Shared>, client: u64, outbox: SyncSender<String>) -> Connection {
        Connection {
            shared,
            client,
            greeted: AtomicBool::new(false),
            outbox,
        }
    }

    /// Whether `session.hello` succeeded on this connection.
    pub fn greeted(&self) -> bool {
        self.greeted.load(Ordering::Acquire)
    }

    /// The response line (without `\n`) to one incoming line; `None` for a blank line.
    pub fn answer(&self, line: &[u8]) -> Option<String> {
        if line.iter().all(u8::is_ascii_whitespace) {
            return None;
        }
        Some(encode(&self.respond(line)))
    }

    /// The response line to a line longer than the 4 MiB limit.
    pub fn refuse_too_long(&self, bytes: usize) -> String {
        let error = ErrorObject::new(ErrorKind::InvalidRequest, "message too large")
            .with_detail(format!("{bytes} bytes, limit {MAX_MESSAGE_BYTES}"));
        encode(&Response::failure(None, None, error))
    }

    /// Queues `line` for the client, waiting while its outbox is full; `false` when the client is gone.
    pub fn send(&self, mut line: String) -> bool {
        line.push('\n');
        self.shared.owe();
        let sent = self.outbox.send(line).is_ok();
        if !sent {
            self.shared.settle();
        }
        sent
    }

    /// Answers one line and queues the response; `false` when the client is gone.
    pub fn receive(&self, line: &[u8]) -> bool {
        self.shared.owe();
        let alive = match self.answer(line) {
            Some(response) => self.send(response),
            None => true,
        };
        self.shared.settle();
        alive
    }

    fn respond(&self, line: &[u8]) -> Response {
        if !self.greeted()
            && let Some(refusal) = refuse_before_hello(line)
        {
            return refusal;
        }
        let request = match decode_request(line) {
            Ok(request) => request,
            Err(response) => return self.development(&response, line).unwrap_or(*response),
        };
        if let Call::SessionHello(params) = &request.call {
            return self.hello(&request, params);
        }
        let key = request.request_id.0.as_str();
        let kept = lock(&self.shared.replies).get(key, Instant::now());
        let outcome = kept.unwrap_or_else(|| {
            let outcome = self.run(request.call.name(), line);
            if keeps(&outcome) {
                lock(&self.shared.replies).put(key, outcome.clone(), Instant::now());
            }
            outcome
        });
        Response {
            outcome,
            ..Response::success(&request, Value::Null)
        }
    }

    /// The answer of a development method (`dev.*`), which the contract does not name; `None` for anything else.
    fn development(&self, refusal: &Response, line: &[u8]) -> Option<Response> {
        // The envelope was read: only the contract's catalog did not know the method.
        let unknown = matches!(&refusal.outcome, Outcome::Error(error) if error.data.kind == ErrorKind::MethodNotFound);
        let peek = serde_json::from_slice::<Peek>(line)
            .ok()
            .filter(|_| unknown)?;
        let method = peek
            .method
            .filter(|name| self.shared.methods.contains(name))?;
        Some(Response {
            jsonrpc: JsonRpcVersion::Spec20,
            id: peek.id,
            request_id: peek.request_id,
            outcome: self.run(&method, line),
        })
    }

    /// Runs the handler with the params as the client wrote them: the typed call checked them, but its `f32` members
    /// would hand on rounded numbers.
    fn run(&self, name: &str, line: &[u8]) -> Outcome {
        let Some(handler) = self.shared.methods.get(name) else {
            return Outcome::Error(ErrorObject::new(
                ErrorKind::MethodNotFound,
                format!("no method {name}"),
            ));
        };
        let params = serde_json::from_slice::<Params>(line)
            .ok()
            .and_then(|raw| raw.params)
            .unwrap_or_else(|| Value::Object(Map::new()));
        match catch_unwind(AssertUnwindSafe(|| handler(params))) {
            Ok(Ok(result)) => Outcome::Result(result),
            Ok(Err(error)) => Outcome::Error(error),
            Err(panic) => Outcome::Error(
                ErrorObject::new(ErrorKind::InternalError, "internal error")
                    .with_detail(panic_text(panic.as_ref())),
            ),
        }
    }

    fn hello(&self, request: &Request, params: &HelloParams) -> Response {
        let info = &self.shared.info;
        let Some(version) = VERSIONS
            .iter()
            .find(|ours| params.versions.iter().any(|theirs| theirs == *ours))
        else {
            let message = format!("no common LVMP version (server {})", VERSIONS.join(", "));
            let error = ErrorObject::new(ErrorKind::Incompatible, message);
            return Response::failure(
                Some(request.id.clone()),
                Some(request.request_id.clone()),
                error,
            );
        };
        let events: HashSet<String> = params
            .events
            .iter()
            .filter(|name| info.events.contains(name))
            .cloned()
            .collect();
        self.shared.subscribe(self.client, events);
        self.greeted.store(true, Ordering::Release);
        let methods = std::iter::once("session.hello")
            .chain(self.shared.methods.names())
            .map(String::from)
            .collect();
        let result = HelloResult {
            version: (*version).to_string(),
            server: info.server.clone(),
            board: info.board.clone(),
            arch: info.arch,
            methods,
            events: info.events.clone(),
        };
        Response::success(request, serde_json::to_value(result).unwrap_or(Value::Null))
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shared.remove(self.client);
    }
}

/// `invalid_request` for a readable request other than `session.hello` before the handshake; `None` lets the
/// decoding answer (`session.hello`, or a message whose envelope cannot be read).
fn refuse_before_hello(line: &[u8]) -> Option<Response> {
    let peek = serde_json::from_slice::<Peek>(line).ok()?;
    let method = peek.method?;
    if method == "session.hello" {
        return None;
    }
    let error = ErrorObject::new(ErrorKind::InvalidRequest, "session.hello must come first");
    Some(Response::failure(peek.id, peek.request_id, error))
}

fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the handler panicked".into())
}

fn encode(response: &Response) -> String {
    serde_json::to_string(response).unwrap_or_else(|_| {
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"internal error","data":{"kind":"internal_error","retryable":false}}}"#.into()
    })
}
