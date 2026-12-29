// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! LVMP 1.12 methods (`docs/lvmp.md`, "Methods"): the `Call` enum and its schema table.

use super::types::agent::{
    AgentHealth, ClipboardText, GoogleId, LocaleParams, PropParams, RootParams, TimezoneParams,
    UiTree, UiTreeParams,
};
use super::types::audio::{AudioInputParams, AudioListenInfo, AudioOutputParams, AudioStatus};
use super::types::biometric::{BiometricStatus, BiometricTouchParams};
use super::types::camera::{CameraSourceParams, CameraStatus, Webcams};
use super::types::common::{DisplaySelector, Empty};
use super::types::display::{
    DisplayConfig, DisplayInfo, DisplayList, FrameRingInfo, RotateParams, ScreenshotParams,
    ScreenshotResult, StreamId, StreamStartParams,
};
use super::types::health::HealthReport;
use super::types::input::{GamepadParams, KeyParams, TextParams, TouchParams};
use super::types::net::{ConditionsParams, ConditionsStatus, NetStats, NetStatus, ProxyParams};
use super::types::package::{PackageChunk, PackageFiles, PackageParams, PackageReadParams};
use super::types::probe::{ProbeParams, ProbeReport};
use super::types::session::{HelloParams, HelloResult};
use super::types::signals::{
    BatteryParams, BatteryState, CallParams, GnssLocation, MotionParams, MotionState,
    NetworkGenerationParams, NetworkGenerationResult, SensorValues, SignalParams, SmsParams,
};
use super::types::snapshot::{DeleteResult, SnapshotInfo, SnapshotList, SnapshotName};
use super::types::trace::{TraceParams, TraceResult};
use super::types::transfer::{
    AppInstallParams, AppInstallResult, FilePutParams, FilePutResult, TransferId,
};
use super::types::vm::{
    PowerModeParams, ShutdownParams, TimeSyncResult, VmPower, VmStatsResult, VmStatusResult,
};
use crate::wire_catalog;

wire_catalog! {
    /// A method call: the `method` and `params` members of a request.
    enum Call, table METHODS {
        "session.hello" => SessionHello(HelloParams) -> HelloResult;

        "vm.status" => VmStatus -> VmStatusResult;
        "vm.pause" => VmPause -> Empty;
        "vm.resume" => VmResume -> Empty;
        "vm.shutdown" => VmShutdown(ShutdownParams) -> Empty;
        "vm.kill" => VmKill -> Empty;
        "vm.suspend" => VmSuspend -> SnapshotInfo;
        "vm.stats" => VmStats -> VmStatsResult;
        "vm.power_mode.set" => VmPowerModeSet(PowerModeParams) -> VmPower;
        "vm.time.sync" => VmTimeSync -> TimeSyncResult;
        "vm.health" => VmHealth -> HealthReport;

        "snapshot.save" => SnapshotSave(SnapshotName) -> SnapshotInfo;
        "snapshot.load" => SnapshotLoad(SnapshotName) -> Empty;
        "snapshot.list" => SnapshotList -> SnapshotList;
        "snapshot.delete" => SnapshotDelete(SnapshotName) -> DeleteResult;
        "snapshot.golden.prepare" => SnapshotGoldenPrepare -> SnapshotInfo;

        "input.touch" => InputTouch(TouchParams) -> Empty;
        "input.key" => InputKey(KeyParams) -> Empty;
        "input.text" => InputText(TextParams) -> Empty;
        "input.gamepad" => InputGamepad(GamepadParams) -> Empty;

        "display.info" => DisplayInfo -> DisplayList;
        "display.configure" => DisplayConfigure(DisplayConfig) -> DisplayInfo;
        "display.rotate" => DisplayRotate(RotateParams) -> DisplayInfo;
        "display.stream.start" => DisplayStreamStart(StreamStartParams) -> StreamId;
        "display.stream.stop" => DisplayStreamStop(StreamId) -> Empty;
        "display.window.open" => DisplayWindowOpen(DisplaySelector) -> Empty;
        "display.window.close" => DisplayWindowClose(DisplaySelector) -> Empty;
        "display.screenshot" => DisplayScreenshot(ScreenshotParams) -> ScreenshotResult;
        "display.frames" => DisplayFrames(DisplaySelector) -> FrameRingInfo;

        "gnss.location.set" => GnssLocationSet(GnssLocation) -> Empty;
        "sensor.set" => SensorSet(SensorValues) -> Empty;
        "modem.sms.deliver" => ModemSmsDeliver(SmsParams) -> Empty;
        "modem.call" => ModemCall(CallParams) -> Empty;
        "sensor.model.set" => SensorModelSet(MotionParams) -> MotionState;
        "sensor.model.status" => SensorModelStatus -> MotionState;
        "battery.set" => BatterySet(BatteryParams) -> BatteryState;
        "battery.status" => BatteryStatus -> BatteryState;
        "modem.signal.set" => ModemSignalSet(SignalParams) -> Empty;
        "modem.network.set" => ModemNetworkSet(NetworkGenerationParams) -> NetworkGenerationResult;

        "net.proxy.set" => NetProxySet(ProxyParams) -> Empty;
        "net.stats" => NetStats -> NetStats;
        "net.status" => NetStatus -> NetStatus;
        "net.conditions.set" => NetConditionsSet(ConditionsParams) -> ConditionsStatus;
        "net.conditions.status" => NetConditionsStatus -> ConditionsStatus;

        "agent.health" => AgentHealth -> AgentHealth;
        "agent.root.set" => AgentRootSet(RootParams) -> Empty;
        "agent.prop.apply" => AgentPropApply(PropParams) -> Empty;
        "agent.locale.set" => AgentLocaleSet(LocaleParams) -> Empty;
        "agent.timezone.set" => AgentTimezoneSet(TimezoneParams) -> Empty;
        "agent.clipboard.get" => AgentClipboardGet -> ClipboardText;
        "agent.clipboard.set" => AgentClipboardSet(ClipboardText) -> Empty;
        "agent.ui.tree" => AgentUiTree(UiTreeParams) -> UiTree;
        "agent.google.id" => AgentGoogleId -> GoogleId;
        "agent.package.files" => AgentPackageFiles(PackageParams) -> PackageFiles;
        "agent.package.read" => AgentPackageRead(PackageReadParams) -> PackageChunk;
        "agent.trace" => AgentTrace(TraceParams) -> TraceResult;

        "audio.status" => AudioStatus -> AudioStatus;
        "audio.output.set" => AudioOutputSet(AudioOutputParams) -> AudioStatus;
        "audio.input.set" => AudioInputSet(AudioInputParams) -> AudioStatus;
        "audio.listen" => AudioListen -> AudioListenInfo;

        "camera.status" => CameraStatus -> CameraStatus;
        "camera.source.set" => CameraSourceSet(CameraSourceParams) -> CameraStatus;
        "camera.webcams" => CameraWebcams -> Webcams;

        "biometric.status" => BiometricStatus -> BiometricStatus;
        "biometric.touch" => BiometricTouch(BiometricTouchParams) -> Empty;

        "app.install" => AppInstall(AppInstallParams) -> AppInstallResult;
        "file.put" => FilePut(FilePutParams) -> FilePutResult;
        "transfer.cancel" => TransferCancel(TransferId) -> Empty;

        "probe" => Probe(ProbeParams) -> ProbeReport;
    }
}
