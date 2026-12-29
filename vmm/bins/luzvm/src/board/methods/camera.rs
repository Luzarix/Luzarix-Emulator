// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `camera.*` (LVMP 1.12, ADR 0038): what the device's cameras show.

use std::path::PathBuf;
use std::sync::Arc;

use luz_camera::{Cameras, Source};
use luz_control::protocol::types::camera::{
    CameraSource, CameraSourceParams, CameraStatus, Webcam, Webcams,
};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;

use super::super::parts::Parts;
use super::super::{cameras, host_files};
use super::invalid;

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_plain("camera.status", move || {
        served(&device).map(|cameras| cameras::status(cameras.status()))
    });
    let device = parts.clone();
    table.add_plain("camera.webcams", move || {
        served(&device)?;
        let webcams = webcams()?.into_iter().map(|webcam| Webcam {
            id: webcam.id,
            name: webcam.name,
        });
        Ok::<Webcams, ErrorObject>(Webcams {
            webcams: webcams.collect(),
        })
    });
    let device = parts.clone();
    table.add_params("camera.source.set", move |params: CameraSourceParams| {
        set_source(served(&device)?, params)
    });
}

fn served(parts: &Parts) -> Result<&Cameras, ErrorObject> {
    parts.cameras.as_ref().ok_or_else(|| {
        let message =
            "the cameras of this image show only its own picture; a newer image takes yours";
        ErrorObject::new(ErrorKind::NotSupported, message)
    })
}

fn webcams() -> Result<Vec<luz_camera::Webcam>, ErrorObject> {
    luz_camera::webcams().map_err(|error| ErrorObject::new(ErrorKind::NotSupported, error))
}

/// The webcam `id`, or the first one. It is not turned on.
fn webcam(id: Option<&str>) -> Result<Source, ErrorObject> {
    let found = webcams()?
        .into_iter()
        .find(|webcam| id.is_none_or(|id| webcam.id == id));
    found.map(Source::Webcam).ok_or_else(|| {
        let message = match id {
            Some(_) => "webcam: it is not connected",
            None => "this computer has no webcam",
        };
        ErrorObject::new(ErrorKind::NotFound, message)
    })
}

fn set_source(cameras: &Cameras, params: CameraSourceParams) -> Result<CameraStatus, ErrorObject> {
    let kind = params.source;
    let is_file = matches!(kind, CameraSource::Image | CameraSource::Video);
    if params.webcam.is_some() && kind != CameraSource::Webcam {
        return Err(invalid("webcam: with the source `webcam` only"));
    }
    if params.path.is_some() && !is_file {
        return Err(invalid("path: with the sources `image` and `video` only"));
    }
    if params.repeat && kind != CameraSource::Video {
        return Err(invalid("repeat: with the source `video` only"));
    }
    let file = || {
        let path = params.path.as_deref();
        let path = path.ok_or_else(|| invalid("path: missing"))?;
        // Refuses what is not a file of a disk before anything opens it.
        host_files::open(path)?;
        Ok::<PathBuf, ErrorObject>(PathBuf::from(path))
    };
    let source = match kind {
        CameraSource::TestPicture => Source::TestPicture,
        CameraSource::Webcam => webcam(params.webcam.as_deref())?,
        CameraSource::Image => Source::Image(file()?),
        CameraSource::Video => Source::Video {
            path: file()?,
            repeat: params.repeat,
        },
    };
    cameras
        .set_source(source)
        .map_err(|error| invalid(format!("path: {error}")))?;
    Ok(cameras::status(cameras.status()))
}
