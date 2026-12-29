// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a recipe may set (ADR 0033, "the boundary"): properties are an allowlist, and nothing in it names the hardware
//! or the identity of a device.

const PROPERTIES: [&str; 5] = ["persist.", "debug.", "log.tag.", "dalvik.vm.", "ro.config."];
/// Names of allowed groups that are the board's: its graphics, radio, ADB and its own properties.
const BOARD: [&str; 9] = [
    "persist.luzarix.",
    "debug.luzarix.",
    "persist.vendor.",
    "persist.radio.",
    "persist.adb.",
    "persist.service.adb.",
    "persist.sys.usb.",
    "debug.renderengine.",
    "debug.hwui.",
];
/// Words that say what a device is or which one it is.
const IDENTITY: [&str; 17] = [
    "product",
    "build",
    "fingerprint",
    "model",
    "brand",
    "manufacturer",
    "hardware",
    "serial",
    "serialno",
    "imei",
    "meid",
    "qemu",
    "emulator",
    "boot",
    "bootloader",
    "stable_secret",
    "device_id",
];
/// Android keeps 91 characters of a property.
const PROPERTY_MAX: usize = 91;
const SETTING_MAX: usize = 256;
/// Settings with a value of its own in every device.
const OWN_SETTINGS: [&str; 4] = [
    "android_id",
    "bluetooth_address",
    "advertising_id",
    "wifi_mac_address",
];

fn plain_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    !name.is_empty() && name.len() <= 128 && name.chars().all(plain)
}

fn value(value: &str, max: usize) -> Result<(), String> {
    if value.len() > max {
        return Err(format!("the value has more than {max} bytes"));
    }
    if value.chars().any(char::is_control) {
        return Err("the value has line breaks or other control characters".into());
    }
    Ok(())
}

/// Whether a recipe may set the property `name` to `text`.
pub fn property(name: &str, text: &str) -> Result<(), String> {
    if !PROPERTIES.iter().any(|group| name.starts_with(group)) {
        return Err(format!(
            "`{name}` describes the image or the board and stays as it is; a recipe can set {}",
            PROPERTIES.map(|group| format!("{group}*")).join(", ")
        ));
    }
    if !plain_name(name) || name.ends_with('.') || name.contains("..") {
        return Err(format!("`{name}` is not a name of a property"));
    }
    let identity = !name.starts_with("log.tag.")
        && name
            .split('.')
            .any(|word| IDENTITY.contains(&word.to_ascii_lowercase().as_str()));
    if identity || BOARD.iter().any(|group| name.starts_with(group)) {
        return Err(format!("`{name}` belongs to the board or to one device"));
    }
    value(text, PROPERTY_MAX)
}

/// Whether a recipe may set the Android setting `name` to `text`.
pub fn setting(name: &str, text: &str) -> Result<(), String> {
    if !plain_name(name) {
        return Err(format!("`{name}` is not a name of a setting"));
    }
    if OWN_SETTINGS.contains(&name) {
        return Err(format!("every device has a `{name}` of its own"));
    }
    if text.is_empty() {
        return Err("the value is empty".into());
    }
    value(text, SETTING_MAX)
}

/// Whether a recipe may carry the app `package`.
pub fn package(package: &str) -> Result<(), String> {
    if !plain_name(package) || package.starts_with(['.', '-']) || !package.contains('.') {
        return Err(format!("`{package}` is not a name of an app"));
    }
    if package.starts_with("com.google.") || package == "com.android.vending" {
        return Err(format!(
            "`{package}` is an app of Google; add a package of Google services you have with `luzctl layers add`"
        ));
    }
    if package.starts_with("com.luzarix.") {
        return Err(format!("`{package}` belongs to the board"));
    }
    Ok(())
}

/// Apps of the image without which a device does not start or cannot be used, by folder.
const NEEDED: [&str; 12] = [
    "systemui",
    "settings",
    "settingsintelligence",
    "launcher3",
    "launcher3quickstep",
    "provision",
    "webview",
    "modulemetadata",
    "carrierconfig",
    "qualifiednetworksservice",
    "storagemanager",
    "wallpapercropper",
];

/// Whether a device can do without the app in `folder` (`product/app/Calendar`).
pub fn removable(folder: &str) -> Result<(), String> {
    let name = folder.rsplit('/').next().unwrap_or(folder);
    if NEEDED.contains(&name.to_ascii_lowercase().as_str()) || super::paths::own(name) {
        return Err(format!("a device does not work without `{name}`"));
    }
    Ok(())
}

/// Whether the XML file `text` of `etc/permissions` or `etc/sysconfig` declares only what an emulator may: Google's
/// features are how apps recognise Google's phones.
pub fn features(text: &str) -> Result<(), String> {
    let document =
        roxmltree::Document::parse(text).map_err(|e| format!("the XML cannot be read: {e}"))?;
    let google = document
        .descendants()
        .filter(|node| node.has_tag_name("feature"))
        .filter_map(|node| node.attribute("name"))
        .find(|name| name.starts_with("com.google."));
    match google {
        Some(name) => Err(format!(
            "the feature `{name}` says that the device is one of Google's"
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_of_the_board_and_the_image_are_refused() {
        for name in [
            "persist.sys.timezone",
            "debug.layout",
            "log.tag.ProductModel",
            "log.tag.product",
            "dalvik.vm.heapsize",
            "ro.config.ringtone",
        ] {
            assert_eq!(property(name, "x"), Ok(()), "{name}");
        }
        for name in [
            "ro.product.model",
            "ro.product.vendor.brand",
            "ro.build.tags",
            "ro.build.fingerprint",
            "ro.debuggable",
            "ro.boot.hardware",
            "ro.hardware",
            "ro.kernel.qemu",
            "sys.boot_completed",
            "persist.product.model",
            "persist.sys.Fingerprint",
            "persist.luzarix.x",
            "persist.netd.stable_secret",
            "persist.sys.usb.config",
            "ro.config.build.type",
            "debug.",
            "debug..x",
            "debug.a b",
            "",
        ] {
            assert!(property(name, "x").is_err(), "{name}");
        }
        assert!(property("debug.x", &"y".repeat(92)).is_err());
        assert!(property("debug.x", "a\nro.product.model=b").is_err());
    }

    #[test]
    fn settings_of_one_device_are_refused() {
        assert_eq!(setting("font_scale", "1.15"), Ok(()));
        for (name, text) in [
            ("android_id", "0123456789abcdef"),
            ("font_scale", ""),
            ("font scale", "1"),
            ("a", "b\0c"),
        ] {
            assert!(setting(name, text).is_err(), "{name}");
        }
    }

    #[test]
    fn apps_and_features_of_google_are_refused() {
        assert_eq!(package("org.example.notes"), Ok(()));
        for name in [
            "com.google.android.gms",
            "com.android.vending",
            "notes",
            "../x.y",
            "",
        ] {
            assert!(package(name).is_err(), "{name}");
        }
        let xml = |name: &str| format!("<permissions><feature name=\"{name}\"/></permissions>");
        assert_eq!(features(&xml("org.example.kiosk")), Ok(()));
        assert!(features(&xml("com.google.android.feature.PIXEL_EXPERIENCE")).is_err());
        assert!(features("<permissions>").is_err());
        // Entities could make a small file large: a document type is refused as a whole.
        assert!(features("<!DOCTYPE a [<!ENTITY b \"c\">]><a>&b;</a>").is_err());
        assert!(removable("product/app/Calendar").is_ok());
        assert!(removable("system_ext/priv-app/SystemUI").is_err());
        assert!(removable("product/priv-app/LuzarixIme").is_err());
    }
}
