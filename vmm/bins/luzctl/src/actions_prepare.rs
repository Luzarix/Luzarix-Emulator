// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `images prepare` (ADR 0029): the first boot of an image, done once for its next devices. A preparation belongs to
//! the connection that started it: closing the command (Ctrl-C) ends it.

use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::Done;
use crate::actions_pull::watched;
use crate::args_prepare::PrepareAction;
use crate::render::fields;

/// Above what the service gives a boot, the wait for a quiet Android, the power-off and the copy together.
const PREPARE_LIMIT: Duration = Duration::from_secs(60 * 60);

pub fn run(client: &Client, image: &str, action: PrepareAction) -> Result<Done, RpcError> {
    let params = json!({ "image": image });
    match action {
        PrepareAction::Make | PrepareAction::Again => {
            let mut params = params;
            if action == PrepareAction::Again {
                params["again"] = json!(true);
            }
            let event = "image.prepare_progress";
            let ready = watched(client, "images.prepare", params, event, PREPARE_LIMIT)?;
            Ok(Done::new(ready.clone(), fields(&ready)))
        }
        PrepareAction::Cancel => call(client, "images.prepare_cancel", params, "cancelled", image),
        PrepareAction::Delete => call(
            client,
            "images.prepared_delete",
            params,
            "deleted the prepared disk of",
            image,
        ),
    }
}

fn call(
    client: &Client,
    method: &str,
    params: Value,
    did: &str,
    image: &str,
) -> Result<Done, RpcError> {
    let result = client.call(method, Some(params))?;
    Ok(Done::new(result, format!("{did} {image}")))
}
