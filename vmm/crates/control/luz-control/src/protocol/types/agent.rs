// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `agent.*`: operations carried out by `luzarix-agent` inside the guest.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Result of `agent.health` and payload of the `agent.health_changed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentHealth {
    /// The agent holds its vsock channel open.
    pub connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub boot_completed: bool,
}

/// Result of `agent.google.id` (1.5, ADR 0012): the Google Services Framework id the device got at its check-in
/// with Google — what the registration of an uncertified device asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoogleId {
    /// Decimal digits; `null` while the device has no Google services or has not checked in yet.
    #[schemars(regex(pattern = r"^[0-9]{1,20}$"))]
    pub gsf_id: Option<String>,
}

/// Params of `agent.root.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RootParams {
    pub enabled: bool,
}

/// Params of `agent.prop.apply`: system properties set by the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PropParams {
    #[schemars(length(min = 1, max = 256))]
    pub props: BTreeMap<String, String>,
}

/// Params of `agent.locale.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocaleParams {
    /// BCP 47 language tag (`en-US`, `ru-RU`).
    #[schemars(regex(pattern = r"^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$"))]
    pub locale: String,
}

/// Params of `agent.timezone.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimezoneParams {
    /// IANA time zone (`Europe/Moscow`, `UTC`).
    #[schemars(length(min = 1, max = 64))]
    pub timezone: String,
}

/// Params of `agent.ui.tree` (lvmp 1.2, ADR 0005).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct UiTreeParams {
    /// Every window (system bars, dialogs, keyboard, popups) instead of the active one.
    #[serde(default)]
    pub windows: bool,
    /// Every window plus the Views the view system draws that accessibility does not show (nodes with
    /// `source="views"`, no texts).
    #[serde(default)]
    pub all: bool,
    /// The generation of the last tree the caller has: an unchanged screen answers `changed: false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Wait up to this long for the UI to settle before reading it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 5000))]
    pub idle_ms: Option<u32>,
}

/// Result of `agent.ui.tree`: the screen's UI tree in the XML of `uiautomator dump`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiTree {
    /// Counts the window and content changes Android reported.
    pub generation: u64,
    /// `false`: the screen did not change since `since`, `xml` is empty.
    pub changed: bool,
    /// Time the guest took to read the tree.
    pub ms: u64,
    pub xml: String,
}

/// Payload of `agent.clipboard_changed` (1.12): an app of the device copied something. The text itself is not in the event:
/// `agent.clipboard.get` fetches it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClipboardChange {
    /// Characters of the text; 0: the clipboard holds none.
    pub characters: u32,
    /// The app marked it as a secret (a password): a client does not take it over by itself.
    pub sensitive: bool,
}

/// Clipboard text: params of `agent.clipboard.set`, result of `agent.clipboard.get` (empty: no text on it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClipboardText {
    /// At most 262144 characters: Android passes the clipboard between its processes in one message.
    #[schemars(length(max = 262_144))]
    pub text: String,
}
