// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Functional probe of WHP: a partition with one vCPU runs a tiny real-mode program —
//! a loop of port writes (each one a full exit round trip) and `HLT`. The verdict of the readiness
//! check comes from here, not from firmware flags.

use std::time::{Duration, Instant};

use crate::error::WhpError;
use crate::guest_ram::GuestRam;
use crate::partition::Partition;
use crate::vcpu::{Exit, Vcpu};

const RAM_BYTES: usize = 64 * 1024;
const CODE_ADDRESS: u64 = 0x1000;

/// Port-write loop of `count` iterations, then `hlt`.
fn guest_program(count: u16) -> [u8; 8] {
    let [low, high] = count.to_le_bytes();
    [
        0xB9, low, high, // mov cx, count
        0xE6, 0x80, // out 0x80, al
        0xE2, 0xFC, // loop -4 (back to `out`)
        0xF4, // hlt
    ]
}

/// What the probe measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeReport {
    /// Time to create, configure and set up the partition with its vCPU.
    pub setup: Duration,
    /// Port-I/O exits handled before `HLT`.
    pub exits: u32,
    /// Mean cost of one exit round trip (guest → host → guest).
    pub exit_cost: Duration,
    /// The guest reached `HLT`.
    pub halted: bool,
}

/// Field order matters: the vCPU is dropped before its partition, the partition before the RAM.
struct ProbeVm {
    vcpu: Vcpu,
    _partition: Partition,
    _ram: GuestRam,
}

fn build(count: u16) -> Result<ProbeVm, WhpError> {
    let mut ram = GuestRam::new(RAM_BYTES)?;
    let loaded = ram.write(CODE_ADDRESS as usize, &guest_program(count));
    debug_assert!(loaded, "probe program fits the probe RAM");
    let partition = Partition::new(1)?;
    partition.map(&ram, 0)?;
    let vcpu = Vcpu::new(&partition, 0)?;
    vcpu.enter_real_mode_at(CODE_ADDRESS)?;
    Ok(ProbeVm {
        vcpu,
        _partition: partition,
        _ram: ram,
    })
}

/// Runs the probe with `count` port-write exits (at least 1).
pub fn run(count: u16) -> Result<ProbeReport, WhpError> {
    let count = count.max(1);
    let started = Instant::now();
    let vm = build(count)?;
    let setup = started.elapsed();
    let mut exits = 0u32;
    let looping = Instant::now();
    let halted = loop {
        match vm.vcpu.run()? {
            Exit::IoPort { next_rip } => {
                exits += 1;
                vm.vcpu.set_rip(next_rip)?;
            }
            Exit::Halt => break true,
            Exit::Other(_) => break false,
        }
        if exits > u32::from(count) {
            break false;
        }
    };
    let exit_cost = looping.elapsed() / exits.max(1);
    Ok(ProbeReport {
        setup,
        exits,
        exit_cost,
        halted,
    })
}

#[cfg(test)]
mod tests {
    use super::guest_program;

    #[test]
    fn loop_jumps_back_to_the_port_write() {
        let program = guest_program(10);
        // `loop` at offset 5 with rel8 -4 targets offset 5 + 2 - 4 = 3, the `out` instruction.
        assert_eq!(program[3], 0xE6);
        assert_eq!(5 + 2 + i32::from(program[6] as i8), 3);
        assert_eq!(*program.last().expect("program"), 0xF4);
    }
}
