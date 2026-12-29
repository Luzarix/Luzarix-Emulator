// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where a stream hears its device (ADR 0043): the device's runtime names the pipe (LVMP `audio.listen`).

use std::time::Duration;

use luz_api::protocol::{ErrorKind, ErrorObject};
use luz_runner::lvmp::CallError;

use crate::methods::Context;
use crate::service::{Failure, fail};

/// The runtime knows the answer without Android.
const ANSWER: Duration = Duration::from_secs(10);
const OLDER: &str =
    "the device runs with a runtime that cannot give its sound; restart it with the current one";

/// The pipe of the device's sound when it is `asked` for; `not_supported` says why there is none.
pub(crate) fn endpoint(
    ctx: &Context,
    device: &str,
    asked: bool,
) -> Result<Option<String>, Failure> {
    if !asked {
        return Ok(None);
    }
    let supervisor = &ctx.service.supervisor;
    let answer = supervisor
        .call(device, "audio.listen", None, None, ANSWER)
        .map_err(refused)?;
    match answer["endpoint"].as_str() {
        Some(endpoint) => Ok(Some(endpoint.to_string())),
        None => Err(fail(ErrorKind::NotSupported, OLDER).with_detail("sound")),
    }
}

/// The runtime's own words, with what they are about.
fn refused(error: CallError) -> Failure {
    let failure = match error.kind.as_str() {
        "method_not_found" => fail(ErrorKind::NotSupported, OLDER),
        "timeout" => fail(ErrorKind::Timeout, error.message),
        _ => {
            let object = error.error.map(serde_json::from_value::<ErrorObject>);
            match object {
                Some(Ok(object)) => object,
                _ => fail(ErrorKind::VmState, error.message),
            }
        }
    };
    failure.with_detail("sound")
}
