// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `lea/1` 1.9 events (`docs/api.md`, "Events"): notifications from `luzd` to subscribed clients.

use luz_control::wire_catalog;

use crate::types::catalog::PullProgress;
use crate::types::common::Empty;
use crate::types::device::DeviceEvent;
use crate::types::devices::{
    DeviceBootProgress, DeviceGraphics, DeviceHealth, DeviceInfo, DeviceRemoved, StateChange,
};
use crate::types::images::{ImageInfo, ImageRemoved, ImportProgress, PrepareProgress};
use crate::types::layers::{AddProgress, LayerInfo, LayerRemoved};
use crate::types::stream::StreamInfo;

wire_catalog! {
    /// An event: the `method` and `params` members of a notification.
    enum Event, table EVENTS {
        "device.added" => DeviceAdded(DeviceInfo);
        "device.updated" => DeviceUpdated(DeviceInfo);
        "device.state" => DeviceState(StateChange);
        "device.boot_progress" => DeviceBootProgress(DeviceBootProgress);
        "device.health" => DeviceHealth(DeviceHealth);
        "device.graphics" => DeviceGraphics(DeviceGraphics);
        "device.removed" => DeviceRemoved(DeviceRemoved);
        "device.event" => DeviceEvent(DeviceEvent);
        "image.added" => ImageAdded(ImageInfo);
        "image.removed" => ImageRemoved(ImageRemoved);
        "image.import_progress" => ImageImportProgress(ImportProgress);
        "layer.added" => LayerAdded(LayerInfo);
        "layer.removed" => LayerRemoved(LayerRemoved);
        "layer.add_progress" => LayerAddProgress(AddProgress);
        "stream.state" => StreamState(StreamInfo);
        "pull.progress" => PullProgress(PullProgress);
        "image.updated" => ImageUpdated(ImageInfo);
        "image.prepare_progress" => ImagePrepareProgress(PrepareProgress);
        "proxy.changed" => ProxyChanged(Empty);
    }
}
