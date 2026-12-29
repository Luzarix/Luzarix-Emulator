// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installs Microsoft's WebView2 runtime, which shows the Manager's window. Windows 11 has it; the setup calls this
//! where it is missing. Tauri's own step for it downloads without encryption and runs the file unchecked.

use super::microsoft::Installer;

const INSTALLER: Installer = Installer {
    url: "https://go.microsoft.com/fwlink/p/?LinkId=2124703",
    file_name: "MicrosoftEdgeWebview2Setup.exe",
    arguments: &["/silent", "/install"],
    // For this user alone when the setup has no administrator rights, as the rest of it.
    elevated: false,
};

/// Whether it is installed now.
pub fn install_webview2() -> bool {
    matches!(INSTALLER.run(), Ok(0))
}
