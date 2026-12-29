// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The few structures and functions of `vulkan.h` the enumeration needs.

use std::ffi::{c_char, c_void};

pub(super) const API_1_1: u32 = (1 << 22) | (1 << 12);
pub(super) const APPLICATION_INFO: u32 = 0;
pub(super) const INSTANCE_CREATE_INFO: u32 = 1;
pub(super) const PROPERTIES_2: u32 = 1_000_059_001;
pub(super) const ID_PROPERTIES: u32 = 1_000_071_004;
pub(super) const DRIVER_PROPERTIES: u32 = 1_000_196_000;
pub(super) const SUCCESS: i32 = 0;
pub(super) const INCOMPLETE: i32 = 5;

pub(super) type Instance = *mut c_void;
pub(super) type Device = *mut c_void;

#[repr(C)]
pub(super) struct ApplicationInfo {
    pub s_type: u32,
    pub next: *const c_void,
    pub application_name: *const c_char,
    pub application_version: u32,
    pub engine_name: *const c_char,
    pub engine_version: u32,
    pub api_version: u32,
}

#[repr(C)]
pub(super) struct InstanceCreateInfo {
    pub s_type: u32,
    pub next: *const c_void,
    pub flags: u32,
    pub application_info: *const ApplicationInfo,
    pub layer_count: u32,
    pub layer_names: *const c_void,
    pub extension_count: u32,
    pub extension_names: *const c_void,
}

/// `VkPhysicalDeviceProperties` (824 bytes) as room to read its leading members from.
pub(super) type Properties = [u64; 128];

#[repr(C)]
pub(super) struct Properties2 {
    pub s_type: u32,
    pub next: *mut c_void,
    pub properties: Properties,
}

#[repr(C)]
pub(super) struct IdProperties {
    pub s_type: u32,
    pub next: *mut c_void,
    pub device_uuid: [u8; 16],
    pub driver_uuid: [u8; 16],
    pub device_luid: [u8; 8],
    pub node_mask: u32,
    pub luid_valid: u32,
}

#[repr(C)]
pub(super) struct DriverProperties {
    pub s_type: u32,
    pub next: *mut c_void,
    pub driver_id: u32,
    pub driver_name: [u8; 256],
    pub driver_info: [u8; 256],
    pub conformance: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct ExtensionProperties {
    pub name: [u8; 256],
    pub spec_version: u32,
}

pub(super) type CreateInstance =
    unsafe extern "system" fn(*const InstanceCreateInfo, *const c_void, *mut Instance) -> i32;
pub(super) type DestroyInstance = unsafe extern "system" fn(Instance, *const c_void);
pub(super) type EnumerateDevices =
    unsafe extern "system" fn(Instance, *mut u32, *mut Device) -> i32;
pub(super) type GetProperties = unsafe extern "system" fn(Device, *mut Properties);
pub(super) type GetProperties2 = unsafe extern "system" fn(Device, *mut Properties2);
pub(super) type GetProcAddr =
    unsafe extern "system" fn(Instance, *const c_char) -> Option<unsafe extern "system" fn()>;
pub(super) type EnumerateExtensions =
    unsafe extern "system" fn(Device, *const c_char, *mut u32, *mut ExtensionProperties) -> i32;
