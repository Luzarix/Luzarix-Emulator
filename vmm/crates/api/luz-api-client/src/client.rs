// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A `lea/1` client: connects to the user's `luzd` (starting it when it does not run), opens the session and
//! hands out answers and events.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::protocol::API_VERSIONS;
use luz_api::transport::{START_WAIT_MS, pipe_name};
use luz_platform::pipe::{self, PipeStream};
use serde_json::{Value, json};

use crate::rpc::{Connection, RpcError};

const CALL_TIMEOUT: Duration = Duration::from_secs(120);
/// Name and payload of an event; `None` when the connection has ended.
type Event = Option<(String, Value)>;
/// How often a watched call looks whether its answer is there.
const EVENT_POLL: Duration = Duration::from_millis(100);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// A service that runs is there at once; one that is busy accepts within this time.
const RUNNING_TIMEOUT: Duration = Duration::from_millis(500);

pub struct Client {
    connection: Connection,
    /// Locked, so that several threads can share the client: `call` never waits for another call.
    events: Mutex<Receiver<Event>>,
    /// Result of `session.hello`.
    pub hello: Value,
}

impl Client {
    /// Connects to this user's service as `client` (`name/version`), starting `luzd` when it does not run,
    /// and listens to `events`.
    pub fn connect(client: &str, events: &[&str]) -> Result<Client, RpcError> {
        let endpoint = endpoint_of_this_user()?;
        match Client::connect_to(&endpoint, client, events, CONNECT_TIMEOUT) {
            Err(error) if error.kind == "transport" => {
                start_service()?;
                Client::connect_to(
                    &endpoint,
                    client,
                    events,
                    Duration::from_millis(START_WAIT_MS),
                )
            }
            other => other,
        }
    }

    /// Connects to the service at `endpoint`, or to this user's, only when it runs already; `None` when it does not.
    pub fn connect_running(
        endpoint: Option<&str>,
        client: &str,
        events: &[&str],
    ) -> Result<Option<Client>, RpcError> {
        let endpoint = endpoint.map_or_else(endpoint_of_this_user, |given| Ok(given.into()))?;
        match PipeStream::connect(&endpoint, RUNNING_TIMEOUT) {
            Ok(stream) => Client::over(stream, client, events).map(Some),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(RpcError::transport(error.to_string())),
        }
    }

    /// Connects to `endpoint` without starting anything (tests, a service in another folder).
    pub fn connect_to(
        endpoint: &str,
        client: &str,
        events: &[&str],
        timeout: Duration,
    ) -> Result<Client, RpcError> {
        let stream = PipeStream::connect(endpoint, timeout)
            .map_err(|e| RpcError::transport(e.to_string()))?;
        Client::over(stream, client, events)
    }

    fn over(stream: PipeStream, client: &str, events: &[&str]) -> Result<Client, RpcError> {
        let (sender, receiver) = mpsc::channel();
        let handler = Box::new(move |event| {
            let _ = sender.send(event);
        });
        let tag = client.split('/').next().unwrap_or("client");
        let connection = Connection::over(stream, tag, handler)?;
        let params = json!({ "client": client, "versions": API_VERSIONS, "events": events });
        let hello = connection.call("session.hello", Some(params), None, CALL_TIMEOUT)?;
        Ok(Client {
            connection,
            events: Mutex::new(receiver),
            hello,
        })
    }

    /// Calls `method` and waits for its result.
    pub fn call(&self, method: &str, params: Option<Value>) -> Result<Value, RpcError> {
        self.connection.call(method, params, None, CALL_TIMEOUT)
    }

    /// Calls `method` and waits up to `timeout` for its result (`layers.add` builds for a minute or more).
    pub fn call_with_timeout(
        &self,
        method: &str,
        params: Option<Value>,
        timeout: Duration,
    ) -> Result<Value, RpcError> {
        self.connection.call(method, params, None, timeout)
    }

