// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `vm.suspend` and `snapshot.*` of LVMP.

use std::sync::Arc;

use luz_control::protocol::types::common::Empty;
use luz_control::protocol::types::snapshot::{
    DeleteResult, SnapshotInfo, SnapshotList, SnapshotName,
};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;

use super::{failure, keep};
use crate::device::Device;

pub(crate) fn add(table: &mut MethodTable, device: &Arc<Device>) {
    let suspended = device.clone();
    table.add_plain("vm.suspend", move || keep::suspend(&suspended));
    let saved = device.clone();
    table.add_params("snapshot.save", move |params: SnapshotName| {
        keep::save(&saved, &params.name)
    });
    let folder = device.spec.device_dir.clone();
    table.add_plain("snapshot.list", move || {
        Ok::<_, ErrorObject>(SnapshotList::of(&folder))
    });
    let folder = device.spec.device_dir.clone();
    table.add_params("snapshot.delete", move |params: SnapshotName| {
        let deleted = luz_snapshot::delete(&folder, &params.name).map_err(failure)?;
        Ok::<_, ErrorObject>(DeleteResult { deleted })
    });
    table.add_params("snapshot.load", |_: SnapshotName| {
        refuse::<Empty>(
            "a running device cannot take another state: the service loads it with a start of its own \
             (`snapshots.load` of lea/1)",
        )
    });
    table.add_plain("snapshot.golden.prepare", || {
        refuse::<SnapshotInfo>(
            "a running Android holds the identity of its device, so no other device can go on from it; \
             `images.prepare` of lea/1 makes a disk that every device of an image can start from",
        )
    });
}

fn refuse<T>(why: &str) -> Result<T, ErrorObject> {
    Err(ErrorObject::new(ErrorKind::NotSupported, why))
}
