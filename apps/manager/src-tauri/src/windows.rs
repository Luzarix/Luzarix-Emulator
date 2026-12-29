// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The application's windows: the manager (`main`, from the configuration) and one window per device.
//! Every web view of the process shares one WebView2 browser, so they all get the same options.

use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder, Wry};

/// Development only: `LUZARIX_MANAGER_DEBUG_PORT=<port>` opens the web views to DevTools clients
/// (tests drive the interface through it).
const DEBUG_PORT_ENV: &str = "LUZARIX_MANAGER_DEBUG_PORT";
/// Development only, with the port: more WebView2 options a test needs (an elevated test on a desktop of its own
/// has to keep the browser from restarting itself without the elevation, on the user's desktop).
const DEBUG_ARGS_ENV: &str = "LUZARIX_MANAGER_DEBUG_ARGS";
/// WebView2 options Tauri uses by default; ours are added to them.
const DEFAULT_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

fn browser_args() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let port: u16 = std::env::var(DEBUG_PORT_ENV).ok()?.parse().ok()?;
    let extra = std::env::var(DEBUG_ARGS_ENV).unwrap_or_default();
    Some(format!("{DEFAULT_BROWSER_ARGS} --remote-debugging-port={port} {extra}").trim_end().to_owned())
}

fn with_options<'a>(builder: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    match browser_args() {
        Some(args) => builder.additional_browser_args(&args),
        None => builder,
    }
}

/// The manager window, as `tauri.conf.json` describes it.
pub fn open_main(app: &AppHandle) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .unwrap_or_default();
    with_options(WebviewWindowBuilder::from_config(app, &config)?).build()?;
    Ok(())
}

/// Label of a device's window; the page shows that device (`src/app/app.tsx`).
pub fn device_label(id: &str) -> String {
    format!("device-{id}")
}

/// A builder for a device window, with the icon of a device (the caller sets its title and size).
pub fn device_window<'a>(
    app: &'a AppHandle,
    label: &str,
    url: WebviewUrl,
) -> tauri::Result<WebviewWindowBuilder<'a, Wry, AppHandle>> {
    with_options(WebviewWindowBuilder::new(app, label, url)).icon(tauri::include_image!("icons/device.png"))
}
