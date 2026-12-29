// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a recording holds (ADR 0045): perfetto's configuration text for the categories a host can name. The host never
//! sends such a text itself.

use std::fmt::Write;

use serde_json::Value;

use crate::staging::invalid;

/// The buffers in KiB: the events, and what is read now and then (names of processes, memory), which the events must not
/// push out. The newest stay when one is full.
const EVENTS_KB: u64 = 60 * 1024;
const POLLED_KB: u64 = 4 * 1024;
/// The largest recording: both buffers.
pub const SIZE_LIMIT: u64 = (EVENTS_KB + POLLED_KB) * 1024;

pub struct Category {
    name: &'static str,
    /// Events of the kernel.
    kernel: &'static [&'static str],
    /// Marks of Android's own code and of the apps (`atrace`).
    marks: &'static [&'static str],
    /// Whole data sources.
    sources: &'static [&'static str],
}

const MEMORY_SOURCE: &str = r#"name: "linux.sys_stats" target_buffer: 1 sys_stats_config { meminfo_period_ms: 250 vmstat_period_ms: 250 }"#;

const CATEGORIES: [Category; 5] = [
    Category {
        name: "graphics",
        kernel: &[],
        marks: &["gfx", "view", "wm", "hal"],
        sources: &[r#"name: "android.surfaceflinger.frametimeline" target_buffer: 0"#],
    },
    // Not perfetto's own source of input events: it records what is typed.
    Category { name: "input", kernel: &[], marks: &["input", "view"], sources: &[] },
    Category {
        name: "scheduling",
        kernel: &[
            "sched/sched_switch", "sched/sched_waking", "sched/sched_wakeup_new", "sched/sched_process_exit",
            "sched/sched_process_free", "task/task_newtask", "task/task_rename", "power/cpu_frequency",
            "power/cpu_idle", "power/suspend_resume",
        ],
        marks: &[],
        sources: &[],
    },
    Category {
        name: "memory",
        kernel: &[
            "kmem/rss_stat", "oom/oom_score_adj_update", "vmscan/mm_vmscan_direct_reclaim_begin",
            "vmscan/mm_vmscan_direct_reclaim_end", "vmscan/mm_vmscan_kswapd_wake", "vmscan/mm_vmscan_kswapd_sleep",
        ],
        marks: &["dalvik"],
        sources: &[MEMORY_SOURCE],
    },
    Category {
        name: "binder",
        kernel: &["binder/binder_transaction", "binder/binder_transaction_received"],
        marks: &["aidl"],
        sources: &[],
    },
];

/// The categories of `params`; all of them when it names none.
pub fn categories(params: &Value) -> Result<Vec<&'static Category>, (&'static str, String)> {
    let named = match params.get("categories") {
        None | Some(Value::Null) => return Ok(CATEGORIES.iter().collect()),
        Some(Value::Array(named)) => named,
        Some(_) => return Err(invalid("categories must be a list")),
    };
    if named.is_empty() {
        return Ok(CATEGORIES.iter().collect());
    }
    if let Some(other) = named.iter().find(|name| !CATEGORIES.iter().any(|category| **name == category.name)) {
        return Err(invalid(format!("no category {other}")));
    }
    Ok(CATEGORIES.iter().filter(|category| named.iter().any(|name| *name == category.name)).collect())
}

/// The configuration of a recording of `duration_ms`.
pub fn text(duration_ms: u64, categories: &[&Category]) -> String {
    let mut text = format!("duration_ms: {duration_ms}\n");
    for size in [EVENTS_KB, POLLED_KB] {
        let _ = writeln!(text, "buffers {{ size_kb: {size} fill_policy: RING_BUFFER }}");
    }
    text.push_str(
        "data_sources { config { name: \"linux.process_stats\" target_buffer: 1 process_stats_config { \
         scan_all_processes_on_start: true } } }\n",
    );
    for source in categories.iter().flat_map(|category| category.sources) {
        let _ = writeln!(text, "data_sources {{ config {{ {source} }} }}");
    }
    let mut events = String::new();
    for event in categories.iter().flat_map(|category| category.kernel) {
        let _ = writeln!(events, "  ftrace_events: \"{event}\"");
    }
    let mut marks: Vec<&str> = categories.iter().flat_map(|category| category.marks).copied().collect();
    marks.sort_unstable();
    marks.dedup();
    for mark in &marks {
        let _ = writeln!(events, "  atrace_categories: \"{mark}\"");
    }
    if !marks.is_empty() {
        events.push_str("  atrace_apps: \"*\"\n");
    }
    let _ = write!(
        text,
        "data_sources {{ config {{ name: \"linux.ftrace\" target_buffer: 0 ftrace_config {{\n{events}}} }} }}\n"
    );
    text
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn config(params: Value) -> String {
        text(5_000, &categories(&params).unwrap())
    }

    #[test]
    fn one_word_gives_what_belongs_to_it() {
        let text = config(json!({"categories": ["scheduling"]}));
        assert!(text.starts_with("duration_ms: 5000\nbuffers { size_kb: 61440 fill_policy: RING_BUFFER }\n"));
        assert!(text.contains("ftrace_events: \"sched/sched_switch\""));
        assert!(!text.contains("atrace") && !text.contains("binder") && !text.contains("sys_stats"));
        let text = config(json!({"categories": ["graphics"]}));
        assert!(text.contains("frametimeline") && text.contains("atrace_categories: \"gfx\""));
        assert!(!text.contains("ftrace_events"));
    }

    #[test]
    fn everything_without_a_word() {
        let all = config(json!({}));
        assert_eq!(config(json!({"categories": []})), all);
        let named = json!({"categories": ["binder", "memory", "scheduling", "input", "graphics", "input"]});
        assert_eq!(config(named), all);
        assert_eq!(all.matches("atrace_categories: \"view\"").count(), 1);
        assert_eq!(all.matches('{').count(), all.matches('}').count());
    }

    #[test]
    fn nothing_else_can_be_asked_for() {
        for wrong in [json!(["gfx"]), json!(["graphics", "x\" }"]), json!([7]), json!("graphics")] {
            let refusal = categories(&json!({"categories": wrong})).err().unwrap();
            assert_eq!(refusal.0, "invalid_params");
        }
    }
}
