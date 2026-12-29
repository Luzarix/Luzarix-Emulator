// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The privileged-permission allowlist of a layer's partition, completed: Android stops `system_server` when a
//! privileged app requests a privileged permission its partition's `privapp-permissions` files do not name
//! (`ro.control_privapp_permissions=enforce`). Packages lag behind their apps, so every permission a `priv-app`
//! requests and the package's files do not name (allowed or denied) is allowed in [`FILE`] (ADR 0012).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::apk;

/// The file the layer adds to `<partition>/etc/permissions`.
pub const FILE: &str = "privapp-permissions-luzarix-layer.xml";

/// The apps of one partition and what the completion added.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Completion {
    /// Every app of the partition (`app` and `priv-app`), by package name.
    pub packages: BTreeSet<String>,
    /// Package → permissions added to the allowlist.
    pub added: BTreeMap<String, Vec<String>>,
}

/// Permissions the partition's XML files name per package (`permission` and `deny-permission`); [`FILE`] of an earlier
/// completion is left out, as it is written again whole (a refreshed layer comes from a layer's tree, ADR 0016).
fn named(permissions_dir: &Path) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let Ok(entries) = fs::read_dir(permissions_dir) else {
        return Ok(found);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "xml")
            || path.file_name().is_some_and(|n| n == FILE)
        {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let document =
            roxmltree::Document::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for node in document
            .descendants()
            .filter(|n| n.has_tag_name("privapp-permissions"))
        {
            let Some(package) = node.attribute("package") else {
                continue;
            };
            let names = node
                .children()
                .filter(|c| c.has_tag_name("permission") || c.has_tag_name("deny-permission"))
                .filter_map(|c| c.attribute("name"));
            found
                .entry(package.to_string())
                .or_default()
                .extend(names.map(str::to_string));
        }
    }
    Ok(found)
}

fn apks(folder: &Path) -> Vec<std::path::PathBuf> {
    let mut found: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|app| fs::read_dir(app.path()).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "apk"))
        .collect();
    found.sort();
    found
}

fn render(added: &BTreeMap<String, Vec<String>>) -> String {
    let mut text = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    text.push_str("<!-- Added with the layer: privileged permissions its apps request that the package's own\n");
    text.push_str(
        "     allowlist does not name (Luzarix Emulator, ADR 0012). -->\n<permissions>\n",
    );
    for (package, names) in added {
        text.push_str(&format!(
            "    <privapp-permissions package=\"{package}\">\n"
        ));
        for name in names {
            text.push_str(&format!("        <permission name=\"{name}\"/>\n"));
        }
        text.push_str("    </privapp-permissions>\n");
    }
    text.push_str("</permissions>\n");
    text
}

/// Completes the allowlist of the partition tree `root` (`priv-app/`, `app/`, `etc/permissions/`).
pub fn complete(root: &Path) -> Result<Completion, String> {
    let permissions_dir = root.join("etc").join("permissions");
    let named = named(&permissions_dir)?;
    let mut completion = Completion::default();
    for path in apks(&root.join("app")) {
        completion.packages.insert(apk::read(&path)?.package);
    }
    for path in apks(&root.join("priv-app")) {
        let manifest = apk::read(&path)?;
        let known = named.get(&manifest.package);
        let missing: BTreeSet<String> = manifest
            .permissions
            .into_iter()
            .filter(|p| known.is_none_or(|k| !k.contains(p)))
            .filter(|p| {
                p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._".contains(c))
            })
            .collect();
        if !missing.is_empty() {
            // An app's base APK and its splits each request their own permissions: they add up.
            let added = completion
                .added
                .entry(manifest.package.clone())
                .or_default();
            added.extend(missing);
            added.sort();
            added.dedup();
        }
        completion.packages.insert(manifest.package);
    }
    let _ = fs::remove_file(permissions_dir.join(FILE));
    if !completion.added.is_empty() {
        fs::create_dir_all(&permissions_dir).map_err(|e| e.to_string())?;
        fs::write(permissions_dir.join(FILE), render(&completion.added))
            .map_err(|e| e.to_string())?;
    }
    Ok(completion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_permissions_are_read_per_package() {
        let dir = std::env::temp_dir().join(format!("luz-allowlist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("a.xml"),
            r#"<permissions><privapp-permissions package="com.a"><permission name="P1"/>
               <deny-permission name="P2"/></privapp-permissions></permissions>"#,
        )
        .unwrap();
        fs::write(dir.join("notes.txt"), "not xml").unwrap();
        // An earlier completion's file is written again whole: what it named counts as missing.
        fs::write(
            dir.join(FILE),
            r#"<permissions><privapp-permissions package="com.a"><permission name="P3"/>
               </privapp-permissions></permissions>"#,
        )
        .unwrap();
        let found = named(&dir).unwrap();
        assert_eq!(
            found["com.a"],
            BTreeSet::from(["P1".to_string(), "P2".to_string()])
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_added_file_names_each_permission() {
        let added = BTreeMap::from([(
            "com.a".to_string(),
            vec!["android.permission.X".to_string()],
        )]);
        let text = render(&added);
        let document = roxmltree::Document::parse(&text).unwrap();
        let permission = document
            .descendants()
            .find(|n| n.has_tag_name("permission"))
            .unwrap();
        assert_eq!(permission.attribute("name"), Some("android.permission.X"));
    }
}
