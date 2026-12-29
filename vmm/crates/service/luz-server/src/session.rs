// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The session of one client, whatever carries its messages (`docs/api.md`, "Session"): `session.hello`, then calls, each
//! on its own thread, so a slow stop never holds the others.

mod running;

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::thread;

use luz_api::protocol::{
    API_VERSIONS, Call, EVENTS, ErrorKind, Id, JsonRpcVersion, METHODS, Outcome, Request,
    RequestId, Response,
};
use luz_api::types::session::{HelloParams, HelloResult};
use serde_json::Value;

use self::running::Running;
use crate::compat;
use crate::methods::{self, Context, SERVER};
use crate::outbox::Outbox;
use crate::remote::{Remote, Subject};
use crate::service::{Failure, Service, fail};
use crate::with_client;

/// Calls of one network client that run at once.
const MAX_REMOTE_CALLS: usize = 32;

/// One connected client; dropping it ends what belongs to its connection.
pub(crate) struct Peer {
    service: Arc<Service>,
    id: u64,
    out: Outbox,
    client: Option<Session>,
    /// Set for a client over the network (ADR 0031).
    remote: Option<Arc<Remote>>,
    calls: Arc<AtomicUsize>,
}

/// The client's name and its version's minor, after `session.hello`.
#[derive(Clone)]
struct Session {
    name: String,
    minor: u32,
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.service.hub.unregister(self.id);
        self.service.streams.client_gone(self.id);
        self.service.pulls.client_gone(self.id);
        self.service.prepares.client_gone(self.id);
        self.service.builds.client_gone(self.id);
        if let Some(session) = &self.client {
            with_client::client_gone(&self.service, &session.name);
        }
    }
}

impl Peer {
    pub(crate) fn open(service: &Arc<Service>, out: Outbox, remote: Option<Remote>) -> Peer {
        Peer {
            service: service.clone(),
            id: service.hub.register(out.clone(), remote.as_ref()),
            out,
            client: None,
            remote: remote.map(Arc::new),
            calls: Arc::default(),
        }
    }

    /// Whether `session.hello` came and was accepted.
    pub(crate) fn greeted(&self) -> bool {
        self.client.is_some()
    }

    pub(crate) fn too_large(&self) {
        let failure = fail(ErrorKind::InvalidRequest, "the message is too large");
        send(&self.out, None, None, Err(failure));
    }

    /// One message of the client.
    pub(crate) fn handle(&mut self, message: &str) {
        if message.is_empty() {
            return;
        }
        let request = match decode(message, self.client.is_some()) {
            Ok(request) => request,
            Err((id, request_id, failure)) => {
                send(&self.out, id, request_id, Err(failure));
                return;
            }
        };
        if let Call::SessionHello(params) = &request.call {
            let result = self.hello(params);
            let result = result.map(|hello| serde_json::to_value(hello).unwrap_or(Value::Null));
            send(&self.out, Some(request.id), request.request_id, result);
            return;
        }
        let Some(session) = self.client.clone() else {
            return;
        };
        // Before the kept answers are looked at: a refused method gets none of them.
        if let Some(remote) = &self.remote
            && let Err(failure) = remote.check(&request.call)
        {
            send(
                &self.out,
                Some(request.id),
                request.request_id,
                Err(failure),
            );
            return;
        }
        self.run(session, request);
    }

    fn hello(&mut self, params: &HelloParams) -> Result<HelloResult, Failure> {
        // The highest version both speak (`docs/api.md`, "Versioning").
        let Some(version) = API_VERSIONS
            .iter()
            .rev()
            .find(|ours| params.versions.iter().any(|theirs| theirs == *ours))
        else {
            return Err(fail(
                ErrorKind::Incompatible,
                format!("this service speaks lea/1 {}", API_VERSIONS.join(", ")),
            ));
        };
        let name = params.client.split('/').next().unwrap_or_default();
        let minor = compat::minor(version);
        self.service.hub.hello(self.id, name, minor, &params.events);
        self.client = Some(Session {
            name: name.into(),
            minor,
        });
        let mut methods = methods::implemented();
        let mut events: Vec<String> = EVENTS.iter().map(|entry| entry.name.into()).collect();
        if let Some(remote) = &self.remote {
            methods.retain(|method| remote.has_method(method));
            events.retain(|event| remote.has_event(event));
        }
        let rights = self.remote.as_ref().map(|remote| remote.grant.rights);
        Ok(HelloResult {
            version: (*version).into(),
            server: SERVER.into(),
            client: name.into(),
            methods,
            events,
            // A session before 1.9 does not know the member.
            rights: rights.filter(|_| minor >= 9),
        })
    }

