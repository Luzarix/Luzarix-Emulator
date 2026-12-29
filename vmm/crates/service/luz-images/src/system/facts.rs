// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a system image and the vendor part of the base say of themselves (`build.prop`, SELinux, VINTF).

use std::collections::BTreeMap;

use crate::files::Files;

/// Text files of Android's partitions that are read here: a few kilobytes.
const TEXT_MAX: u64 = 1 << 20;

/// The text of the file at `path`; none when there is none.
pub fn text(files: &mut Files, path: &str) -> Result<Option<String>, String> {
    let data = files.read(path, TEXT_MAX);
    let data = data.map_err(|e| format!("/{path}: {e}"))?;
    Ok(data.map(|data| String::from_utf8_lossy(&data).into_owned()))
}

/// The lines `key=value` of a `build.prop`.
pub struct Props(BTreeMap<String, String>);

impl Props {
    pub fn of(text: &str) -> Props {
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        let pairs = lines.filter_map(|line| line.split_once('='));
        Props(
            pairs
                .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
                .collect(),
        )
    }

    /// The first of `keys` that is set.
    pub fn first(&self, keys: &[&str]) -> Option<&str> {
        let values = keys.iter().filter_map(|key| self.0.get(*key));
        values.map(String::as_str).find(|value| !value.is_empty())
    }
}

/// `17`, as a manifest writes a release; a preview's name (`CinnamonBun`) is none.
fn is_release(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    let number = |part: &&str| part.len() <= 4 && part.bytes().all(|b| b.is_ascii_digit());
    parts.len() <= 2 && parts.iter().all(|part| !part.is_empty() && number(part))
}

/// An Android release and its API level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub android: String,
    pub api_level: u32,
}

impl Release {
    pub fn of(props: &Props, part: &str) -> Option<Release> {
        let own = |name: &str| format!("ro.{part}.build.version.{name}");
        let (level, release) = (own("sdk"), own("release"));
        let level = props.first(&[&level, "ro.build.version.sdk"])?;
        let release = props.first(&[&release, "ro.build.version.release"])?;
        Some(Release {
            api_level: level.parse().ok().filter(|level| *level < 1000)?,
            android: is_release(release).then(|| release.to_string())?,
        })
    }
}

/// What the vendor part of the base needs of a system over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vendor {
    pub release: Release,
    /// The version of the SELinux rules it was built against (`202604`).
    pub policy: String,
    /// The level of its interfaces (VINTF `target-level`, `202604`).
    pub level: String,
}

impl Vendor {
    /// Reads the `vendor` partition.
    pub fn read(files: &mut Files) -> Result<Vendor, String> {
        let mut need = |path: &str| text(files, path)?.ok_or(format!("no /{path}"));
        let props = Props::of(&need("build.prop")?);
        let policy = need("etc/selinux/plat_sepolicy_vers.txt")?;
        let manifest = need("etc/vintf/manifest.xml")?;
        let level = manifest
            .split_once("target-level=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(level, _)| level.to_string());
        let version = |text: String| {
            let digits = |b: u8| b.is_ascii_digit() || b == b'.';
            let sound = !text.is_empty() && text.len() <= 16 && text.bytes().all(digits);
            sound.then_some(text)
        };
        Ok(Vendor {
            release: Release::of(&props, "vendor").ok_or("no Android version in /build.prop")?,
            policy: version(policy.trim().to_string()).ok_or("no version of its SELinux rules")?,
            level: level
                .and_then(version)
                .ok_or("no level of its interfaces")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_are_read_from_the_properties() {
        let text = "# begin\nro.system.build.version.sdk=37\nro.build.version.sdk=36\n\
                    ro.build.version.release=17\nempty=\n";
        let props = Props::of(text);
        let release = Release::of(&props, "system").unwrap();
        assert_eq!((release.android.as_str(), release.api_level), ("17", 37));
        assert_eq!(props.first(&["empty", "missing"]), None);
        for broken in ["sdk=x", "sdk=99999", "release=Baklava", "release=1.2.3"] {
            // Of two lines the later one counts.
            let props = Props::of(&format!("{text}ro.system.build.version.{broken}\n"));
            assert_eq!(Release::of(&props, "system"), None, "{broken}");
        }
    }
}
