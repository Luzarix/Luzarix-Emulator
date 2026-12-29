// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The addresses this computer has in its networks. A computer has several: beside its own network there are those of a
//! VPN and of virtual machines, and the one it reaches the internet through is a VPN's while one is connected.

use std::io;
use std::net::Ipv4Addr;

/// One address of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Own {
    pub address: Ipv4Addr,
    /// The connection it belongs to, as the system calls it ("Ethernet"); empty where the system does not tell.
    pub connection: String,
}

/// Every address other computers may reach this one at, those of its wired and wireless network first.
pub fn own() -> io::Result<Vec<Own>> {
    sys::own()
}

#[cfg(windows)]
mod sys {
    use std::io;
    use std::net::Ipv4Addr;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, ERROR_SUCCESS, WIN32_ERROR,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
        IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};

    use super::Own;

    /// Enough for a dozen adapters; Windows says how much it needs when it is not.
    const FIRST_ROOM: u32 = 32 << 10;
    /// Adapters may come between the answer about the room and the next question.
    const ATTEMPTS: u32 = 4;

    /// What is asked of one adapter.
    #[derive(Debug, Clone)]
    pub(super) struct Adapter {
        pub name: String,
        /// Wired or wireless, which virtual switches and some VPNs call themselves too.
        pub cable_or_air: bool,
        /// Has a router: virtual switches of this computer have none.
        pub routed: bool,
        /// Windows prefers the connection with the lower one.
        pub metric: u32,
        pub addresses: Vec<Ipv4Addr>,
    }

    pub(super) fn own() -> io::Result<Vec<Own>> {
        Ok(sorted(adapters()?))
    }

    /// The network the computer stands in first: a cable or an antenna with a router behind it.
    pub(super) fn sorted(mut adapters: Vec<Adapter>) -> Vec<Own> {
        adapters.sort_by_key(|adapter| {
            let own_network = adapter.routed && adapter.cable_or_air;
            (!own_network, !adapter.routed, adapter.metric)
        });
        let of_one = |adapter: Adapter| {
            let usable = |address: &Ipv4Addr| {
                !address.is_loopback() && !address.is_link_local() && !address.is_unspecified()
            };
            let addresses = adapter.addresses.into_iter().filter(usable);
            let own = |address| Own {
                address,
                connection: adapter.name.clone(),
            };
            addresses.map(own).collect::<Vec<_>>()
        };
        adapters.into_iter().flat_map(of_one).collect()
    }

    fn adapters() -> io::Result<Vec<Adapter>> {
        let mut bytes = FIRST_ROOM;
        for _ in 0..ATTEMPTS {
            // Of 8-byte words: the list Windows writes holds pointers.
            let mut room = vec![0u64; bytes.div_ceil(8) as usize];
            match ask(&mut room, &mut bytes) {
                ERROR_SUCCESS => return Ok(read(&room)),
                ERROR_NO_DATA => return Ok(Vec::new()),
                ERROR_BUFFER_OVERFLOW => {}
                error => return Err(io::Error::from_raw_os_error(error.cast_signed())),
            }
        }
        Err(io::Error::other("the network adapters keep changing"))
    }

    fn ask(room: &mut [u64], bytes: &mut u32) -> WIN32_ERROR {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS
            | GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_SKIP_DNS_SERVER;
        // SAFETY: `room` is writable for at least `bytes` bytes and aligned for the list that is written to it.
        unsafe {
            GetAdaptersAddresses(
                u32::from(AF_INET),
                flags,
                ptr::null(),
                room.as_mut_ptr().cast(),
                bytes,
            )
        }
    }

    /// The adapters that are up, of a list Windows wrote to `room`.
    fn read(room: &[u64]) -> Vec<Adapter> {
        let mut found = Vec::new();
        let mut next: *const IP_ADAPTER_ADDRESSES_LH = room.as_ptr().cast();
        // SAFETY: Windows filled `room` with a list whose pointers lead into it and which ends with a null pointer.
        while let Some(adapter) = unsafe { next.as_ref() } {
            next = adapter.Next;
            if adapter.OperStatus != IfOperStatusUp {
                continue;
            }
            let mut addresses = Vec::new();
            let mut unicast = adapter.FirstUnicastAddress.cast_const();
            // SAFETY: as above, the list of one adapter's addresses.
            while let Some(entry) = unsafe { unicast.as_ref() } {
                addresses.extend(ipv4(&entry.Address));
                unicast = entry.Next;
            }
            // SAFETY: a text of Windows in `room`, which ends with a zero.
            let name = unsafe { text(adapter.FriendlyName) };
            found.push(Adapter {
                name,
                cable_or_air: matches!(adapter.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211),
                routed: !adapter.FirstGatewayAddress.is_null(),
                metric: adapter.Ipv4Metric,
                addresses,
            });
        }
        found
    }

    fn ipv4(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
        // SAFETY: a socket address of Windows starts with its family, and one of AF_INET is a SOCKADDR_IN.
        unsafe {
            let family = address.lpSockaddr.as_ref()?.sa_family;
            let address = (family == AF_INET).then(|| address.lpSockaddr.cast::<SOCKADDR_IN>())?;
            let bytes = (*address).sin_addr.S_un.S_addr.to_ne_bytes();
            Some(Ipv4Addr::from(bytes))
        }
    }

    /// # Safety
    /// `text` is null or points to UTF-16 that ends with a zero.
    unsafe fn text(text: *const u16) -> String {
        if text.is_null() {
            return String::new();
        }
        // SAFETY: by the contract every unit up to the zero is readable.
        let units = unsafe {
            let length = (0..).take_while(|at| *text.add(*at) != 0).count();
            std::slice::from_raw_parts(text, length)
        };
        String::from_utf16_lossy(units)
    }
}

