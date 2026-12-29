// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Why gfxstream does not run on a GPU: Vulkan below 1.1, or a rule of `data/gpu_drivers.json`.

use serde::Deserialize;

use crate::gpu::{Gpu, VK_API_1_1, version_text};

const DRIVERS: &str = include_str!("../data/gpu_drivers.json");

/// A rule matches when every member it has matches; a rule without members matches nothing.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rule {
    pub vendor_id: Option<u32>,
    pub device_ids: Option<Vec<u32>>,
    /// `VkDriverId`.
    pub driver_id: Option<u32>,
    /// Case is ignored.
    pub name_contains: Option<String>,
    /// Dotted numbers, compared with the driver text.
    pub driver_below: Option<String>,
    pub issue: String,
}

#[derive(Default, Deserialize)]
struct Drivers {
    rules: Vec<Rule>,
}

/// The rules this runtime ships.
pub fn shipped() -> Vec<Rule> {
    serde_json::from_str::<Drivers>(DRIVERS)
        .unwrap_or_default()
        .rules
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(u64::MAX))
        .collect()
}

fn matches(rule: &Rule, gpu: &Gpu) -> bool {
    let checks = [
        rule.vendor_id.map(|id| gpu.vendor_id == id),
        rule.device_ids
            .as_ref()
            .map(|ids| ids.contains(&gpu.device_id)),
        rule.driver_id.map(|id| gpu.driver_id == id),
        rule.name_contains
            .as_ref()
            .map(|part| gpu.name.to_lowercase().contains(&part.to_lowercase())),
        rule.driver_below
            .as_ref()
            .map(|below| numbers(&gpu.driver) < numbers(below)),
    ];
    checks.iter().any(Option::is_some) && checks.iter().all(|check| *check != Some(false))
}

/// Why gfxstream does not run on `gpu`, or `None`.
pub fn known_issue(gpu: &Gpu, rules: &[Rule]) -> Option<String> {
    if gpu.api < VK_API_1_1 {
        let version = version_text(gpu.api);
        return Some(format!(
            "Vulkan {version} is older than 1.1, which the GPU path needs"
        ));
    }
    rules
        .iter()
        .find(|rule| matches(rule, gpu))
        .map(|rule| rule.issue.clone())
}
