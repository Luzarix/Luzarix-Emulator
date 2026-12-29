// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Ends the runtime of a device nobody supervises any more: a service that ended while it prepared an image (ADR 0029).

use std::time::Duration;

use crate::lvmp::Lvmp;
use crate::runtime::Runtime;

const ANSWER: Duration = Duration::from_secs(2);

/// Asks the runtime of the device `id` to end; nothing happens when none runs. It goes by the device's own control
/// channel and never by the process id in `run.json`: after a restart of the computer that id can be anybody's.
pub fn end_left_over(runtime: &dyn Runtime, id: &str) {
    let endpoint = runtime.endpoint(id);
    if let Ok(lvmp) = Lvmp::connect(&endpoint, &[], ANSWER, Box::new(|_| {})) {
        let _ = lvmp.call("vm.kill", None, None, ANSWER);
        lvmp.close();
    }
}
