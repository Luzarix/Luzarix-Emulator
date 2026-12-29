// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The list of proxies devices can use (ADR 0049). Passwords and rotation links are sealed for the user; a list that
//! cannot be read is said so and never written over.

mod address;
mod entry;
mod exits;
mod file;
pub mod lines;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use luz_api::protocol::{ErrorKind, ErrorObject};

pub use address::ProxyAddress;
pub use entry::{Change, Entry};
pub use exits::Checked;

/// At most this many proxies.
pub const MAX_PROXIES: usize = 2000;

type Result<T> = std::result::Result<T, ErrorObject>;

fn fail(kind: ErrorKind, message: impl Into<String>) -> ErrorObject {
    ErrorObject::new(kind, message)
}

fn full() -> ErrorObject {
    let message = format!("the list has {MAX_PROXIES} proxies, the most it can: delete some first");
    fail(ErrorKind::Resource, message)
}

struct State {
    entries: Vec<Entry>,
    /// Why the file cannot be read: nothing is listed and nothing is written over it.
    damaged: Option<String>,
}

pub struct Proxies {
    folder: PathBuf,
    state: Mutex<State>,
}

/// What became of one address of an import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    Added(Box<Entry>),
    /// The list has it already, with this id.
    Listed(String),
    /// No room for it.
    Full,
}

impl Proxies {
    /// The list in `folder` (`DataDirs::proxies`).
    pub fn load(folder: PathBuf) -> Proxies {
        let (entries, damaged) = match file::read(&folder) {
            Ok(kept) => (kept.into_iter().map(Entry::of_file).collect(), None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let state = Mutex::new(State { entries, damaged });
        Proxies { folder, state }
    }

    fn state(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match &state.damaged {
            None => Ok(state),
            Some(why) => {
                let message = "the list of proxies cannot be read; it is left as it is until it is put right or deleted";
                Err(fail(ErrorKind::Resource, message).with_detail(why))
            }
        }
    }

    /// Every proxy, in the order they were added.
    pub fn list(&self) -> Result<Vec<Entry>> {
        Ok(self.state()?.entries.clone())
    }

    pub fn get(&self, id: &str) -> Result<Entry> {
        let state = self.state()?;
        let entry = state.entries.iter().find(|entry| entry.id() == id);
        entry.cloned().ok_or_else(|| absent(id))
    }

    /// Adds one proxy; one with the same address, user and password is a `conflict` with its id.
    pub fn add(
        &self,
        address: &ProxyAddress,
        name: Option<String>,
        rotate_url: Option<&str>,
    ) -> Result<Entry> {
        let mut state = self.state()?;
        let same = known(&state.entries, std::slice::from_ref(address));
        if let Some(id) = same.get(&address.url()) {
            return Err(fail(ErrorKind::Conflict, "the proxy is in the list").with_detail(id));
        }
        if state.entries.len() >= MAX_PROXIES {
            return Err(full());
        }
        let entry = Entry::create(address, name, rotate_url)?;
        self.change(&mut state, |entries| entries.push(entry.clone()))?;
        Ok(entry)
    }

    /// Adds those of `addresses` that the list does not have yet, with one write; what became of each, in their order.
    /// The same as for [`Proxies::add`], also within `addresses`: some providers keep the exit address in the password.
    pub fn import(&self, addresses: &[ProxyAddress]) -> Result<Vec<Taken>> {
        let mut state = self.state()?;
        let mut entries = state.entries.clone();
        let mut known = known(&entries, addresses);
        let mut taken = Vec::with_capacity(addresses.len());
        for address in addresses {
            taken.push(match known.get(&address.url()) {
                Some(id) => Taken::Listed(id.clone()),
                None if entries.len() >= MAX_PROXIES => Taken::Full,
                None => {
                    let entry = Entry::create(address, None, None)?;
                    entries.push(entry.clone());
                    known.insert(address.url(), entry.id().into());
                    Taken::Added(Box::new(entry))
                }
            });
        }
        if entries.len() > state.entries.len() {
            self.change(&mut state, |kept| *kept = entries)?;
        }
        Ok(taken)
    }

    /// Puts `changed` in the place of the proxy with its id.
    pub fn put(&self, changed: Entry) -> Result<()> {
        let mut state = self.state()?;
        let at = position(&state, changed.id())?;
        self.change(&mut state, |entries| entries[at] = changed)
    }

    /// Keeps what a check of `checked` found, unless the proxy went or got another address meanwhile; whether it did.
    pub fn note_check(&self, checked: &Entry, check: &Checked) -> Result<bool> {
        let mut state = self.state()?;
        let entries = &mut state.entries;
        let Some(at) = entries.iter().position(|e| e.same_target(checked)) else {
            return Ok(false);
        };
        self.change(&mut state, |entries| {
            let kept = &mut entries[at].kept;
            kept.last_check = Some(check.found.clone());
            kept.exit_after_ms = check.exit_after_ms;
        })?;
        Ok(true)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let mut state = self.state()?;
        let at = position(&state, id)?;
        self.change(&mut state, |entries| drop(entries.remove(at)))
    }

    /// Changes the list on the disk and then here: what could not be written did not happen.
    fn change(&self, state: &mut State, change: impl FnOnce(&mut Vec<Entry>)) -> Result<()> {
        let mut entries = state.entries.clone();
        change(&mut entries);
        let kept: Vec<_> = entries.iter().map(|entry| &entry.kept).collect();
        file::write(&self.folder, &kept).map_err(|error| {
            let message = "the list of proxies could not be written; it is as it was";
            fail(ErrorKind::Resource, message).with_detail(error.to_string())
        })?;
        state.entries = entries;
        Ok(())
    }
}

/// The ids of `entries` by the whole address, password included, as far as `addresses` could name them. Each password is
/// opened once: a list can have thousands of one user. One that does not open is no known address.
fn known(entries: &[Entry], addresses: &[ProxyAddress]) -> HashMap<String, String> {
    let open = |address: &ProxyAddress| {
        let mut address = address.clone();
        address.password = None;
        address.url()
    };
    let wanted: HashSet<String> = addresses.iter().map(open).collect();
    entries
        .iter()
        .filter(|entry| wanted.contains(&entry.open_address().url()))
        .filter_map(|entry| Some((entry.address().ok()?.url(), entry.id().into())))
        .collect()
}

fn position(state: &State, id: &str) -> Result<usize> {
    let mut entries = state.entries.iter();
    entries.position(|e| e.id() == id).ok_or_else(|| absent(id))
}

fn absent(id: &str) -> ErrorObject {
    // An id comes from a client and can be any text.
    let shown: String = id.chars().take(64).collect();
    fail(
        ErrorKind::NotFound,
        format!("no proxy `{shown}` in the list"),
    )
}
