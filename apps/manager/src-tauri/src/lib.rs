// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Luzarix Emulator Manager: creates, starts and controls devices of the Luzarix Emulator.
//!
//! - `service` — the link to the `luzd` service that owns the devices and images (API `lea/1`), its events.
//! - `library` — the manager's own settings.
//! - `downloads` — the first run: what to download when no runtime or image is installed.
//! - `prerequisites` — the Visual C++ runtime the programs need, and installing it with the user's consent.
//! - `hypervisor` — switching on Windows Hypervisor Platform and restarting, with the user's consent.
//! - `runtime` — a running device's control channel (LVMP input and actions).
//! - `lvmp` — the control protocol client.
//! - `screen` — the device screen: a native surface drawn from the VM's frame ring, with input.
//! - `commands` — what the web interface calls.
//! - `windows` — the manager window and the device windows.

pub mod commands;
pub mod diag;
pub mod downloads;
pub mod error;
pub mod hypervisor;
pub mod library;
pub mod lvmp;
pub mod prerequisites;
pub mod runtime;
pub mod screen;
pub mod service;
mod show_file;
pub mod state;
pub mod windows;

use std::time::Duration;

use tauri::{Manager, WindowEvent};

use crate::library::settings::Settings;
use crate::state::AppState;

/// How long the devices the manager started get to shut Android down when it closes.
const SHUTDOWN_ON_EXIT: Duration = Duration::from_secs(12);

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_local_data_dir()?;
            let settings = Settings::load(&config_dir);
            std::fs::create_dir_all(&data_dir)?;
            diag::init(data_dir.join("manager.log"));
            diag::log("app", format!("started {}", env!("CARGO_PKG_VERSION")));
            app.manage(AppState::new(config_dir, settings, app.handle().clone()));
            service::events::listen(app.handle().clone());
            windows::open_main(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label();
            match event {
                // Closing the manager closes the application: the devices it started are shut down first
                // (a setting), off the UI thread, and the application exits from there (never from inside
                // this handler). Devices of other programs keep running in the service.
                WindowEvent::CloseRequested { api, .. } if label == "main" => {
                    api.prevent_close();
                    let app = window.app_handle().clone();
                    std::thread::spawn(move || {
                        stop_own_devices(&app.state::<AppState>());
                        app.exit(0);
                    });
                }
                WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                    if let Some(id) = label.strip_prefix("device-") {
                        commands::screen::detach(&window.state::<AppState>(), id);
                        window.state::<AppState>().watched.forget(id);
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::access::access_list,
            commands::access::set_network,
            commands::access::add_token,
            commands::access::remove_token,
            commands::access::show_certificate,
            commands::library::overview,
            commands::library::host_check,
            commands::library::save_settings,
            commands::library::default_settings,
            commands::library::network_catalog,
            commands::library::open_folder,
            commands::proxies::proxies_list,
            commands::proxies::proxies_add,
            commands::proxies::proxies_import,
            commands::proxies::proxies_update,
            commands::proxies::proxies_delete,
            commands::proxies::proxies_check,
            commands::proxies::proxies_check_url,
            commands::proxies::proxies_rotate,
            commands::prerequisites::prerequisites,
            commands::prerequisites::install_vc_runtime,
            commands::hypervisor::turn_on_hypervisor,
            commands::hypervisor::restart_windows,
            commands::downloads::first_run,
            commands::downloads::runtime_pull,
            commands::downloads::images_pull,
            commands::downloads::pull_cancel,
            commands::images::pick_image,
            commands::images::import_image,
            commands::images::delete_image,
            commands::images::prepare_image,
            commands::images::cancel_prepare_image,
            commands::images::delete_prepared_image,
            commands::layers::layers,
            commands::layers::pick_package,
            commands::layers::add_layer,
            commands::layers::delete_layer,
            commands::layers::refresh_layer,
            commands::layers::google_registration,
            commands::layers::open_registration_page,
            commands::recipes::pick_recipe_folder,
            commands::recipes::new_recipe,
            commands::recipes::check_recipe,
            commands::recipes::build_recipe,
            commands::recipes::cancel_recipe,
            commands::config::get_device_config,
            commands::config::update_device_config,
            commands::config::profiles,
            commands::config::save_config_file,
            commands::config::load_config_file,
            commands::devices::create_device,
            commands::devices::rename_device,
            commands::devices::delete_device,
            commands::devices::start_device,
            commands::saved::suspend_device,
            commands::saved::list_snapshots,
            commands::saved::save_snapshot,
            commands::saved::load_snapshot,
            commands::saved::delete_snapshot,
            commands::devices::stop_device,
            commands::devices::press_button,
            commands::devices::type_text,
            commands::devices::open_device_window,
            commands::devices::device_idle,
            commands::devices::device_video,
            commands::diagnose::diagnose_device,
            commands::diagnose::show_diagnosis,
            commands::screen::device_frame,
            commands::screen::screen_attach,
            commands::screen::screen_bounds,
            commands::screen::screen_detach,
            commands::screen::screenshot,
            commands::screen::screen_still,
            commands::input::gamepad_state,
            commands::input::window_in_front,
            commands::keys::keymap_keys,
            commands::keys::keymap_lock,
            commands::keys::keymap_touch,
            commands::keys::app_in_front,
            commands::keymaps::keymap_load,
            commands::keymaps::keymap_save,
            commands::keymaps::keymap_export,
            commands::keymaps::keymap_import,
            commands::panel::watch_device,
            commands::panel::rotate_device,
            commands::sound::sound_output,
            commands::sound::sound_input,
            commands::sound::pick_wav,
            commands::camera::camera_webcams,
            commands::camera::camera_source,
            commands::camera::pick_camera_file,
            commands::transfers::pick_apps,
            commands::transfers::install_app,
            commands::transfers::put_file,
            commands::transfers::cancel_transfer,
            commands::streams::start_stream,
            commands::streams::stop_stream,
            commands::streams::streams,
        ])
        .build(tauri::generate_context!())
        .expect("the Tauri application could not be built");
    app.run(|_, _| {});
}

/// Stops the devices the manager started, at once, waiting up to `SHUTDOWN_ON_EXIT` for each.
fn stop_own_devices(state: &AppState) {
    let stop = state
        .settings()
        .map(|settings| settings.stop_on_exit)
        .unwrap_or(true);
    let Ok(list) = state
        .service
        .call_as::<luz_api::types::devices::DeviceList>("devices.list", None)
    else {
        return;
    };
    let own: Vec<String> = list
        .devices
        .into_iter()
        .filter(|device| stop && device.started_by.as_deref() == Some(service::CLIENT_NAME))
        .filter(|device| device.state != luz_api::types::devices::DeviceState::Stopped)
        .map(|device| device.id)
        .collect();
    let timeout = SHUTDOWN_ON_EXIT.as_millis() as u64;
    std::thread::scope(|scope| {
        for id in &own {
            scope.spawn(move || {
                let params = serde_json::json!({ "device": id, "timeout_ms": timeout });
                let _ = state.service.call("devices.stop", Some(params));
            });
        }
    });
}
