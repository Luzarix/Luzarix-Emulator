// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The method table of a server: wire name → handler.
//!
//! The server decodes every request against the typed protocol before it reaches a handler, so a handler gets
//! params that already match its method's schema (`null` for a method without params).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::protocol::{ErrorKind, ErrorObject, METHODS};

/// What a handler answers: the method's result as JSON, or an LVMP error.
pub type MethodResult = Result<Value, ErrorObject>;

/// One method: its params as JSON in, the result out. Called from any connection's thread.
pub type Handler = Arc<dyn Fn(Value) -> MethodResult + Send + Sync>;

/// Methods a server implements; `session.hello` is the server's own and never in the table.
#[derive(Clone, Default)]
pub struct MethodTable {
    handlers: BTreeMap<&'static str, Handler>,
}

impl MethodTable {
    /// An empty table.
    pub fn new() -> MethodTable {
        MethodTable::default()
    }

    /// Adds `name` with a handler of raw JSON params. `name` must be an LVMP method other than
    /// `session.hello`; a second handler of the same name replaces the first.
    pub fn add_value(
        &mut self,
        name: &'static str,
        handler: impl Fn(Value) -> MethodResult + Send + Sync + 'static,
    ) -> &mut MethodTable {
        assert!(
            name != "session.hello" && METHODS.iter().any(|entry| entry.name == name),
            "{name} is not an LVMP method a table can serve"
        );
        self.handlers.insert(name, Arc::new(handler));
        self
    }

    /// Adds `name` with a handler of typed params and a typed result.
    pub fn add_params<P, R>(
        &mut self,
        name: &'static str,
        handler: impl Fn(P) -> Result<R, ErrorObject> + Send + Sync + 'static,
    ) -> &mut MethodTable
    where
        P: DeserializeOwned,
        R: Serialize,
    {
        self.add_value(name, move |params| {
            let params = serde_json::from_value::<P>(params).map_err(|error| {
                ErrorObject::new(
                    ErrorKind::InvalidParams,
                    format!("invalid params of {name}"),
                )
                .with_detail(error.to_string())
            })?;
            encode(&handler(params)?)
        })
    }

    /// Adds `name`, a method without params, with a typed result.
    pub fn add_plain<R>(
        &mut self,
        name: &'static str,
        handler: impl Fn() -> Result<R, ErrorObject> + Send + Sync + 'static,
    ) -> &mut MethodTable
    where
        R: Serialize,
    {
        self.add_value(name, move |_| encode(&handler()?))
    }

    /// Adds a development method `dev.*` the contract does not name: a counter for the project's own checks, called
    /// without params, its answers never kept for a repeated request id.
    ///
    /// # Panics
    /// When `name` is not `dev.*`, or the contract has it.
    pub fn add_development<R>(
        &mut self,
        name: &'static str,
        handler: impl Fn() -> Result<R, ErrorObject> + Send + Sync + 'static,
    ) -> &mut MethodTable
    where
        R: Serialize,
    {
        assert!(
            name.starts_with("dev.") && !METHODS.iter().any(|entry| entry.name == name),
            "{name} is not a development method outside the contract"
        );
        self.handlers
            .insert(name, Arc::new(move |_| encode(&handler()?)));
        self
    }

    /// Watches the calls of the methods in the table that `counts` names: `begin` runs when one starts, and what it
    /// returned is dropped when the call ended.
    pub fn watch_calls<G: 'static>(
        &mut self,
        counts: impl Fn(&str) -> bool,
        begin: impl Fn() -> G + Send + Sync + 'static,
    ) {
        let begin = Arc::new(begin);
        for (_, handler) in self.handlers.iter_mut().filter(|(name, _)| counts(name)) {
            let (called, begin) = (handler.clone(), begin.clone());
            *handler = Arc::new(move |params| {
                let _running = begin();
                called(params)
            });
        }
    }

    /// Whether the table serves `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.handlers.contains_key(name)
    }

    /// Names of the methods, sorted.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.handlers.keys().copied()
    }

    pub(crate) fn get(&self, name: &str) -> Option<Handler> {
        self.handlers.get(name).cloned()
    }
}

/// A result as JSON; a type that cannot be encoded is a bug of the handler.
pub fn encode<R: Serialize>(result: &R) -> MethodResult {
    serde_json::to_value(result).map_err(|error| {
        ErrorObject::new(ErrorKind::InternalError, "internal error").with_detail(error.to_string())
    })
}
