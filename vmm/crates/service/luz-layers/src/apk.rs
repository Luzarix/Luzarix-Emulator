// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a layer needs of an APK, from its binary `AndroidManifest.xml` (Android's `ResXMLTree`: a string pool, then
//! element chunks with typed attributes). The file is somebody else's: every offset is checked, and what it unpacks to
//! is bounded.

use std::fs::File;
use std::io::Read;
use std::path::Path;

const STRING_POOL: u16 = 0x0001;
const RESOURCE_MAP: u16 = 0x0180;
const START_ELEMENT: u16 = 0x0102;
const UTF8_FLAG: u32 = 0x100;
/// Resource ids of the attributes `android:name`, `minSdkVersion`, `targetSdkVersion`, `versionName`.
const NAME: u32 = 0x0101_0003;
const MIN_SDK: u32 = 0x0101_020c;
const TARGET_SDK: u32 = 0x0101_0270;
const VERSION_NAME: u32 = 0x0101_021c;
const TYPE_STRING: u8 = 0x03;
const TYPE_INT_DEC: u8 = 0x10;
const TYPE_INT_HEX: u8 = 0x11;
const NO_INDEX: u32 = u32::MAX;
const ATTRIBUTE_SIZE: usize = 20;
/// A manifest unpacks to at most this much; the largest known ones have a few hundred KiB.
const MANIFEST_MAX: u64 = 4 << 20;
/// The strings of a pool may share bytes, so together they can be longer than the file.
const STRINGS_MAX: usize = 32 << 20;
const PERMISSIONS_MAX: usize = 4096;
const PERMISSION_NAME_MAX: usize = 256;

/// What the layer needs from an APK's manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    pub package: String,
    pub permissions: Vec<String>,
    pub version_name: String,
    /// 0: the manifest does not say, or names an unreleased Android.
    pub min_sdk: u32,
    pub target_sdk: u32,
    /// The name of the split; `None` for a base APK.
    pub split: Option<String>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// One string of a pool: UTF-8 (two lengths, then bytes) or UTF-16 (a length, then units).
fn pool_string(data: &[u8], at: usize, utf8: bool) -> Option<String> {
    if utf8 {
        let skip = if data.get(at)? & 0x80 != 0 { 2 } else { 1 };
        let mut pos = at + skip;
        let mut len = usize::from(*data.get(pos)?);
        if len & 0x80 != 0 {
            len = ((len & 0x7f) << 8) | usize::from(*data.get(pos + 1)?);
            pos += 1;
        }
        let bytes = data.get(pos + 1..pos + 1 + len)?;
        return Some(String::from_utf8_lossy(bytes).into_owned());
    }
    let mut len = usize::from(u16_at(data, at)?);
    let mut pos = at + 2;
    if len & 0x8000 != 0 {
        len = ((len & 0x7fff) << 16) | usize::from(u16_at(data, pos)?);
        pos += 2;
    }
    let units: Vec<u16> = data
        .get(pos..pos.checked_add(len.checked_mul(2)?)?)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    String::from_utf16(&units).ok()
}

fn string_pool(data: &[u8], chunk: usize) -> Option<Vec<String>> {
    let count = u32_at(data, chunk + 8)? as usize;
    let utf8 = u32_at(data, chunk + 16)? & UTF8_FLAG != 0;
    let strings = chunk + u32_at(data, chunk + 20)? as usize;
    let offsets = chunk + usize::from(u16_at(data, chunk + 2)?);
    let (mut found, mut total) = (Vec::new(), 0);
    for i in 0..count {
        let at = strings + u32_at(data, offsets + i * 4)? as usize;
        let string = pool_string(data, at, utf8)?;
        total += string.len();
        if total > STRINGS_MAX {
            return None;
        }
        found.push(string);
    }
    Some(found)
}

/// One attribute of an element: its name, the resource id of the name, its text and its number.
struct Attribute<'a> {
    name: &'a str,
    id: u32,
    text: &'a str,
    number: Option<u32>,
}

/// An element: its name and attributes.
struct Element<'a> {
    name: &'a str,
    attributes: Vec<Attribute<'a>>,
}

