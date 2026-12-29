// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Probes on Windows Hypervisor Platform: hypervisor present, then the vCPU run with exit cost.

use std::time::Instant;

use luz_control::protocol::types::probe::ProbeResult;
use luz_hypervisor_whp::{Obstacle as Reason, hypervisor_present, probe};

use crate::{EXIT_SAMPLES, Obstacle};

pub(crate) fn describe(reason: Reason) -> Obstacle {
    let (id, message) = match reason {
        Reason::Firmware => (
            "virtualization_off",
            "virtualization is switched off in the BIOS (UEFI) of this computer: Intel VT-x or AMD SVM",
        ),
        Reason::Feature => (
            "hypervisor_feature",
            "the Windows feature \"Windows Hypervisor Platform\" is not installed",
        ),
        Reason::Idle => (
            "hypervisor_idle",
            "the hypervisor of Windows does not run: restart the computer; when that does not help, run \
             `bcdedit /set hypervisorlaunchtype auto` as administrator and restart again",
        ),
    };
    Obstacle { id, message }
}

fn result(name: &str, ok: bool, detail: String, started: Instant) -> ProbeResult {
    ProbeResult {
        name: name.into(),
        ok,
        detail,
        duration_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
    }
}

fn present() -> ProbeResult {
    let started = Instant::now();
    match hypervisor_present() {
        Ok(true) => result(
            "hypervisor.present",
            true,
            "WHvCapabilityCodeHypervisorPresent = 1".into(),
            started,
        ),
        Ok(false) => result(
            "hypervisor.present",
            false,
            "WHvCapabilityCodeHypervisorPresent = 0, or no winhvplatform.dll".into(),
            started,
        ),
        Err(error) => result("hypervisor.present", false, error.to_string(), started),
    }
}

fn functional() -> ProbeResult {
    let started = Instant::now();
    match probe::run(EXIT_SAMPLES) {
        Ok(report) if report.halted => {
            let detail = format!(
                "partition + 1 vCPU set up in {} us; {} port exits, {} ns per exit round trip; HLT reached",
                report.setup.as_micros(),
                report.exits,
                report.exit_cost.as_nanos()
            );
            result("hypervisor.functional", true, detail, started)
        }
        Ok(report) => {
            let detail = format!("the guest stopped without HLT after {} exits", report.exits);
            result("hypervisor.functional", false, detail, started)
        }
        Err(error) => result("hypervisor.functional", false, error.to_string(), started),
    }
}

pub(crate) fn run_all() -> Vec<ProbeResult> {
    let present = present();
    if !present.ok {
        return vec![present];
    }
    vec![present, functional()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_obstacle_has_an_id_and_words_of_its_own() {
        let all = [Reason::Firmware, Reason::Feature, Reason::Idle].map(describe);
        for (at, one) in all.iter().enumerate() {
            assert!(all[at + 1..].iter().all(|other| other.id != one.id));
            assert!(!one.message.is_empty());
        }
    }

    #[test]
    fn a_computer_with_a_hypervisor_has_no_obstacle() {
        let present = hypervisor_present().unwrap_or(false);
        assert_eq!(crate::obstacle().is_none(), present);
    }
}
