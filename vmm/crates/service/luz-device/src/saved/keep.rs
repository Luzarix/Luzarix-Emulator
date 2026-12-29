// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Saving the running Android. The virtual machine stands still, its clock too, while crosvm writes its memory and its
//! devices; a snapshot copies the disk in the same moment, `vm.suspend` leaves the disk where it is and ends the machine.

use std::fs;
use std::io;
use std::sync::atomic::Ordering;
use std::sync::{MutexGuard, TryLockError};
use std::time::Instant;

use luz_control::protocol::types::snapshot::SnapshotInfo;
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_platform::room;
use luz_snapshot::{
    DISK, Disk, FORMAT_VERSION, MACHINE, Manifest, Memory, Place, SERVICES, SnapshotError, Work,
};

use super::control::Control;
use super::machine::machine;
use super::{check_room, failure};
use crate::device::Device;
use crate::disk::{MIB, sparse_copy};
use crate::log::utc_now;

/// `vm.suspend`: saves the running Android for the next start and ends the virtual machine.
pub(super) fn suspend(device: &Device) -> Result<SnapshotInfo, ErrorObject> {
    let (control, _saving) = begin(device)?;
    let started = Instant::now();
    let folder = &device.spec.device_dir;
    check_room(folder, memory_bytes(device)).map_err(resource)?;
    let work = Work::begin(folder, Place::Suspended).map_err(failure)?;
    let kept = stand_still(device, &control, &work, || Ok(()));
    // Everything that can fail comes before the end of the machine: until then it goes on as if nobody had asked.
    let memory = match kept.and_then(|()| memory(device, &work).map_err(|e| e.to_string())) {
        Ok(memory) => memory,
        Err(why) => {
            go_on(device, &control)?;
            return Err(resource(why));
        }
    };
    device.kill();
    let saved = luz_snapshot::settled_disk(folder)
        .map_err(SnapshotError::from)
        .and_then(|disk| work.finish(manifest(None, disk, memory)))
        .map_err(|error| {
            resource(format!(
                "the device is off, and its state was not saved ({error}): its next start is a boot"
            ))
        })?;
    let info = SnapshotInfo::from(&saved);
    tell(device, "suspended", &info, started);
    Ok(info)
}

/// `snapshot.save`: the running Android and its disk under `name`; the device goes on.
pub(super) fn save(device: &Device, name: &str) -> Result<SnapshotInfo, ErrorObject> {
    let (control, _saving) = begin(device)?;
    let started = Instant::now();
    let folder = &device.spec.device_dir;
    let source = folder.join(DISK);
    let work = Work::begin(folder, Place::Snapshot(name)).map_err(failure)?;
    let disk_bytes = room::taken_bytes(&source).map_err(resource)?;
    check_room(folder, memory_bytes(device) + disk_bytes).map_err(resource)?;
    let copy = work.folder().join(DISK);
    let kept = stand_still(device, &control, &work, || {
        sparse_copy(&source, &copy).map(|_| ())
    });
    go_on(device, &control)?;
    let still = started.elapsed();
    kept.map_err(resource)?;
    let finish = || -> Result<_, SnapshotError> {
        let memory = memory(device, &work)?;
        let bytes = work.settle(DISK)?.iter().map(|file| file.bytes).sum();
        Ok((memory, bytes))
    };
    let (memory, bytes) = finish().map_err(failure)?;
    let disk = Disk {
        bytes,
        modified_ms: None,
    };
    let saved = work.finish(manifest(Some(name), disk, memory));
    let info = SnapshotInfo::from(&saved.map_err(failure)?);
    device.log.info(&format!(
        "Android stood still for {:.1} s",
        still.as_secs_f64()
    ));
    tell(device, &format!("snapshot `{name}` saved"), &info, started);
    Ok(info)
}

/// Whether the running Android can be saved now, and the only one that saves it.
fn begin(device: &Device) -> Result<(Control<'_>, MutexGuard<'_, ()>), ErrorObject> {
    let refuse = |kind, message: String| Err(ErrorObject::new(kind, message));
    if !device.spec.snapshots {
        let message = "this runtime pack cannot save a running device; a newer one can";
        return refuse(ErrorKind::NotSupported, message.into());
    }
    let Some(control) = Control::of(&device.spec) else {
        let mode = device.spec.graphics.name();
        return refuse(
            ErrorKind::NotSupported,
            format!(
                "a running device is saved only in the graphics mode `guest-cpu`, this one draws with `{mode}`: stop \
                 it, a snapshot then keeps its disk"
            ),
        );
    };
    let saving = match device.saving.try_lock() {
        Ok(saving) => saving,
        Err(TryLockError::Poisoned(saving)) => saving.into_inner(),
        Err(TryLockError::WouldBlock) => {
            return refuse(ErrorKind::Busy, "the device is being saved".into());
        }
    };
    if !device.console.booted() || device.stopping() || !device.process.running() {
        let message = "only a device whose Android has started can be saved";
        return refuse(ErrorKind::VmState, message.into());
    }
    Ok((control, saving))
}

/// Stops the machine and writes it to `work`, with what `also` keeps of the same moment. The machine stays stopped.
fn stand_still(
    device: &Device,
    control: &Control,
    work: &Work,
    also: impl FnOnce() -> io::Result<()>,
) -> Result<(), String> {
    device.keepers().iter().for_each(|keeper| keeper.stops());
    device.stands_still.store(true, Ordering::SeqCst);
    control.suspend()?;
    control.save(&work.folder().join(MACHINE))?;
    let services = work.folder().join(SERVICES);
    let kept = fs::create_dir_all(&services).and_then(|()| {
        let keepers = device.keepers();
        keepers.iter().try_for_each(|keeper| keeper.save(&services))
    });
    kept.and_then(|()| also())
        .map_err(|error| error.to_string())
}

/// Android runs again; its clock stood still and is set by the services.
fn go_on(device: &Device, control: &Control) -> Result<(), ErrorObject> {
    let resumed = control.resume();
    // Also when it failed: from here on silence is a frozen device.
    device.stands_still.store(false, Ordering::SeqCst);
    resumed.map_err(|why| {
        let message =
            format!("the device stands still after the save: {why}; stop it and start it again");
        ErrorObject::new(ErrorKind::InternalError, message)
    })?;
    device.keepers().iter().for_each(|keeper| keeper.went_on());
    Ok(())
}

fn memory_bytes(device: &Device) -> u64 {
    u64::from(device.spec.memory_mib) * MIB
}

fn memory(device: &Device, work: &Work) -> io::Result<Memory> {
    let mut files = work.settle(MACHINE)?;
    files.extend(work.settle(SERVICES)?);
    Ok(Memory {
        guest_mib: device.spec.memory_mib,
        machine: machine(&device.spec, &device.arguments)?,
        files,
    })
}

fn manifest(name: Option<&str>, disk: Disk, memory: Memory) -> Manifest {
    Manifest {
        format_version: FORMAT_VERSION,
        name: name.map(String::from),
        created_at: utc_now(),
        luzvm: env!("CARGO_PKG_VERSION").into(),
        disk,
        memory: Some(memory),
    }
}

fn resource(why: impl ToString) -> ErrorObject {
    ErrorObject::new(ErrorKind::Resource, why.to_string())
}

fn tell(device: &Device, what: &str, info: &SnapshotInfo, started: Instant) {
    device.log.info(&format!(
        "{what}: {} MiB in {:.1} s",
        info.size_bytes / MIB,
        started.elapsed().as_secs_f64()
    ));
}