/// macOS: the address of the connection that leads out. Nothing is sent, the socket is only told where it could.
#[cfg(not(windows))]
mod sys {
    use std::io;
    use std::net::{IpAddr, UdpSocket};

    use super::Own;

    pub(super) fn own() -> io::Result<Vec<Own>> {
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        if socket.connect("192.0.2.1:9").is_err() {
            return Ok(Vec::new());
        }
        let own = |address| Own {
            address,
            connection: String::new(),
        };
        Ok(match socket.local_addr()?.ip() {
            IpAddr::V4(address) if !address.is_loopback() && !address.is_unspecified() => {
                vec![own(address)]
            }
            _ => Vec::new(),
        })
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::sys::{Adapter, sorted};
    use super::*;

    fn adapter(name: &str, cable_or_air: bool, routed: bool, metric: u32, last: u8) -> Adapter {
        Adapter {
            name: name.into(),
            cable_or_air,
            routed,
            metric,
            addresses: vec![Ipv4Addr::new(192, 0, 2, last)],
        }
    }

    #[test]
    fn the_computers_own_network_comes_before_a_vpn_and_a_virtual_switch() {
        let mut unplugged = adapter("Ethernet 2", true, false, 5, 9);
        unplugged.addresses = vec![Ipv4Addr::new(169, 254, 7, 7), Ipv4Addr::LOCALHOST];
        let adapters = vec![
            adapter("vEthernet (WSL)", true, false, 1, 1),
            adapter("VPN", false, true, 2, 2),
            unplugged,
            adapter("Wi-Fi", true, true, 50, 3),
            adapter("Ethernet", true, true, 25, 4),
        ];
        let found = sorted(adapters);
        let names: Vec<_> = found.iter().map(|own| own.connection.as_str()).collect();
        assert_eq!(names, ["Ethernet", "Wi-Fi", "VPN", "vEthernet (WSL)"]);
        assert_eq!(found[0].address, Ipv4Addr::new(192, 0, 2, 4));
    }

    #[test]
    fn a_socket_can_listen_at_every_address_of_this_computer() {
        for own in own().unwrap() {
            assert!(!own.connection.is_empty());
            std::net::UdpSocket::bind((own.address, 0)).unwrap();
        }
    }
}