impl<'a> Element<'a> {
    fn read(data: &[u8], chunk: usize, strings: &'a [String], ids: &[u32]) -> Option<Element<'a>> {
        let string = |index: u32| strings.get(index as usize).map(String::as_str);
        let ext = chunk + usize::from(u16_at(data, chunk + 2)?);
        let start = ext + usize::from(u16_at(data, ext + 8)?);
        let size = usize::from(u16_at(data, ext + 10)?);
        let count = usize::from(u16_at(data, ext + 12)?);
        if count > 0 && size < ATTRIBUTE_SIZE {
            return None;
        }
        let mut attributes = Vec::new();
        for at in (0..count).map(|i| start + i * size) {
            let name = u32_at(data, at + 4)?;
            let raw = u32_at(data, at + 8)?;
            let kind = *data.get(at + 15)?;
            let value = u32_at(data, at + 16)?;
            let text = match (raw, kind) {
                (NO_INDEX, TYPE_STRING) => string(value),
                (NO_INDEX, _) => None,
                (raw, _) => string(raw),
            };
            attributes.push(Attribute {
                name: string(name).unwrap_or_default(),
                id: ids.get(name as usize).copied().unwrap_or(0),
                text: text.unwrap_or_default(),
                number: [TYPE_INT_DEC, TYPE_INT_HEX]
                    .contains(&kind)
                    .then_some(value),
            });
        }
        let name = string(u32_at(data, ext + 4)?)?;
        Some(Element { name, attributes })
    }

    fn named(&self, name: &str) -> Option<&Attribute<'a>> {
        self.attributes.iter().find(|a| a.name == name)
    }

    fn of_android(&self, id: u32, name: &str) -> Option<&Attribute<'a>> {
        self.attributes
            .iter()
            .find(|a| a.id == id || a.name == name)
    }
}

impl Manifest {
    fn take(&mut self, element: &Element) {
        let number = |id, name| element.of_android(id, name).and_then(|a| a.number);
        match element.name {
            "manifest" => {
                if let Some(package) = element.named("package") {
                    self.package = package.text.to_string();
                }
                self.split = element.named("split").map(|a| a.text.to_string());
                if let Some(version) = element.of_android(VERSION_NAME, "versionName") {
                    self.version_name = version.text.chars().take(64).collect();
                }
            }
            "uses-sdk" => {
                self.min_sdk = number(MIN_SDK, "minSdkVersion").unwrap_or(0);
                self.target_sdk = number(TARGET_SDK, "targetSdkVersion").unwrap_or(self.min_sdk);
            }
            "uses-permission" | "uses-permission-sdk-23" => {
                let name = element.of_android(NAME, "name").map_or("", |a| a.text);
                let fits = !name.is_empty() && name.len() <= PERMISSION_NAME_MAX;
                if fits && self.permissions.len() < PERMISSIONS_MAX {
                    self.permissions.push(name.to_string());
                }
            }
            _ => {}
        }
    }
}

/// Parses a binary manifest.
pub fn parse(data: &[u8]) -> Option<Manifest> {
    let mut pos = usize::from(u16_at(data, 2)?);
    let (mut strings, mut ids) = (Vec::new(), Vec::new());
    let mut manifest = Manifest::default();
    while pos + 8 <= data.len() {
        let kind = u16_at(data, pos)?;
        let size = u32_at(data, pos + 4)? as usize;
        match kind {
            // The first one: a file of nothing but pools would be read again and again.
            STRING_POOL if strings.is_empty() => strings = string_pool(data, pos)?,
            RESOURCE_MAP => {
                ids = (8..size)
                    .step_by(4)
                    .map(|o| u32_at(data, pos + o))
                    .collect::<Option<_>>()?
            }
            START_ELEMENT => manifest.take(&Element::read(data, pos, &strings, &ids)?),
            _ => {}
        }
        if size < 8 {
            return None;
        }
        pos += size;
    }
    (!manifest.package.is_empty()).then_some(manifest)
}

/// Reads the manifest of the APK at `path`.
pub fn read(path: &Path) -> Result<Manifest, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))?;
    manifest(&mut archive).map_err(|e| format!("{}: {e}", path.display()))
}

/// The manifest of an opened APK.
pub fn manifest(archive: &mut zip::ZipArchive<File>) -> Result<Manifest, String> {
    let entry = archive
        .by_name("AndroidManifest.xml")
        .map_err(|e| format!("AndroidManifest.xml: {e}"))?;
    let mut data = Vec::new();
    entry
        .take(MANIFEST_MAX + 1)
        .read_to_end(&mut data)
        .map_err(|e| format!("AndroidManifest.xml: {e}"))?;
    if data.len() as u64 > MANIFEST_MAX {
        return Err("AndroidManifest.xml is larger than 4 MiB".into());
    }
    parse(&data).ok_or_else(|| "unreadable AndroidManifest.xml".into())
}

#[cfg(test)]
#[path = "apk_tests.rs"]
pub(crate) mod tests;
