// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of the manager window: what is installed and configured, the device list (from the service).

use std::path::{Path, PathBuf};

use luz_api::types::devices::{DeviceList, DeviceState};
use luz_api::types::host::HostCheck;
use luz_api::types::images::{ImageInfo, ImageList};
use luz_api::types::layers::{LayerInfo, LayerList};
use luz_api::types::network::{OperatorList, OperatorParams};
use luz_api::types::session::{Problem, ServiceInfo};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::error::{AppError, AppResult, ErrorKind};
use crate::library::settings::Settings;
use crate::service::views::{DeviceView, device_view};
use crate::state::AppState;

/// An installed image as the interface shows it.
#[derive(Serialize)]
pub struct ImageView {
    #[serde(flatten)]
    info: ImageInfo,
    /// Its folder, for "open folder".
    path: String,
}

/// Whether devices can start, as the service says.
#[derive(Serialize)]
pub struct Readiness {
    ready: bool,
    problems: Vec<Problem>,
}

#[derive(Serialize)]
pub struct Overview {
    settings: Settings,
    /// The service's data folder (devices, logs).
    data_dir: String,
    /// The folder images are in now.
    images_dir: String,
    runtime: Readiness,
    images: Vec<ImageView>,
    devices: Vec<DeviceView>,
    /// The user's layers (ADR 0012): a Google services package once added.
    layers: Vec<LayerInfo>,
    /// The service has prepared disks (lea/1 1.9).
    prepare: bool,
}

/// The images the service has installed.
pub fn images(state: &AppState) -> AppResult<Vec<ImageInfo>> {
    Ok(state.service.call_as::<ImageList>("images.list", None)?.images)
}

/// Is this computer ready, and what draws `auto` devices (ADR 0018); the service keeps it until `refresh`.
#[tauri::command(async)]
pub fn host_check(state: State<'_, AppState>, refresh: bool) -> AppResult<HostCheck> {
    state.service.call_as("host.check", Some(serde_json::json!({ "refresh": refresh })))
}

#[tauri::command(async)]
pub fn overview(state: State<'_, AppState>) -> AppResult<Overview> {
    let settings = state.settings()?;
    let service: ServiceInfo = state.service.call_as("service.info", None)?;
    let images = images(&state)?;
    let list: DeviceList = state.service.call_as("devices.list", None)?;
    let devices = list.devices.into_iter().map(|info| device_view(info, &images)).collect();
    let layers = state.service.call_as::<LayerList>("layers.list", None).map(|list| list.layers)?;
    let images_dir = PathBuf::from(&service.images_dir);
    let images = images
        .into_iter()
        .map(|info| ImageView { path: images_dir.join(&info.id).to_string_lossy().into_owned(), info })
        .collect();
    Ok(Overview {
        runtime: Readiness { ready: service.problems.is_empty(), problems: service.problems },
        data_dir: service.data_dir,
        images_dir: service.images_dir,
        images,
        devices,
        layers,
        prepare: state.service.offers("images.prepare"),
        settings,
    })
}

/// Saves the settings. The service reads the images folder when it starts: when that changes, with no device running it
/// is asked to exit, and the next call starts it with the new settings. The other settings are the manager's own.
#[tauri::command(async)]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> AppResult<Overview> {
    if settings.images_dir == state.settings()?.images_dir {
        state.replace_settings(settings)?;
        return overview(state);
    }
    let list: DeviceList = state.service.call_as("devices.list", None)?;
    if list.devices.iter().any(|device| device.state != DeviceState::Stopped) {
        return Err(AppError::state("Stop the running devices before changing the settings"));
    }
    let before = state.settings()?;
    state.replace_settings(settings)?;
    if let Err(refused) = state.service.call("service.shutdown", Some(serde_json::json!({}))) {
        // `busy`: an image is being prepared, or a device started meanwhile. Otherwise the service is gone already.
        if matches!(refused.kind, ErrorKind::State) {
            state.replace_settings(before)?;
            return Err(AppError::state(format!("The settings were not changed: {}", refused.message)));
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    overview(state)
}

#[tauri::command]
pub fn default_settings() -> Settings {
    Settings::default()
}

/// Countries and operators a mobile network can be on (the service's operator catalog).
#[derive(Serialize)]
pub struct Country {
    code: String,
    name: String,
    operators: Vec<Operator>,
}

#[derive(Serialize)]
pub struct Operator {
    code: String,
    name: String,
}

#[tauri::command(async)]
pub fn network_catalog(state: State<'_, AppState>) -> AppResult<Vec<Country>> {
    let list: OperatorList = state.service.call_as("network.operators", Some(every_country()?))?;
    Ok(countries(list))
}

/// The method has params, so they go along although none is chosen: the service refuses a call without them.
fn every_country() -> AppResult<Value> {
    serde_json::to_value(OperatorParams::default()).map_err(|error| AppError::runtime(error.to_string()))
}

fn countries(list: OperatorList) -> Vec<Country> {
    list.countries
        .into_iter()
        .map(|country| Country {
            code: country.country,
            name: country.name,
            operators: country
                .operators
                .into_iter()
                .map(|operator| Operator { code: operator.numeric, name: operator.name })
                .collect(),
        })
        .collect()
}

/// Opens a folder of the manager (data, images, a device) in the file manager.
#[tauri::command]
pub fn open_folder(path: String) -> AppResult<()> {
    let path = Path::new(&path);
    if !path.is_dir() {
        return Err(AppError::not_found("No such folder"));
    }
    std::process::Command::new("explorer").arg(path).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use luz_api::protocol::Call;
    use serde_json::json;

    use super::*;

    #[test]
    fn the_service_takes_the_question_for_every_country() {
        let call = json!({ "method": "network.operators", "params": every_country().unwrap() });
        let asked = OperatorParams { country: None };
        assert_eq!(serde_json::from_value::<Call>(call).unwrap(), Call::NetworkOperators(asked));
    }
}
