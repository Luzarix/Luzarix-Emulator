// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzarix-agentd layers`: the device's layers under `product` and `system_ext` (ADR 0012), run once by init
//! before `system_server` starts (`luzarix-agent.rc`). The runtime attaches every layer as a read-only disk after
//! the OS disk and puts their count in `ro.boot.luzarix.layers`; a layer is an erofs image with `product/` and
//! `system_ext/` trees. This mounts the layers and names each partition's overlay in `ro.luzarix.layers.<partition>`
//! (`lowerdir=…`, the last layer on top); init mounts the overlays itself: overlayfs opens the real files with its
//! mounter's credentials, and every domain may use init's file descriptors, not the agent's. What else a layer asks
//! the device to do is `setup.rs` (ADR 0033).

use std::fs;
use std::path::Path;

use crate::ops::run;

const COUNT_PROPERTY: &str = "ro.boot.luzarix.layers";
pub const ROOT: &str = "/mnt/luzarix/layers";
const PARTITIONS: [&str; 2] = ["product", "system_ext"];

/// Read-only virtio disks (`vdb`, `vdc`, …) in name order: the layers, as the runtime attached them.
fn read_only_disks() -> Vec<String> {
    let mut disks: Vec<String> = fs::read_dir("/sys/block")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("vd"))
        .filter(|name| fs::read_to_string(format!("/sys/block/{name}/ro")).is_ok_and(|ro| ro.trim() == "1"))
        .collect();
    disks.sort();
    disks
}

/// The overlay options of `partition`: the layers that carry it, top first, then the partition itself.
pub fn lower_dirs(layer_roots: &[String], partition: &str) -> Option<String> {
    let mut lowers: Vec<String> = layer_roots
        .iter()
        .rev()
        .map(|root| format!("{root}/{partition}"))
        .filter(|dir| Path::new(dir).is_dir())
        .collect();
    if lowers.is_empty() {
        return None;
    }
    lowers.push(format!("/{partition}"));
    Some(format!("lowerdir={}", lowers.join(":")))
}

fn mount_all(count: usize) -> Result<Vec<String>, String> {
    let disks = read_only_disks();
    if disks.len() < count {
        return Err(format!("{count} layers announced, {} read-only disks found", disks.len()));
    }
    let mut roots = Vec::new();
    for (index, disk) in disks.iter().take(count).enumerate() {
        let root = format!("{ROOT}/{index}");
        fs::create_dir_all(&root).map_err(|e| format!("{root}: {e}"))?;
        run("/system/bin/mount", &["-t", "erofs", "-o", "ro", &format!("/dev/block/{disk}"), &root])
            .map_err(|(_, e)| e)?;
        roots.push(root);
    }
    crate::setup::properties(&roots);
    let mut named = Vec::new();
    for partition in PARTITIONS {
        if let Some(options) = lower_dirs(&roots, partition) {
            run("/system/bin/setprop", &[&format!("ro.luzarix.layers.{partition}"), &options]).map_err(|(_, e)| e)?;
            named.push(partition.to_owned());
        }
    }
    Ok(named)
}

/// The subcommand: exit status 0 when every layer is in place (or the device has none).
pub fn cli() -> i32 {
    let count: usize = run("/system/bin/getprop", &[COUNT_PROPERTY]).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    if count == 0 {
        return 0;
    }
    match mount_all(count) {
        Ok(partitions) => {
            eprintln!("luzarix-agentd: {count} layers for {}", partitions.join(", "));
            0
        }
        Err(error) => {
            eprintln!("luzarix-agentd: layers: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_layers_come_top_first_and_skip_missing_trees() {
        let base = std::env::temp_dir().join(format!("agent-layers-{}", std::process::id()));
        for (layer, part) in [("0", "product"), ("1", "product"), ("1", "system_ext")] {
            fs::create_dir_all(base.join(layer).join(part)).unwrap();
        }
        let roots: Vec<String> = ["0", "1"].iter().map(|l| base.join(l).to_string_lossy().into_owned()).collect();
        let product = lower_dirs(&roots, "product").unwrap();
        assert!(product.starts_with("lowerdir=") && product.ends_with(":/product"));
        assert!(product.find("/1/product").unwrap() < product.find("/0/product").unwrap());
        assert!(lower_dirs(&roots, "system_ext").unwrap().ends_with("/1/system_ext:/system_ext"));
        assert!(lower_dirs(&roots[..1], "system_ext").is_none());
        fs::remove_dir_all(base).unwrap();
    }
}