    /// Runs a call on its own thread; a repeated `request_id` gets the stored answer.
    fn run(&self, session: Session, request: Request) {
        let request_id = request.request_id.clone();
        // What the answer is kept under, here and in the device: a network client meets only its own token's answers.
        let kept_as = request_id.as_ref().map(|id| match &self.remote {
            Some(remote) => remote.request_id(&id.0, &request.call),
            None => id.0.clone(),
        });
        let method = request.call.name();
        if let Some(stored) = kept_as.as_ref().and_then(|id| self.service.cache.get(id)) {
            let outcome = older(stored, method, session.minor);
            write_outcome(&self.out, Some(request.id), request_id, outcome);
            return;
        }
        let limit = self.remote.as_ref().map(|_| MAX_REMOTE_CALLS);
        let Some(running) = Running::begin(&self.calls, limit) else {
            let failure = fail(ErrorKind::Busy, "too many calls of this client run");
            send(&self.out, Some(request.id), request_id, Err(failure));
            return;
        };
        let (service, out, client_id) = (self.service.clone(), self.out.clone(), self.id);
        let (remote, subject) = (self.remote.clone(), Subject::of(&request.call));
        thread::spawn(move || {
            let _running = running;
            let ctx = Context {
                service: &service,
                client: &session.name,
                client_id,
                request_id: kept_as.as_deref(),
                remote: remote.as_deref(),
            };
            let mut outcome = match methods::dispatch(&ctx, request.call) {
                Ok(result) => Outcome::Result(result),
                Err(error) => Outcome::Error(error),
            };
            // Before it is kept, so that a retry gets no more than the call did.
            if let Some(remote) = &remote {
                outcome = remote.shown(&subject, outcome);
            }
            // The answer of `access.add` is a secret: it is given once and kept nowhere.
            if let Some(id) = &kept_as
                && !method.starts_with("access.")
            {
                service.cache.put(id, &outcome);
            }
            let outcome = older(outcome, method, session.minor);
            write_outcome(&out, Some(request.id), request_id, outcome);
        });
    }
}

/// A failed decoding: what of the request could be read, and why it is refused.
type Refusal = (Option<Id>, Option<RequestId>, Failure);

/// One message as a request; `greeted` tells whether `session.hello` already came.
fn decode(message: &str, greeted: bool) -> Result<Request, Refusal> {
    let value = serde_json::from_str::<Value>(message)
        .map_err(|_| (None, None, fail(ErrorKind::ParseError, "not valid JSON")))?;
    let id = serde_json::from_value::<Id>(value["id"].clone()).ok();
    let request_id = value["request_id"]
        .as_str()
        .map(|text| RequestId(text.into()));
    let method = value["method"].as_str().unwrap_or_default().to_string();
    if id.is_none() || method.is_empty() {
        let failure = fail(ErrorKind::InvalidRequest, "not a request");
        return Err((id, request_id, failure));
    }
    if !greeted && method != "session.hello" {
        let failure = fail(
            ErrorKind::InvalidRequest,
            "the first request is session.hello",
        );
        return Err((id, request_id, failure));
    }
    if !METHODS.iter().any(|entry| entry.name == method) {
        let failure = fail(ErrorKind::MethodNotFound, format!("no method `{method}`"));
        return Err((id, request_id, failure));
    }
    serde_json::from_value::<Request>(value).map_err(|error| {
        let failure = fail(
            ErrorKind::InvalidParams,
            "the params do not match the method",
        )
        .with_detail(error.to_string());
        (id, request_id, failure)
    })
}

/// The outcome as a session of `minor` knows it (`compat`).
fn older(outcome: Outcome, method: &str, minor: u32) -> Outcome {
    match outcome {
        Outcome::Result(mut result) => {
            compat::answer(method, minor, &mut result);
            Outcome::Result(result)
        }
        error => error,
    }
}

fn send(
    out: &Outbox,
    id: Option<Id>,
    request_id: Option<RequestId>,
    result: Result<Value, Failure>,
) {
    let outcome = match result {
        Ok(value) => Outcome::Result(value),
        Err(error) => Outcome::Error(error),
    };
    write_outcome(out, id, request_id, outcome);
}

fn write_outcome(out: &Outbox, id: Option<Id>, request_id: Option<RequestId>, outcome: Outcome) {
    let response = Response {
        jsonrpc: JsonRpcVersion::Spec20,
        id,
        request_id,
        outcome,
    };
    let mut text = serde_json::to_string(&response).unwrap_or_default();
    text.push('\n');
    out.line(text);
}
