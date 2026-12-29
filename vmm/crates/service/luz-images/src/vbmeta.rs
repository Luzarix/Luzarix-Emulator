// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `vbmeta` of an image nobody signed for this board (AOSP `external/avb/libavb/avb_vbmeta_image.h`): verification
//! is off, there is no signature and nothing is claimed of any partition. A device that says `orange` accepts it, as a
//! phone with an open bootloader does.

use sha2::{Digest, Sha256};

/// The size of the partition's image; the structure itself is its first `HEADER` bytes.
const IMAGE: usize = 4096;
const HEADER: usize = 256;
/// `AVB_VBMETA_IMAGE_FLAGS_HASHTREE_DISABLED | …_VERIFICATION_DISABLED`.
const FLAGS: u32 = 1 | 2;
const FLAGS_AT: usize = 120;
const RELEASE_AT: usize = 128;
const RELEASE: &[u8] = b"luz-images";

/// The image: version 1.0, algorithm `NONE`, no descriptors.
pub fn open() -> Vec<u8> {
    let mut image = vec![0u8; IMAGE];
    image[..4].copy_from_slice(b"AVB0");
    image[4..8].copy_from_slice(&1u32.to_be_bytes());
    image[FLAGS_AT..FLAGS_AT + 4].copy_from_slice(&FLAGS.to_be_bytes());
    image[RELEASE_AT..RELEASE_AT + RELEASE.len()].copy_from_slice(RELEASE);
    image
}

/// `bootconfig.txt` of the base with what a bootloader says of this `vbmeta`; the other lines stay.
pub fn bootconfig(base: &str) -> String {
    let sum = Sha256::digest(&open()[..HEADER]);
    let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    let own = |line: &&str| !line.trim_start().starts_with("androidboot.vbmeta.");
    let mut lines: Vec<String> = base.lines().filter(own).map(str::to_string).collect();
    lines.push(format!("androidboot.vbmeta.digest = \"{sum}\""));
    lines.push("androidboot.vbmeta.hash_alg = \"sha256\"".into());
    lines.push(format!("androidboot.vbmeta.size = \"{HEADER}\""));
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_is_off_and_nothing_is_signed() {
        let image = open();
        assert_eq!(&image[..8], b"AVB0\0\0\0\x01");
        assert_eq!(
            image[12..120],
            [0; 108],
            "no signature, no key, no descriptors"
        );
        assert_eq!(image[120..124], [0, 0, 0, 3]);
        let base = "androidboot.hardware = \"cutf_cvm\"\nandroidboot.vbmeta.digest = \"ab\"\n\
                    androidboot.vbmeta.size = \"22912\"\nkernel.x = \"1\"\n";
        let text = bootconfig(base);
        assert!(text.starts_with("androidboot.hardware = \"cutf_cvm\"\nkernel.x = \"1\"\n"));
        assert!(text.contains("vbmeta.size = \"256\"") && !text.contains("\"ab\""));
        assert_eq!(text.lines().count(), 5);
    }
}
