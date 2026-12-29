// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Nothing here runs a program: the runners are replaced.

use super::*;

const SYSTEM: &str = r"C:\Windows\System32";

#[test]
fn the_command_lines_are_the_documented_ones() {
    let system = Path::new(SYSTEM);
    let turn_on = turn_on_launch(system);
    assert_eq!(turn_on.program, system.join("dism.exe"));
    assert_eq!(
        turn_on.arguments,
        "/online /enable-feature /featurename:HypervisorPlatform /all /norestart"
    );
    let restart = restart_launch(system);
    assert_eq!(restart.program, system.join("shutdown.exe"));
    assert_eq!(restart.arguments, "/r /t 0");
}

#[test]
fn exit_codes_and_a_refused_consent_have_a_meaning() {
    let turned = |ended| {
        turn_on_with(Path::new(SYSTEM), |launch| {
            assert!(launch.program.ends_with("dism.exe"));
            Ok(ended)
        })
        .unwrap()
    };
    assert_eq!(turned(Ended::Code(0)), TurnOn::RestartNeeded);
    assert_eq!(turned(Ended::Code(3010)), TurnOn::RestartNeeded);
    assert_eq!(turned(Ended::Code(87)), TurnOn::Failed { code: 87 });
    assert_eq!(turned(Ended::Refused), TurnOn::Refused);
    let failed = serde_json::to_value(TurnOn::Failed { code: 87 }).unwrap();
    assert_eq!(
        failed,
        serde_json::json!({ "result": "failed", "code": 87 })
    );
}

#[test]
fn a_program_that_does_not_start_is_an_error() {
    let missing = |_: &Launch| Err(io::Error::from(io::ErrorKind::NotFound));
    assert!(
        turn_on_with(Path::new(SYSTEM), missing)
            .unwrap_err()
            .message
            .contains("DISM")
    );
    assert!(restart_with(Path::new(SYSTEM), missing).is_err());
    assert!(restart_with(Path::new(SYSTEM), |_| Ok(Ended::Code(0))).is_ok());
    let refused = restart_with(Path::new(SYSTEM), |_| Ok(Ended::Code(1190))).unwrap_err();
    assert!(refused.message.contains("1190"));
}
