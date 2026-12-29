// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `input.*`: touches, keys, text and gamepad state.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Phase of one touch pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TouchAction {
    Down,
    Move,
    Up,
    Cancel,
}

/// One pointer event in display pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TouchEvent {
    pub action: TouchAction,
    /// Pointer slot, 0–9.
    #[schemars(range(max = 9))]
    pub pointer: u8,
    pub x: u32,
    pub y: u32,
    /// 0.0–1.0; 1.0 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub pressure: Option<f32>,
}

/// Params of `input.touch`: events delivered in order as one batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TouchParams {
    /// Display index, 0 by default.
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub display: u8,
    #[schemars(length(min = 1, max = 256))]
    pub events: Vec<TouchEvent>,
}

/// What happens to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KeyAction {
    /// Down and up.
    Press,
    Down,
    Up,
}

/// Params of `input.key`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyParams {
    /// Linux input key name (`KEY_HOMEPAGE`: Android's Home, `KEY_BACK`, `KEY_POWER`, `KEY_A`).
    #[schemars(regex(pattern = r"^(KEY|BTN)_[A-Z0-9_]+$"))]
    pub key: String,
    pub action: KeyAction,
}

/// Params of `input.text`: Unicode text typed through the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextParams {
    #[schemars(length(min = 1, max = 65536))]
    pub text: String,
}

/// Params of `input.gamepad`: the whole state of the gamepad; what is left out is at rest (ADR 0042). A state that holds
/// something lasts 3 s: a client that holds a button repeats it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GamepadParams {
    /// Pressed buttons: `BTN_A` (bottom), `BTN_B` (right), `BTN_X` (left), `BTN_Y` (top), `BTN_TL`, `BTN_TR`, `BTN_SELECT`,
    /// `BTN_START`, `BTN_MODE`, `BTN_THUMBL`, `BTN_THUMBR`.
    #[serde(default)]
    pub buttons: Vec<String>,
    /// Axes: `ABS_X`, `ABS_Y` (left stick), `ABS_Z`, `ABS_RZ` (right stick), `ABS_HAT0X`, `ABS_HAT0Y` (directional pad), each -1 to 1
    /// with right and down positive; `ABS_BRAKE` (left trigger), `ABS_GAS` (right trigger), 0 to 1.
    #[serde(default)]
    pub axes: BTreeMap<String, f32>,
}
