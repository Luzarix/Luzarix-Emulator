// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The volume of a device on this computer, beside the one Android has itself.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "sound.json";
pub const FULL: u8 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volume {
    /// 0 to 100.
    pub percent: u8,
    pub muted: bool,
}

impl Default for Volume {
    fn default() -> Volume {
        Volume {
            percent: FULL,
            muted: false,
        }
    }
}

impl Volume {
    /// The kept volume of the device in `folder`; the full one without a readable file.
    pub fn load(folder: &Path) -> Volume {
        let text = fs::read(folder.join(FILE)).unwrap_or_default();
        let mut volume: Volume = serde_json::from_slice(&text).unwrap_or_default();
        volume.percent = volume.percent.min(FULL);
        volume
    }

    pub fn store(&self, folder: &Path) -> io::Result<()> {
        fs::write(folder.join(FILE), serde_json::to_vec(self)?)
    }

    pub fn silent(&self) -> bool {
        self.muted || self.percent == 0
    }

    /// The factor for the samples: half of the scale sounds about half as loud.
    pub fn gain(&self) -> f32 {
        if self.silent() {
            return 0.0;
        }
        (f32::from(self.percent) / f32::from(FULL)).powi(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_is_kept_and_a_broken_file_is_the_full_one() {
        let folder = std::env::temp_dir().join(format!("luz-volume-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(Volume::load(&folder), Volume::default());
        let quiet = Volume {
            percent: 50,
            muted: false,
        };
        quiet.store(&folder).unwrap();
        assert_eq!(Volume::load(&folder), quiet);
        assert_eq!(quiet.gain(), 0.25);
        fs::write(folder.join(FILE), r#"{"percent":255,"muted":true}"#).unwrap();
        assert_eq!(Volume::load(&folder).percent, FULL);
        assert_eq!(Volume::load(&folder).gain(), 0.0);
        fs::write(folder.join(FILE), "{").unwrap();
        assert_eq!(Volume::load(&folder), Volume::default());
        fs::remove_dir_all(&folder).unwrap();
    }
}
