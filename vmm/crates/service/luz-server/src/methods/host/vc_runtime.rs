// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `vc_runtime` row of `host.check` (ADR 0026): the Visual C++ runtime (x64) is a prerequisite of the system.
//! What is installed is read by `luz_platform::vc_runtime`; here it becomes a row for people.

use std::io;

use luz_api::types::host::{CheckRow, CheckStatus};
use luz_platform::vc_runtime::{self, Status};

const ROW_ID: &str = "vc_runtime";

/// The row for this computer.
pub(super) fn row() -> CheckRow {
    row_of(vc_runtime::status())
}

fn row_of(status: io::Result<Status>) -> CheckRow {
    match status {
        Ok(status) => CheckRow {
            id: ROW_ID.into(),
            status: if status.is_ready() {
                CheckStatus::Ok
            } else {
                CheckStatus::Blocker
            },
            message: status.message(),
            hint: status.hint(),
        },
        Err(error) => CheckRow {
            id: ROW_ID.into(),
            status: CheckStatus::Unknown,
            message: format!("the Visual C++ runtime could not be checked: {error}"),
            hint: Some(format!(
                "If devices do not start, install Microsoft's Visual C++ Redistributable (x64) from {}.",
                vc_runtime::DOWNLOAD_URL
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use luz_platform::vc_runtime::{Version, classify};

    use super::*;

    fn version(minor: u32, build: u32) -> Version {
        Version {
            major: 14,
            minor,
            build,
        }
    }

    #[test]
    fn a_ready_runtime_is_ok_without_a_hint() {
        let row = row_of(Ok(classify(Some(version(44, 35211)), Vec::new())));
        assert_eq!(row.status, CheckStatus::Ok);
        assert_eq!(row.id, "vc_runtime");
        assert_eq!(row.hint, None);
    }

    #[test]
    fn a_missing_or_old_runtime_blocks_and_names_microsofts_download() {
        for found in [None, Some(version(32, 31332))] {
            let row = row_of(Ok(classify(found, Vec::new())));
            assert_eq!(row.status, CheckStatus::Blocker);
            assert!(
                row.hint
                    .unwrap()
                    .contains("https://aka.ms/vc14/vc_redist.x64.exe")
            );
        }
    }

    #[test]
    fn a_failed_read_is_unknown_not_a_blocker() {
        let row = row_of(Err(io::Error::other("access denied")));
        assert_eq!(row.status, CheckStatus::Unknown);
        assert!(row.message.contains("access denied"));
    }

    #[test]
    fn this_computer_answers_with_a_row() {
        let row = row();
        assert_eq!(row.id, "vc_runtime");
        assert!(!row.message.is_empty());
    }
}
