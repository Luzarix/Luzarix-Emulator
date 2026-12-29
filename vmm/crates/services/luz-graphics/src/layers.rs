// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whose code the Vulkan loader puts into the graphics check and crosvm.
//!
//! Recorders and overlays (OBS Studio, Steam, RivaTuner) register an implicit layer, and the loader then loads their
//! library into every program that draws with Vulkan: here into the process of the virtual machine, between gfxstream
//! and the driver. They have nothing to show there, crosvm has no window, and a fault of theirs would end the device.
//!
//! Each such layer has to name a variable that switches it off. The loader's own filters (`VK_LOADER_LAYERS_DISABLE`)
//! would be shorter, but it does not read them in a program that runs as administrator.

use luz_platform::environment;
use serde_json::Value;

/// The graphics drivers' own: they say which card of a laptop a program gets.
const OF_DRIVERS: [&str; 2] = ["VK_LAYER_NV_optimus", "VK_LAYER_AMD_switchable_graphics"];

/// Switches the layers other programs registered off for this process and the ones it starts. Call it at the start of
/// `main`, while there is one thread. A variable that is set already stays as it is.
pub fn leave_out_foreign_layers() {
    for manifest in registered() {
        for (name, value) in switches(&manifest) {
            if std::env::var_os(&name).is_none() {
                environment::set(&name, &value);
            }
        }
    }
}

/// The manifests of the implicit layers of this computer and this user; one that cannot be read is no layer either.
#[cfg(windows)]
fn registered() -> Vec<String> {
    use luz_platform::registry::{Hive, value_names};
    const LAYERS: &str = r"SOFTWARE\Khronos\Vulkan\ImplicitLayers";
    [Hive::LocalMachine, Hive::CurrentUser]
        .into_iter()
        .flat_map(|hive| value_names(hive, LAYERS).unwrap_or_default())
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect()
}

#[cfg(not(windows))]
fn registered() -> Vec<String> {
    Vec::new()
}

/// The variables, with their values, that switch off the layers of `manifest`; none for a driver's own.
fn switches(manifest: &str) -> Vec<(String, String)> {
    let manifest: Value = serde_json::from_str(manifest).unwrap_or_default();
    let several = manifest["layers"].as_array().into_iter().flatten();
    let foreign = several.chain(manifest.get("layer")).filter(|layer| {
        let name = layer["name"].as_str().unwrap_or_default();
        !OF_DRIVERS.iter().any(|own| name.starts_with(own))
    });
    foreign
        .filter_map(|layer| layer["disable_environment"].as_object())
        .flatten()
        .filter(|(name, _)| !name.is_empty() && !name.contains(['=', '\0']))
        .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
        .filter(|(_, value)| !value.contains('\0'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layer(name: &str, variable: &str) -> Value {
        json!({"name": name, "disable_environment": {variable: "1"}})
    }

    #[test]
    fn a_recorders_layer_is_switched_off_by_its_own_variable() {
        let manifest = json!({"layer": layer("VK_LAYER_OBS_HOOK", "DISABLE_VULKAN_OBS_CAPTURE")});
        let expected = ("DISABLE_VULKAN_OBS_CAPTURE".to_owned(), "1".to_owned());
        assert_eq!(switches(&manifest.to_string()), [expected]);
    }

    #[test]
    fn the_drivers_layers_stay() {
        let manifest = json!({"layers": [
            layer("VK_LAYER_NV_optimus", "DISABLE_LAYER_NV_OPTIMUS_1"),
            layer("VK_LAYER_AMD_switchable_graphics_64", "DISABLE_LAYER_AMD_SWITCHABLE_GRAPHICS_1"),
            layer("VK_LAYER_VALVE_steam_overlay", "DISABLE_VK_LAYER_VALVE_steam_overlay_1"),
        ]});
        let names: Vec<String> = switches(&manifest.to_string())
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["DISABLE_VK_LAYER_VALVE_steam_overlay_1"]);
    }

    #[test]
    fn a_manifest_that_says_nothing_switches_nothing() {
        for text in [
            "",
            "{",
            "[]",
            r#"{"layer": {}}"#,
            r#"{"layer": {"disable_environment": {"": "1", "A=B": "1", "C": 1}}}"#,
        ] {
            assert!(switches(text).is_empty(), "{text}");
        }
    }
}
