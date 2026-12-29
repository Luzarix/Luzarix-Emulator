// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Enumeration through `vulkan-1.dll`: one instance, asked about every device, destroyed again.

use std::ffi::{CStr, c_void};
use std::io;
use std::mem::transmute;
use std::ptr;

use super::PhysicalDevice;
use super::structs::*;
use crate::library::{Export, Library};

/// The loader's functions the enumeration calls.
struct Loader {
    get_proc_addr: GetProcAddr,
    create_instance: CreateInstance,
    destroy_instance: DestroyInstance,
    enumerate_devices: EnumerateDevices,
    properties: GetProperties,
    extensions: EnumerateExtensions,
}

impl Loader {
    fn load() -> io::Result<Loader> {
        let library = Library::system("vulkan-1.dll")?;
        let export = |name: &CStr| -> io::Result<Export> { library.export(name) };
        // SAFETY: each export is cast to the signature `vulkan.h` gives the function of that name.
        unsafe {
            Ok(Loader {
                get_proc_addr: transmute::<Export, GetProcAddr>(export(c"vkGetInstanceProcAddr")?),
                create_instance: transmute::<Export, CreateInstance>(export(c"vkCreateInstance")?),
                destroy_instance: transmute::<Export, DestroyInstance>(export(
                    c"vkDestroyInstance",
                )?),
                enumerate_devices: transmute::<Export, EnumerateDevices>(export(
                    c"vkEnumeratePhysicalDevices",
                )?),
                properties: transmute::<Export, GetProperties>(export(
                    c"vkGetPhysicalDeviceProperties",
                )?),
                extensions: transmute::<Export, EnumerateExtensions>(export(
                    c"vkEnumerateDeviceExtensionProperties",
                )?),
            })
        }
    }

    /// An instance asking for Vulkan 1.1, else a plain one (a 1.0 loader: no LUIDs); whether it is 1.1.
    fn instance(&self) -> Option<(Instance, bool)> {
        let application = ApplicationInfo {
            s_type: APPLICATION_INFO,
            next: ptr::null(),
            application_name: c"luzarix".as_ptr(),
            application_version: 0,
            engine_name: ptr::null(),
            engine_version: 0,
            api_version: API_1_1,
        };
        let mut info = InstanceCreateInfo {
            s_type: INSTANCE_CREATE_INFO,
            next: ptr::null(),
            flags: 0,
            application_info: &application,
            layer_count: 0,
            layer_names: ptr::null(),
            extension_count: 0,
            extension_names: ptr::null(),
        };
        let mut instance: Instance = ptr::null_mut();
        // SAFETY: `info` and what it points to live through the call; `instance` is writable.
        if unsafe { (self.create_instance)(&info, ptr::null(), &mut instance) } == SUCCESS {
            return Some((instance, true));
        }
        info.application_info = ptr::null();
        // SAFETY: as above.
        let result = unsafe { (self.create_instance)(&info, ptr::null(), &mut instance) };
        (result == SUCCESS).then_some((instance, false))
    }

    fn devices(&self, instance: Instance) -> Vec<Device> {
        let mut count = 0u32;
        // SAFETY: a null array asks for the count only.
        unsafe { (self.enumerate_devices)(instance, &mut count, ptr::null_mut()) };
        let mut devices: Vec<Device> = vec![ptr::null_mut(); count as usize];
        if count == 0 {
            return devices;
        }
        // SAFETY: `devices` has room for `count` handles.
        let result =
            unsafe { (self.enumerate_devices)(instance, &mut count, devices.as_mut_ptr()) };
        if result != SUCCESS && result != INCOMPLETE {
            return Vec::new();
        }
        devices.truncate(count as usize);
        devices
    }

    fn extension_names(&self, device: Device) -> Vec<String> {
        let mut count = 0u32;
        // SAFETY: a null array asks for the count only; a null layer name means the device's own.
        unsafe { (self.extensions)(device, ptr::null(), &mut count, ptr::null_mut()) };
        let empty = ExtensionProperties {
            name: [0; 256],
            spec_version: 0,
        };
        let mut found = vec![empty; count as usize];
        if count > 0 {
            // SAFETY: `found` has room for `count` entries.
            unsafe { (self.extensions)(device, ptr::null(), &mut count, found.as_mut_ptr()) };
        }
        found.truncate(count as usize);
        found.iter().map(|one| text(&one.name)).collect()
    }

    fn describe(&self, properties2: Option<GetProperties2>, device: Device) -> PhysicalDevice {
        let mut raw: Properties = [0; 128];
        // SAFETY: `raw` is aligned and larger than `VkPhysicalDeviceProperties`.
        unsafe { (self.properties)(device, &mut raw) };
        let bytes: Vec<u8> = raw.iter().flat_map(|word| word.to_le_bytes()).collect();
        let word = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let mut found = PhysicalDevice {
            name: text(&bytes[20..276]),
            api_version: word(0),
            driver_version: word(4),
            vendor_id: word(8),
            device_id: word(12),
            device_type: word(16),
            extensions: self.extension_names(device),
            ..PhysicalDevice::default()
        };
        if let Some(properties2) = properties2
            && found.api_version >= API_1_1
        {
            identify(properties2, device, &mut found);
        }
        found
    }
}

/// The LUID and the driver's identity, through `vkGetPhysicalDeviceProperties2`.
fn identify(properties2: GetProperties2, device: Device, found: &mut PhysicalDevice) {
    let mut driver = DriverProperties {
        s_type: DRIVER_PROPERTIES,
        next: ptr::null_mut(),
        driver_id: 0,
        driver_name: [0; 256],
        driver_info: [0; 256],
        conformance: [0; 4],
    };
    let mut ids = IdProperties {
        s_type: ID_PROPERTIES,
        next: ptr::from_mut(&mut driver).cast::<c_void>(),
        device_uuid: [0; 16],
        driver_uuid: [0; 16],
        device_luid: [0; 8],
        node_mask: 0,
        luid_valid: 0,
    };
    let mut properties = Properties2 {
        s_type: PROPERTIES_2,
        next: ptr::from_mut(&mut ids).cast::<c_void>(),
        properties: [0; 128],
    };
    // SAFETY: the chain `properties` → `ids` → `driver` is made of live, writable structures of the
    // types their `s_type` names.
    unsafe { properties2(device, &mut properties) };
    found.luid = (ids.luid_valid != 0).then(|| u64::from_le_bytes(ids.device_luid));
    found.driver_id = driver.driver_id;
    found.driver_info = text(&driver.driver_info);
}

/// The text up to the first NUL.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

pub(super) fn physical_devices() -> Option<Vec<PhysicalDevice>> {
    let loader = Loader::load().ok()?;
    let (instance, modern) = loader.instance()?;
    let properties2 = modern.then(|| {
        // SAFETY: a live instance and a NUL-terminated name.
        let address =
            unsafe { (loader.get_proc_addr)(instance, c"vkGetPhysicalDeviceProperties2".as_ptr()) };
        // SAFETY: the loader returns this function, of this signature, for that name.
        address.map(|f| unsafe { transmute::<unsafe extern "system" fn(), GetProperties2>(f) })
    });
    let found = loader
        .devices(instance)
        .into_iter()
        .map(|device| loader.describe(properties2.flatten(), device))
        .collect();
    // SAFETY: the instance is not used after this.
    unsafe { (loader.destroy_instance)(instance, ptr::null()) };
    Some(found)
}
