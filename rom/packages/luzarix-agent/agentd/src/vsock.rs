// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! AF_VSOCK stream sockets through libc (the standard library has none).

use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::size_of;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

pub const CID_HOST: u32 = 2;
const AF_VSOCK: libc::c_int = 40;
const VMADDR_CID_ANY: u32 = u32::MAX;

/// `struct sockaddr_vm` (linux/vm_sockets.h), 16 bytes.
#[repr(C)]
#[derive(Default)]
struct SockaddrVm {
    family: libc::sa_family_t,
    reserved: u16,
    port: u32,
    cid: u32,
    flags: u8,
    zero: [u8; 3],
}

fn check(result: libc::c_int) -> io::Result<libc::c_int> {
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result) }
}

pub struct Listener {
    fd: OwnedFd,
}

impl Listener {
    pub fn bind(port: u32) -> io::Result<Self> {
        // SAFETY: plain socket calls; the descriptor is owned right after creation.
        unsafe {
            let fd = OwnedFd::from_raw_fd(check(libc::socket(AF_VSOCK, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0))?);
            let address = SockaddrVm { family: AF_VSOCK as libc::sa_family_t, port, cid: VMADDR_CID_ANY, ..Default::default() };
            check(libc::bind(
                fd.as_raw_fd(),
                (&address as *const SockaddrVm).cast(),
                size_of::<SockaddrVm>() as libc::socklen_t,
            ))?;
            check(libc::listen(fd.as_raw_fd(), 4))?;
            Ok(Self { fd })
        }
    }

    /// Next connection and the CID of its peer.
    pub fn accept(&self) -> io::Result<(Stream, u32)> {
        let mut address = SockaddrVm::default();
        let mut length = size_of::<SockaddrVm>() as libc::socklen_t;
        // SAFETY: `address` and `length` outlive the call; the new descriptor is owned at once.
        unsafe {
            let fd = check(libc::accept4(
                self.fd.as_raw_fd(),
                (&mut address as *mut SockaddrVm).cast(),
                &mut length,
                libc::SOCK_CLOEXEC,
            ))?;
            Ok((Stream { file: File::from_raw_fd(fd) }, address.cid))
        }
    }
}

pub struct Stream {
    file: File,
}

impl Stream {
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self { file: self.file.try_clone()? })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        let value = timeout.unwrap_or_default();
        let timeval = libc::timeval { tv_sec: value.as_secs() as _, tv_usec: value.subsec_micros() as _ };
        // SAFETY: `timeval` outlives the call and its size is passed.
        check(unsafe {
            libc::setsockopt(
                self.file.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&timeval as *const libc::timeval).cast(),
                size_of::<libc::timeval>() as libc::socklen_t,
            )
        })?;
        Ok(())
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Write for Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.file.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