    /// Calls `method`, waits up to `timeout` for its result and hands every event that comes meanwhile to `on_event`
    /// (`images.pull`: its progress).
    pub fn call_watched(
        &self,
        method: &str,
        params: Option<Value>,
        timeout: Duration,
        on_event: &mut dyn FnMut(&str, &Value),
    ) -> Result<Value, RpcError> {
        let connection = &self.connection;
        let events = self.events();
        thread::scope(|scope| {
            let call = scope.spawn(move || connection.call(method, params, None, timeout));
            while !call.is_finished() {
                match events.recv_timeout(EVENT_POLL) {
                    Ok(Some((event, payload))) => on_event(&event, &payload),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    // The connection ended: so does the call.
                    Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            while let Ok(Some((event, payload))) = events.try_recv() {
                on_event(&event, &payload);
            }
            call.join()
                .unwrap_or_else(|_| Err(RpcError::transport("the call ended")))
        })
    }

    /// Calls `method` once for each of `params`, `at_once` calls at a time and up to `timeout` for each, and hands every
    /// result to `on_result` with its place in `params` as soon as it is there.
    pub fn call_each(
        &self,
        method: &str,
        params: &[Value],
        (at_once, timeout): (usize, Duration),
        on_result: &mut dyn FnMut(usize, Result<Value, RpcError>),
    ) {
        let connection = &self.connection;
        let next = AtomicUsize::new(0);
        let (sender, results) = mpsc::channel();
        thread::scope(|scope| {
            for _ in 0..at_once.min(params.len()) {
                let (sender, next) = (sender.clone(), &next);
                scope.spawn(move || {
                    loop {
                        let place = next.fetch_add(1, Ordering::Relaxed);
                        let Some(given) = params.get(place) else {
                            return;
                        };
                        let result = connection.call(method, Some(given.clone()), None, timeout);
                        if sender.send((place, result)).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(sender);
            for (place, result) in results {
                on_result(place, result);
            }
        });
    }

    /// Calls `method` with a `request_id`: a retry with the same id is answered once.
    pub fn call_once(
        &self,
        method: &str,
        params: Option<Value>,
        request_id: &str,
    ) -> Result<Value, RpcError> {
        self.connection
            .call(method, params, Some(request_id), CALL_TIMEOUT)
    }

    /// The next event, waiting up to `timeout`; `None` when none came or the connection ended.
    pub fn next_event(&self, timeout: Duration) -> Option<(String, Value)> {
        self.events().recv_timeout(timeout).ok().flatten()
    }

    /// The events that came; a reader that panicked leaves them as they are.
    fn events(&self) -> MutexGuard<'_, Receiver<Event>> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits up to `timeout` for an event that `matches`; the events before it are dropped.
    pub fn wait_for(
        &self,
        timeout: Duration,
        matches: impl Fn(&str, &Value) -> bool,
    ) -> Option<(String, Value)> {
        let deadline = Instant::now() + timeout;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let event = self.next_event(left)?;
            if matches(&event.0, &event.1) {
                return Some(event);
            }
        }
        None
    }

    pub fn close(&self) {
        self.connection.close();
    }
}

fn endpoint_of_this_user() -> Result<String, RpcError> {
    let sid = pipe::current_user_sid().map_err(|e| RpcError::transport(e.to_string()))?;
    Ok(pipe_name(&sid))
}

/// Starts `luzd`: `LUZD_EXE`, or `luzd` next to this program, or `luzd` on the `PATH`.
fn start_service() -> Result<(), RpcError> {
    let program = std::env::var_os("LUZD_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let beside = std::env::current_exe().ok().and_then(|exe| {
                exe.parent()
                    .map(|dir| dir.join(if cfg!(windows) { "luzd.exe" } else { "luzd" }))
            });
            beside
                .filter(|path| path.is_file())
                .unwrap_or_else(|| PathBuf::from("luzd"))
        });
    // No handle of this process goes along: a pipe of the caller (`luzctl … | cat`) must not live as long as the
    // service.
    luz_platform::process::spawn_detached(&program, &[OsStr::new("--background")])
        .map(|_| ())
        .map_err(|e| RpcError::transport(format!("could not start {}: {e}", program.display())))
}
