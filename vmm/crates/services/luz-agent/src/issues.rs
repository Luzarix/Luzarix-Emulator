// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The health watcher's counts: one issue per (kind, process), and the guest's last memory sample.

use serde::Serialize;
use serde_json::{Value, json};

const REASON_LIMIT: usize = 512;

/// One kind of trouble of one process (`HealthIssue` of LVMP 1.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub kind: String,
    pub process: String,
    pub count: i64,
    pub first_ms: i64,
    pub last_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The guest's memory, MiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Memory {
    pub total_mib: i64,
    pub available_mib: i64,
}

/// The keys of issues changed in one poll, each once, in the order of their change.
pub(crate) type Changed = Vec<(String, String)>;

/// Issues in the order they were first seen.
#[derive(Debug, Default)]
pub(crate) struct Issues {
    issues: Vec<Issue>,
    pub(crate) memory: Option<Memory>,
}

impl Issues {
    pub(crate) fn get(&self, kind: &str, process: &str) -> Option<&Issue> {
        self.issues
            .iter()
            .find(|issue| issue.kind == kind && issue.process == process)
    }

    /// Adds `times` to the issue of (`kind`, `process`); an empty process is `unknown`.
    pub(crate) fn count(
        &mut self,
        kind: &str,
        process: &str,
        reason: &str,
        at_ms: i64,
        times: i64,
        changed: &mut Changed,
    ) {
        let process = if process.is_empty() {
            "unknown"
        } else {
            process
        };
        let at = self
            .issues
            .iter()
            .position(|issue| issue.kind == kind && issue.process == process);
        let at = at.unwrap_or_else(|| {
            self.issues.push(Issue {
                kind: kind.to_string(),
                process: process.to_string(),
                count: 0,
                first_ms: at_ms,
                last_ms: at_ms,
                reason: None,
            });
            self.issues.len() - 1
        });
        let issue = &mut self.issues[at];
        issue.count += times;
        issue.first_ms = issue.first_ms.min(at_ms);
        issue.last_ms = issue.last_ms.max(at_ms);
        if !reason.is_empty() {
            issue.reason = Some(reason.chars().take(REASON_LIMIT).collect());
        }
        let key = (kind.to_string(), process.to_string());
        if !changed.contains(&key) {
            changed.push(key);
        }
    }

    /// LVMP `vm.health`: the issues, latest first (ties in the order first seen), and the memory when known.
    pub(crate) fn report(&self) -> Value {
        let mut issues = self.issues.clone();
        issues.sort_by_key(|issue| std::cmp::Reverse(issue.last_ms));
        let mut report = json!({ "issues": issues });
        if let Some(memory) = self.memory {
            report["memory"] = json!(memory);
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_grow_and_keep_their_span() {
        let mut issues = Issues::default();
        let mut changed = Changed::new();
        issues.count("anr", "", "slow", 2000, 1, &mut changed);
        issues.count("anr", "", "", 1000, 2, &mut changed);
        let issue = issues.get("anr", "unknown").unwrap();
        assert_eq!(
            (issue.count, issue.first_ms, issue.last_ms),
            (3, 1000, 2000)
        );
        assert_eq!(issue.reason.as_deref(), Some("slow"));
        assert_eq!(changed, [("anr".to_string(), "unknown".to_string())]);
        issues.count("crash", "a", &"x".repeat(600), 5, 1, &mut changed);
        assert_eq!(
            issues
                .get("crash", "a")
                .unwrap()
                .reason
                .as_ref()
                .map(String::len),
            Some(512)
        );
        let report = issues.report();
        assert_eq!(report["issues"][0]["kind"], "anr");
        assert!(report.get("memory").is_none());
    }
}
