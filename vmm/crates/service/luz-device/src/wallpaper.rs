// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The device's wallpaper: a variant of the image's brand set, kept in the device's
//! `wallpaper.json`.
//!
//! A device gets a random one of the calm variants of the image's catalog (`<image>/wallpapers.json`) unless the spec names one;
//! every start picks the size drawn for the screen closest to the display. Android reads the choice as
//! `androidboot.hardware.color`: the default wallpaper is `default_wallpaper_<variant>_<W>x<H>`.

use std::cmp::Ordering;
use std::fs;
use std::path::Path;

use serde::Deserialize;

pub const CATALOG: &str = "wallpapers.json";
pub const STATE: &str = "wallpaper.json";
pub const BOOT_PROPERTY: &str = "androidboot.hardware.color";
/// Sizes whose aspect is within 4 % of the display's count as drawn for it.
const ASPECT_TOLERANCE: f64 = 0.04;

#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    variants: Vec<String>,
    /// Those that stay behind the icons of the home screen, for the random choice; none named: every variant.
    #[serde(default)]
    calm: Vec<String>,
    #[serde(default)]
    sizes: Vec<(u32, u32)>,
}

#[derive(Deserialize)]
struct Kept {
    variant: Option<String>,
}

/// The size of the same orientation drawn for the display: among sizes of about the display's aspect, the one
/// enlarged least (Android scales the wallpaper to fill the screen), then the closest aspect, then the smallest;
/// without such sizes, the closest aspect.
pub fn closest_size(sizes: &[(u32, u32)], width: u32, height: u32) -> Option<(u32, u32)> {
    let portrait = height >= width;
    let same: Vec<(u32, u32)> = sizes
        .iter()
        .copied()
        .filter(|(w, h)| (h >= w) == portrait)
        .collect();
    let pool = if same.is_empty() {
        sizes.to_vec()
    } else {
        same
    };
    let aspect = f64::from(height) / f64::from(width);
    let rank = |&(w, h): &(u32, u32)| {
        let mismatch = (f64::from(h) / f64::from(w) / aspect - 1.0).abs();
        let enlarged = (f64::from(width) / f64::from(w))
            .max(f64::from(height) / f64::from(h))
            .max(1.0);
        (
            mismatch > ASPECT_TOLERANCE,
            (enlarged * 100.0).round(),
            mismatch,
            u64::from(w) * u64::from(h),
        )
    };
    pool.into_iter().min_by(|a, b| {
        let (ra, rb) = (rank(a), rank(b));
        ra.0.cmp(&rb.0)
            .then(ra.1.partial_cmp(&rb.1).unwrap_or(Ordering::Equal))
            .then(ra.2.partial_cmp(&rb.2).unwrap_or(Ordering::Equal))
            .then(ra.3.cmp(&rb.3))
    })
}

/// The device's variant: the requested one, else the one kept in `wallpaper.json`, else a random one of `calm`.
pub fn variant(
    device_dir: &Path,
    variants: &[String],
    calm: &[String],
    requested: &str,
) -> Option<String> {
    let state = device_dir.join(STATE);
    let kept = fs::read_to_string(&state)
        .ok()
        .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
        .and_then(|kept| kept.variant);
    let chosen = if variants.iter().any(|v| v == requested) {
        requested.to_string()
    } else if let Some(kept) = kept.as_ref().filter(|kept| variants.contains(kept)) {
        kept.clone()
    } else {
        let offered: Vec<&String> = calm.iter().filter(|v| variants.contains(v)).collect();
        let from = if offered.is_empty() {
            variants.iter().collect()
        } else {
            offered
        };
        (*from.get(random_index(from.len()))?).clone()
    };
    if kept.as_deref() != Some(chosen.as_str()) {
        let text = format!(
            "{{\"variant\": {}}}\n",
            serde_json::Value::from(chosen.as_str())
        );
        let _ = fs::write(&state, text);
    }
    Some(chosen)
}

fn random_index(count: usize) -> usize {
    let mut bytes = [0u8; 8];
    if count == 0 || getrandom::fill(&mut bytes).is_err() {
        return 0;
    }
    (u64::from_le_bytes(bytes) % count as u64) as usize
}

/// `(androidboot.hardware.color, <variant>_<W>x<H>)` for the device, or `None` for an image without a brand set.
pub fn boot_property(
    device_dir: &Path,
    image_dir: &Path,
    width: u32,
    height: u32,
    requested: &str,
) -> Option<(String, String)> {
    let text = fs::read_to_string(image_dir.join(CATALOG)).ok()?;
    let catalog: Catalog = serde_json::from_str(&text).ok()?;
    if catalog.variants.is_empty() || catalog.sizes.is_empty() {
        return None;
    }
    let name = variant(device_dir, &catalog.variants, &catalog.calm, requested)?;
    let (w, h) = closest_size(&catalog.sizes, width, height)?;
    Some((BOOT_PROPERTY.into(), format!("{name}_{w}x{h}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_size_drawn_for_the_display() {
        let sizes = [
            (720, 1280),
            (720, 1600),
            (1080, 1920),
            (1080, 2400),
            (1440, 3120),
            (1600, 2560),
            (2560, 1600),
        ];
        let closest = |width, height| closest_size(&sizes, width, height).unwrap();
        assert_eq!(closest(720, 1280), (720, 1280));
        assert_eq!(closest(1080, 1920), (1080, 1920));
        assert_eq!(closest(1080, 2400), (1080, 2400));
        assert_eq!(
            closest(1440, 3200),
            (1440, 3120),
            "20:9 is closest to 19.5:9"
        );
        assert_eq!(closest(540, 960), (720, 1280), "the same aspect, larger");
        assert_eq!(closest(2560, 1600), (2560, 1600), "a landscape tablet");
        assert_eq!(closest_size(&[], 720, 1280), None);
    }

    #[test]
    fn keeps_the_variant_of_the_device() {
        let dir = std::env::temp_dir().join(format!("luz-wallpaper-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let variants = vec!["aurora".to_string(), "dunes".to_string()];
        let calm = vec!["aurora".to_string()];
        for _ in 0..16 {
            assert_eq!(variant(&dir, &variants, &calm, "").unwrap(), "aurora");
            fs::remove_file(dir.join(STATE)).unwrap();
        }
        let first = variant(&dir, &variants, &[], "").unwrap();
        assert_eq!(variant(&dir, &variants, &calm, "").unwrap(), first);
        assert_eq!(variant(&dir, &variants, &calm, "dunes").unwrap(), "dunes");
        assert_eq!(
            fs::read_to_string(dir.join(STATE)).unwrap(),
            "{\"variant\": \"dunes\"}\n"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
