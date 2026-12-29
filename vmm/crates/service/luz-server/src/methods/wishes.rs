// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a configuration asks of the image: layers, a closed root, optional apps; and a time zone Android knows.

use luz_api::protocol::ErrorKind;
use luz_config::config::DeviceConfig;
use luz_library::images;

use super::Context;
use crate::service::{Failure, fail};

pub(super) fn check(
    ctx: &Context,
    config: &DeviceConfig,
    image: &images::Image,
) -> Result<(), Failure> {
    check_layers(ctx, config, image)?;
    check_root(config, image)?;
    check_apps(config, image)?;
    check_time_zone(config)
}

/// Only the image can close root (ADR 0030): an older one would leave it open without a word.
fn check_root(config: &DeviceConfig, image: &images::Image) -> Result<(), Failure> {
    if config.root == Some(false) && !image.info.features.iter().any(|f| f == "root_switch") {
        let message = format!("image `{}` cannot switch root off", image.info.id);
        return Err(fail(ErrorKind::NotSupported, message).with_detail("config.root"));
    }
    Ok(())
}

/// Only an app the image has can be picked (ADR 0051).
fn check_apps(config: &DeviceConfig, image: &images::Image) -> Result<(), Failure> {
    let offered = |name: &String| image.info.features.contains(&format!("app_{name}"));
    if let Some(name) = config.apps.iter().find(|name| !offered(name)) {
        let message = format!("image `{}` has no optional app `{name}`", image.info.id);
        return Err(fail(ErrorKind::NotSupported, message).with_detail("config.apps"));
    }
    Ok(())
}

/// Android takes a time zone it does not know for GMT without a word.
fn check_time_zone(config: &DeviceConfig) -> Result<(), Failure> {
    match &config.time_zone {
        Some(zone) if !luz_platform::time_zone::is_known(zone) => {
            let message = format!("no time zone `{zone}`: name one as in `Europe/Berlin`");
            Err(fail(ErrorKind::InvalidParams, message).with_detail("config.time_zone"))
        }
        _ => Ok(()),
    }
}

/// Every layer of the configuration exists and suits the image (ADR 0012); API level 0: the package does not say.
fn check_layers(
    ctx: &Context,
    config: &DeviceConfig,
    image: &images::Image,
) -> Result<(), Failure> {
    if !config.layers.is_empty() && !image.info.features.iter().any(|f| f == "layers") {
        return Err(fail(
            ErrorKind::NotSupported,
            format!("image `{}` cannot mount layers", image.info.id),
        )
        .with_detail("config.layers"));
    }
    for id in &config.layers {
        let layer = luz_library::layers::find(&ctx.service.dirs.layers(), id).ok_or_else(|| {
            fail(ErrorKind::NotFound, format!("no layer `{id}`")).with_detail("config.layers")
        })?;
        let level = layer.info.api_level;
        if layer.info.arch != image.info.arch || (level != 0 && level != image.info.api_level) {
            return Err(fail(
                ErrorKind::InvalidParams,
                format!("layer `{id}` is for another Android (API level {level}) or architecture"),
            )
            .with_detail("config.layers"));
        }
        let applies = image.info.features.iter().any(|f| f == "layer_setup");
        let asks = layer.info.recipe.is_some_and(|r| !r.setup.is_empty());
        // Without it the device would start with a part of the recipe and not say so (ADR 0033).
        if asks && !applies {
            let text = "cannot apply the properties, settings, scripts or user apps of the layer";
            let message = format!("image `{}` {text} `{id}`", image.info.id);
            return Err(fail(ErrorKind::NotSupported, message).with_detail("config.layers"));
        }
    }
    Ok(())
}
