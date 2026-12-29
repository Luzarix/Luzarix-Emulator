// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The board's input method: the agent's `ime.setup` makes `luzarix-ime` the device's input method, so text of
//! any language goes into fields. Android learns its input methods a little after the boot completes
//! ("Unknown input method"), so the call is repeated for a while, on its own thread.

use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Value, json};

use crate::Log;
use crate::client::Agent;
use crate::error::AgentErrorKind;

pub const ATTEMPTS: u32 = 30;
pub const PAUSE: Duration = Duration::from_secs(2);
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Selects the input method; returns when it is selected, the image has none, or the attempts are spent.
pub fn setup(agent: &dyn Agent, log: &dyn Fn(&str), pause: Duration) {
    let mut last = String::new();
    for _ in 0..ATTEMPTS {
        match agent.call("ime.setup", json!({}), CALL_TIMEOUT) {
            Ok(result) => {
                let name = match result.get("ime") {
                    None | Some(Value::Null) => "None".to_string(),
                    Some(Value::String(name)) => name.clone(),
                    Some(other) => other.to_string(),
                };
                log(&format!("input method: {name}"));
                return;
            }
            Err(error) if error.kind == AgentErrorKind::NotSupported => {
                // An image without the board's input method.
                log("input method: none in this image");
                return;
            }
            Err(error) => last = error.message,
        }
        thread::sleep(pause);
    }
    log(&format!("input method: not selected ({last})"));
}

/// [`setup`] on a thread of its own.
pub fn start(agent: Arc<dyn Agent>, log: Log) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("ime".to_string())
        .spawn(move || setup(agent.as_ref(), log.as_ref(), PAUSE))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::error::AgentError;
    use crate::testing::{FakeAgent, refused};

    #[test]
    fn the_input_method_is_selected_once_android_knows_it() {
        let calls = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&calls);
        let agent = FakeAgent::new(move |_, _| {
            if counted.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(AgentError::new(
                    AgentErrorKind::InternalError,
                    "Unknown input method com.luzarix.ime/.LuzarixIme",
                ));
            }
            Ok(json!({"ime": "com.luzarix.ime/.LuzarixIme"}))
        });
        let notes = Mutex::new(Vec::new());
        setup(
            agent.as_ref(),
            &|line| notes.lock().unwrap().push(line.to_string()),
            Duration::ZERO,
        );
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(
            *notes.lock().unwrap(),
            ["input method: com.luzarix.ime/.LuzarixIme"]
        );
        assert_eq!(agent.methods(), ["ime.setup"; 3]);

        let notes = Mutex::new(Vec::new());
        let none = FakeAgent::new(|_, _| Err(refused("not_supported")));
        setup(
            none.as_ref(),
            &|line| notes.lock().unwrap().push(line.to_string()),
            Duration::ZERO,
        );
        assert_eq!(*notes.lock().unwrap(), ["input method: none in this image"]);
    }

    #[test]
    fn attempts_end_with_the_last_error() {
        let agent = FakeAgent::new(|_, _| Err(refused("internal_error")));
        let notes = Mutex::new(Vec::new());
        setup(
            agent.as_ref(),
            &|line| notes.lock().unwrap().push(line.to_string()),
            Duration::ZERO,
        );
        assert_eq!(agent.methods().len(), ATTEMPTS as usize);
        assert_eq!(*notes.lock().unwrap(), ["input method: not selected (x)"]);
    }
}
