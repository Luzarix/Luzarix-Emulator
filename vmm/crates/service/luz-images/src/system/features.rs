// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the image made of a system and a base can do (`android.features`, `docs/packs.md`): a feature of the base
//! stays only when the part of ours that gives it is in the result.

/// The agent of this project is in the image.
pub const AGENT: &str = "agent";
const PRODUCT: &str = "product";
const VENDOR: &str = "vendor";
const AGENT_FILE: (&str, &str) = (PRODUCT, "bin/luzarix-agentd");

/// Every feature with the files that make it: partition and path.
const PARTS: [(&str, &[(&str, &str)]); 7] = [
    (
        "layers",
        &[AGENT_FILE, (PRODUCT, "etc/init/luzarix-agent.rc")],
    ),
    ("layer_setup", &[AGENT_FILE]),
    (
        "root_switch",
        &[AGENT_FILE, (PRODUCT, "etc/init/luzarix-root.rc")],
    ),
    ("guest_vulkan", &[(VENDOR, "etc/init/luzarix-vulkan.rc")]),
    // The SELinux rules of the next two come with our `product`: Android may lay its files over the camera's, and the codec
    // service may talk to this computer (ADR 0038, 0041).
    (
        "camera_source",
        &[AGENT_FILE, (VENDOR, "etc/init/luzarix-camera.rc")],
    ),
    (
        "video_decoding",
        &[AGENT_FILE, (VENDOR, "etc/init/luzarix-video.rc")],
    ),
    (
        "resting_frame_signal",
        &[(VENDOR, "etc/init/luzarix-composer.rc")],
    ),
];

/// The features of the result; `has` tells whether a file is in a partition of it.
pub fn found(
    base: &[String],
    has: &mut dyn FnMut(&str, &str) -> Result<bool, String>,
) -> Result<Vec<String>, String> {
    let mut features = Vec::new();
    if has(AGENT_FILE.0, AGENT_FILE.1)? {
        features.push(AGENT.to_string());
    }
    for (feature, files) in PARTS {
        let mut stays = base.iter().any(|f| f == feature);
        for (partition, path) in files {
            stays = stays && has(partition, path)?;
        }
        if stays {
            features.push(feature.to_string());
        }
    }
    Ok(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_stays_with_its_files() {
        let base: Vec<String> = [
            "layers",
            "guest_vulkan",
            "camera_source",
            "video_decoding",
            "resting_frame_signal",
            "later",
        ]
        .map(String::from)
        .into();
        let mut vendor_only = |partition: &str, _: &str| Ok(partition == VENDOR);
        assert_eq!(
            found(&base, &mut vendor_only).unwrap(),
            ["guest_vulkan", "resting_frame_signal"]
        );
        let mut all = |_: &str, _: &str| Ok(true);
        assert_eq!(
            found(&base, &mut all).unwrap(),
            [
                "agent",
                "layers",
                "guest_vulkan",
                "camera_source",
                "video_decoding",
                "resting_frame_signal"
            ],
            "not what the base does not have, not what nobody knows"
        );
        let mut broken = |_: &str, _: &str| Err("damaged".to_string());
        assert!(found(&base, &mut broken).is_err());
    }
}
