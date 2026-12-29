// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! binfmt_misc interpreter for arm64 programs, in front of the Digitalis runner (stage A3).
//!
//! With flag `P` the kernel starts the interpreter as `[interpreter, /full/path, argv0, args...]`.
//! `berberis_program_runner_binfmt_misc_arm64` (Digitalis `android17-2026-11-23`) resolves the
//! program from `argv0` instead of the full path, so every program started by name through `PATH`
//! fails (`Unable to get realpath of id`). This keeps `argv0` when it names an existing file and
//! passes the full path otherwise, then replaces itself with the runner.
//!
//! It runs inside app processes, under the app seccomp filter: no Rust runtime start-up (which
//! polls the standard descriptors with `poll`, not allowed there), only `faccessat`, `write` and
//! `execve` — system calls bionic itself uses.

#![no_main]

use std::ffi::{CStr, c_char, c_int};

const RUNNER: &CStr = c"/system/bin/berberis_program_runner_binfmt_misc_arm64";

unsafe fn say(text: &[u8]) {
    // SAFETY: a plain write to stderr.
    unsafe { libc::syscall(libc::SYS_write, 2, text.as_ptr(), text.len()) };
}

/// Whether `argv0` is a path to an existing file the runner can resolve.
unsafe fn resolvable(argv0: *const c_char) -> bool {
    // SAFETY: argv strings are NUL-terminated and live for the whole process.
    let name = unsafe { CStr::from_ptr(argv0) }.to_bytes();
    name.contains(&b'/') && unsafe { libc::syscall(libc::SYS_faccessat, libc::AT_FDCWD, argv0, libc::F_OK, 0) } == 0
}

#[unsafe(no_mangle)]
pub extern "C" fn main(argc: c_int, argv: *const *const c_char, envp: *const *const c_char) -> c_int {
    // SAFETY: the kernel hands over `argc` valid argument pointers followed by NULL.
    unsafe {
        if argc < 3 {
            say(b"usage: luzarix-binfmt-arm64 /full/path/to/program argv0 [args...] (binfmt_misc, flag P)\n");
            return 2;
        }
        let path = *argv.add(1);
        let argv0 = *argv.add(2);
        let mut args: Vec<*const c_char> = Vec::with_capacity(argc as usize + 1);
        args.push(RUNNER.as_ptr());
        args.push(path);
        args.push(if resolvable(argv0) { argv0 } else { path });
        for index in 3..argc as usize {
            args.push(*argv.add(index));
        }
        args.push(std::ptr::null());
        libc::syscall(libc::SYS_execve, RUNNER.as_ptr(), args.as_ptr(), envp);
        say(b"luzarix-binfmt-arm64: cannot start the Digitalis runner\n");
        127
    }
}
