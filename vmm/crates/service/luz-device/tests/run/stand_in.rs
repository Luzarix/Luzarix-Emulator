// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Plays crosvm: serves the serial console, prints what a booting Android prints, then ends as the kernel command
//! line says (`play=<how>`, from the image's `cmdline.txt`).

use std::io::{Read, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeListener, PipeReader};

const BOOT: &[&str] = &[
    "[    0.000000] Linux version 6.12.0\r\n",
    "[    0.500000] init: init first stage started!\r\n",
    "[    0.900000] init: init second stage started!\r\n",
    "[    2.000000] init: starting service 'zygote'...\r\n",
];
const MEMORY: &str = "a running Android";
const BOOTED: &str =
    "[    9.000000] init: processing action (sys.boot_completed=1) from (/init.rc:1)\r\n";

fn after<'a>(args: &'a [String], prefix: &str) -> Option<&'a str> {
    args.iter().find_map(|arg| arg.strip_prefix(prefix))
}

/// Reads the console until Android is asked to power off; says what the console was sent (`crosvm.log`).
fn wait_for_power_off(mut reader: PipeReader) {
    let mut seen = Vec::new();
    let mut buffer = [0u8; 1024];
    while let Ok(count) = reader.read(&mut buffer) {
        if count == 0 {
            return;
        }
        seen.extend_from_slice(&buffer[..count]);
        let sent = String::from_utf8_lossy(&seen);
        if sent.contains("reboot -p\r") {
            println!("console: {sent:?}");
            return;
        }
    }
}

/// Goes on from the state in `folder`, if it is one `control` wrote: the shell answers, nothing boots.
fn go_on(folder: &str, mut reader: PipeReader, writer: &mut impl Write) -> ExitCode {
    let memory = std::fs::read_to_string(format!("{folder}/mem")).expect("the memory");
    if memory != MEMORY {
        println!("[ERROR crosvm] failed to restore the memory");
        return ExitCode::from(9);
    }
    let mut buffer = [0u8; 1024];
    let _ = reader.read(&mut buffer).expect("a question");
    writer
        .write_all(b"luzarix-went-on-42\r\n")
        .expect("console");
    wait_for_power_off(reader);
    ExitCode::SUCCESS
}

/// Plays crosvm's commands to a running machine, noting them in the folder of the test (its name is in the pipe's).
pub fn control(args: &[String]) -> ExitCode {
    let pipe = args.last().expect("the pipe");
    let uuid = pipe
        .strip_prefix(r"\\.\pipe\luzarix-")
        .and_then(|name| name.strip_suffix("-control"))
        .expect("the control pipe");
    let root = std::env::temp_dir().join(format!("luz-{uuid}"));
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("control.log"))
        .expect("the log");
    writeln!(log, "{}", args[..2].join(" ")).expect("the log");
    if args[0] == "snapshot" {
        let folder = &args[args.len() - 2];
        std::fs::create_dir(folder).expect("the folder of the machine");
        std::fs::write(format!("{folder}/mem"), MEMORY).expect("the memory");
    }
    ExitCode::SUCCESS
}

pub fn play(args: &[String]) -> ExitCode {
    let console = after(args, "type=namedpipe,path=").expect("a console");
    let console = console.split(',').next().expect("the pipe name");
    let how = args
        .iter()
        .flat_map(|arg| arg.split_whitespace())
        .find_map(|word| word.strip_prefix("play="))
        .expect("play=");
    if how == "gpu-start-fails" {
        println!("[ERROR rutabaga_gfx] failed to create the gfxstream context");
        return ExitCode::from(7);
    }
    let mut listener = PipeListener::bind(console).expect("serve the console");
    let (reader, mut writer) = listener
        .accept()
        .expect("the runtime")
        .split()
        .expect("split");
    if let Some(at) = args.iter().position(|arg| arg == "--restore") {
        return go_on(&args[at + 1], reader, &mut writer);
    }
    for line in BOOT {
        writer.write_all(line.as_bytes()).expect("console");
        thread::sleep(Duration::from_millis(50));
    }
    writer.write_all(BOOTED.as_bytes()).expect("console");
    match how {
        "gpu-lost" => {
            thread::sleep(Duration::from_millis(500));
            println!("[vk_decoder_global_state.cpp(12984)] Encountered device lost.");
            println!("[ERROR devices::virtio::input] error receiving events");
            ExitCode::from(3)
        }
        "crashes" => {
            // As crosvm patch 0018 does.
            let folder = std::env::var("LUZ_CRASH_DIR").expect("the folder of crash records");
            let line = "crosvm run-main (pid 7) crashed: 0xc0000005 at crosvm.exe+0x10\n";
            std::fs::write(format!("{folder}/crosvm-crash.log"), line).expect("a record");
            ExitCode::from(5)
        }
        "deaf" => loop {
            thread::sleep(Duration::from_secs(1));
        },
        _ => {
            wait_for_power_off(reader);
            ExitCode::SUCCESS
        }
    }
}
