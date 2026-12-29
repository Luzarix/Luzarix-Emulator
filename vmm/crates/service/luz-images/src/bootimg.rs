// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Android boot images, header versions 3 and 4 (AOSP `system/tools/mkbootimg/include/bootimg/bootimg.h`): what
//! direct boot needs — the kernel, the generic and vendor ramdisks, the command lines, the bootconfig — and the
//! Android version the image states.

const BOOT_MAGIC: &[u8] = b"ANDROID!";
const VENDOR_MAGIC: &[u8] = b"VNDRBOOT";
const BOOT_PAGE: usize = 4096;
const BOOT_CMDLINE: usize = 1536;
const VENDOR_CMDLINE: usize = 2048;
const VENDOR_HEADER: usize = 2112;
/// x86 boot protocol: `HdrS` at 0x202, `xloadflags` bit 0 (`XLF_KERNEL_64`) at 0x236.
const BZIMAGE_MAGIC_AT: usize = 0x202;
const XLOADFLAGS_AT: usize = 0x236;

/// `boot.img` or `init_boot.img`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boot {
    pub header_version: u32,
    pub kernel: Vec<u8>,
    pub ramdisk: Vec<u8>,
    pub cmdline: String,
    /// `os_version`: Android major, minor, patch (absent when the image does not say).
    pub android: Option<(u32, u32, u32)>,
}

/// `vendor_boot.img`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorBoot {
    pub header_version: u32,
    pub cmdline: String,
    /// Every vendor ramdisk, concatenated as the bootloader loads them.
    pub ramdisk: Vec<u8>,
    pub bootconfig: String,
}

fn u32_at(data: &[u8], at: usize) -> Result<u32, String> {
    data.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes)
        .ok_or_else(|| "the image is cut short".to_string())
}

fn slice(data: &[u8], at: usize, len: usize) -> Result<&[u8], String> {
    data.get(at..at.checked_add(len).ok_or("bad size")?)
        .ok_or_else(|| "the image is cut short".to_string())
}

fn text(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

fn pages(size: usize, page: usize) -> usize {
    size.div_ceil(page) * page
}

/// `os_version` → (major, minor, patch): `A.B.C` in 7 bits each above an 11-bit patch level.
fn os_version(value: u32) -> Option<(u32, u32, u32)> {
    let version = value >> 11;
    let triple = (version >> 14, (version >> 7) & 0x7f, version & 0x7f);
    (triple.0 > 0).then_some(triple)
}

pub fn read_boot(data: &[u8]) -> Result<Boot, String> {
    let header_version = u32_at(data, 40)?;
    if data.get(..8) != Some(BOOT_MAGIC) || !(3..=4).contains(&header_version) {
        return Err(format!(
            "not a boot image of header version 3 or 4 (version {header_version})"
        ));
    }
    let kernel_size = u32_at(data, 8)? as usize;
    let ramdisk_size = u32_at(data, 12)? as usize;
    let ramdisk_at = BOOT_PAGE + pages(kernel_size, BOOT_PAGE);
    Ok(Boot {
        header_version,
        kernel: slice(data, BOOT_PAGE, kernel_size)?.to_vec(),
        ramdisk: slice(data, ramdisk_at, ramdisk_size)?.to_vec(),
        cmdline: text(slice(data, 44, BOOT_CMDLINE)?),
        android: os_version(u32_at(data, 16)?),
    })
}

pub fn read_vendor_boot(data: &[u8]) -> Result<VendorBoot, String> {
    let header_version = u32_at(data, 8)?;
    if data.get(..8) != Some(VENDOR_MAGIC) || !(3..=4).contains(&header_version) {
        return Err(format!(
            "not a vendor boot image of header version 3 or 4 (version {header_version})"
        ));
    }
    let page = u32_at(data, 12)? as usize;
    if page == 0 {
        return Err("the vendor boot image has no page size".into());
    }
    let ramdisk_size = u32_at(data, 24)? as usize;
    let header_size = u32_at(data, 2096)? as usize;
    let dtb_size = u32_at(data, 2100)? as usize;
    let ramdisk_at = pages(header_size, page);
    let dtb_at = ramdisk_at + pages(ramdisk_size, page);
    let mut bootconfig = String::new();
    if header_version == 4 {
        let table_size = u32_at(data, VENDOR_HEADER)? as usize;
        let bootconfig_size = u32_at(data, VENDOR_HEADER + 12)? as usize;
        let bootconfig_at = dtb_at + pages(dtb_size, page) + pages(table_size, page);
        bootconfig =
            String::from_utf8_lossy(slice(data, bootconfig_at, bootconfig_size)?).into_owned();
    }
    Ok(VendorBoot {
        header_version,
        cmdline: text(slice(data, 28, VENDOR_CMDLINE)?),
        ramdisk: slice(data, ramdisk_at, ramdisk_size)?.to_vec(),
        bootconfig,
    })
}

/// Whether `kernel` is a bzImage that boots in 64-bit mode.
pub fn is_x86_64_bzimage(kernel: &[u8]) -> bool {
    kernel.get(BZIMAGE_MAGIC_AT..BZIMAGE_MAGIC_AT + 4) == Some(b"HdrS")
        && kernel
            .get(XLOADFLAGS_AT)
            .is_some_and(|flags| flags & 1 == 1)
}

/// The API level of an Android release (the image header states the release, the pack wants both).
pub fn api_level(major: u32) -> Option<u32> {
    match major {
        11 => Some(30),
        12 => Some(31),
        13 => Some(33),
        14 => Some(34),
        15 => Some(35),
        16 => Some(36),
        17 => Some(37),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot(version: u32, os: u32, kernel: &[u8], ramdisk: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; BOOT_PAGE];
        data[..8].copy_from_slice(BOOT_MAGIC);
        data[8..12].copy_from_slice(&(kernel.len() as u32).to_le_bytes());
        data[12..16].copy_from_slice(&(ramdisk.len() as u32).to_le_bytes());
        data[16..20].copy_from_slice(&os.to_le_bytes());
        data[40..44].copy_from_slice(&version.to_le_bytes());
        data[44..58].copy_from_slice(b"console=ttyS0\0");
        data.extend_from_slice(kernel);
        data.resize(BOOT_PAGE + pages(kernel.len(), BOOT_PAGE), 0);
        data.extend_from_slice(ramdisk);
        data
    }

    #[test]
    fn boot_parts_and_android_version_are_read() {
        let os = ((17 << 14) << 11) | (26 << 4) | 6; // Android 17.0.0, 2026-06
        let image = read_boot(&boot(4, os, b"kernel", b"ramdisk")).unwrap();
        assert_eq!(
            (image.kernel.as_slice(), image.ramdisk.as_slice()),
            (&b"kernel"[..], &b"ramdisk"[..])
        );
        assert_eq!(image.cmdline, "console=ttyS0");
        assert_eq!(image.android, Some((17, 0, 0)));
        assert_eq!(api_level(17), Some(37));
        assert!(read_boot(&boot(2, os, b"k", b"r")).is_err());
        assert!(read_boot(b"ANDROID!").is_err());
    }

    #[test]
    fn a_64_bit_bzimage_is_told_apart() {
        let mut kernel = vec![0u8; 0x300];
        kernel[BZIMAGE_MAGIC_AT..BZIMAGE_MAGIC_AT + 4].copy_from_slice(b"HdrS");
        assert!(!is_x86_64_bzimage(&kernel));
        kernel[XLOADFLAGS_AT] = 1;
        assert!(is_x86_64_bzimage(&kernel));
        assert!(!is_x86_64_bzimage(b"\x7fELF"));
    }
}
