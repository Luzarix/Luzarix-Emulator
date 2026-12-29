// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The services of one device and how they feed each other: the modem holds the phone at the ear for the sensors, the
//! GNSS fix moves them, the agent tells the battery about the screen and applies the network conditions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{fs, io};

use luz_agent::health::HealthWatcher;
use luz_agent::{Agent, AgentClient, AgentKey, Log as LogFn, PipeConnector, Signal};
use luz_camera::Cameras;
use luz_device::log::Log;
use luz_device::spec::{DeviceSpec, SoundPath};
use luz_device::vm::{ADB_GUEST_PORT, AGENT_KEY_PORT, GAMEPAD, GAMEPAD_FILE};
use luz_hal_host::battery::{BatteryService, ScreenFn};
use luz_hal_host::gnss::GnssService;
use luz_hal_host::modem::{Modem, ModemOptions};
use luz_hal_host::sensors::{InCallFn, SensorsService, local_time_at};
use luz_links::sinks::{LIGHTS_PORT, TOMBSTONE_PORT};
use luz_links::{Gamepad, InputDevice, Keyboard, NetStack, Touchscreen, adb, sinks};
use luz_signals::netconditions::NetConditions;
use luz_signals::network::Network;
use luz_signals::subscriber::Subscriber;
use luz_sound::Sound;
use luz_time::TimeKeeper;
use luz_video::VideoDecoding;
use serde_json::{Value, json};

use super::power::Power;
use super::region::Region;
use super::{DeviceSlot, cameras, saved, sound, through_agent, videos};

/// The folder the guest's tombstones go to.
pub const TOMBSTONES: &str = "tombstones";

/// Contacts on the touchscreen: the tracking id of each pointer that is down.
#[derive(Default)]
pub struct Contacts {
    pub down: HashMap<u8, i32>,
    pub last_id: i32,
}

pub struct Parts {
    pub log: LogFn,
    pub slot: DeviceSlot,
    pub net: Network,
    pub stack: Option<Arc<NetStack>>,
    /// The RIL runs in every network mode; [`Parts::modem`] is the mobile network the host controls.
    radio: Arc<Modem>,
    pub touch: Touchscreen,
    pub contacts: Mutex<Contacts>,
    pub keyboard: Arc<Keyboard>,
    /// With `devices.gamepad` and a runtime pack that can give one.
    pub gamepad: Option<Gamepad>,
    pub gnss: GnssService,
    pub sensors: SensorsService,
    pub battery: BatteryService,
    pub sound_path: SoundPath,
    /// With [`SoundPath::Runtime`].
    pub sound: Option<Sound>,
    /// With an image whose cameras take their pictures from here.
    pub cameras: Option<Cameras>,
    /// With an image whose apps' videos are decoded here.
    pub videos: Option<Arc<VideoDecoding>>,
    pub key: AgentKey,
    pub agent: Arc<AgentClient>,
    pipe_prefix: String,
    pub clock: TimeKeeper,
    pub conditions: Arc<Mutex<NetConditions>>,
    pub health: HealthWatcher,
    pub power: Power,
    pub keep_screen_on: bool,
    pub region: Region,
    /// A client asked the device to stop, or the VM ended.
    pub stopping: Arc<Signal>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Parts {
    /// The services of the device of `spec`, nothing serving yet but the input pipes crosvm opens at its start.
    pub fn open(
        spec: &DeviceSpec,
        log: &Log,
        net: Network,
        stack: Option<Arc<NetStack>>,
        slot: &DeviceSlot,
    ) -> Result<Parts, String> {
        let log: LogFn = Arc::new(log.sink());
        let mobile = net.mode == "mobile";
        let region = Region::of(spec, &net);
        let radio = radio(spec, &net, region.told_by_network(), &log)?;
        let position = region.first_position(spec, &net)?;
        let gnss = GnssService::new(position, Some(spec.device_dir.clone()));
        let phone = radio.clone();
        // A screen kept on keeps the phone in the hand during calls: at the ear the proximity sensor would turn it off.
        let in_call = (mobile && !spec.keep_screen_on)
            .then(|| Arc::new(move || phone.in_voice_call()) as InCallFn);
        let sensors = SensorsService::open(
            Some(&spec.device_dir),
            Some(gnss.clone()),
            in_call,
            local_time_at(i64::from(region.offset())),
            log.clone(),
        )
        .map_err(|e| format!("sensors: {e}"))?;
        let battery = BatteryService::open(&spec.device_dir, log.clone())
            .map_err(|e| format!("battery: {e}"))?;
        let key = saved::agent_key(spec).map_err(|e| format!("agent key: {e}"))?;
        let agent = through_agent::agent(spec, &key, &log, slot);
        let input = |name: &str| {
            InputDevice::serve(&spec.pipe(name)).map_err(|e| format!("{name} pipe: {e}"))
        };
        Ok(Parts {
            slot: slot.clone(),
            touch: Touchscreen::new(input("touch")?, spec.dpi),
            contacts: Mutex::default(),
            keyboard: Arc::new(Keyboard::new(input("keyboard")?)),
            gamepad: gamepad(spec, &input)?,
            gnss,
            sensors,
            battery,
            sound_path: spec.sound,
            sound: sound::open(spec, &log, slot)?,
            cameras: cameras::open(spec, &log, slot)?,
            videos: videos::open(spec, &log),
            key,
            pipe_prefix: spec.pipe_prefix(),
            clock: TimeKeeper::new(agent.clone(), log.clone()),
            conditions: through_agent::conditions(
                spec,
                &net,
                mobile.then(|| radio.clone()),
                &agent,
                &log,
            ),
            health: through_agent::health(spec, &agent, &log, slot),
            power: Power::new(through_agent::render(spec, &agent, &log)?, log.clone()),
            agent,
            net,
            stack,
            radio,
            keep_screen_on: spec.keep_screen_on,
            region,
            stopping: Arc::new(Signal::new()),
            log,
        })
    }

    /// The mobile network of the device; none in the other network modes.
    pub fn modem(&self) -> Option<&Arc<Modem>> {
        (self.net.mode == "mobile").then_some(&self.radio)
    }

    /// A session of its own on one of the agent's other ports (`TRANSFER_PORT`, `EVENTS_PORT`), for calls that take long; it
    /// opens with the first call and ends when dropped.
    pub fn own_session(&self, port: u32) -> AgentClient {
        let connector = PipeConnector::vsock(&self.pipe_prefix, port);
        AgentClient::new(Box::new(connector), self.key.clone(), Box::new(|_, _| {}))
            .absent(self.agent.is_absent())
    }

    /// Serves the board's channels; crosvm starts next.
    pub fn serve(&self, spec: &DeviceSpec) -> io::Result<()> {
        let prefix = spec.pipe_prefix();
        self.radio.serve(&prefix)?;
        self.gnss
            .start(&spec.pipe("hvc7"), &spec.pipe("hvc6"), self.log.clone())?;
        self.sensors
            .start(&spec.pipe("hvc18"), &spec.pipe("hvc19"))?;
        self.battery
            .start(&spec.pipe("battery"), Some(self.screen()))?;
        self.key
            .serve(&spec.pipe(&format!("hvc{AGENT_KEY_PORT}")))?;
        let tombstones = spec.file(TOMBSTONES);
        sinks::start(&prefix, LIGHTS_PORT, TOMBSTONE_PORT, &tombstones)?;
        let render = self.power.render.clone();
        let on_use = Arc::new(move || render.drive());
        adb::start(&prefix, ADB_GUEST_PORT, spec.adb_port, on_use)?;
        Ok(())
    }

    /// Whether Android's screen is on (agent `power.state`); unknown before the boot.
    fn screen(&self) -> ScreenFn {
        let (slot, agent) = (self.slot.clone(), self.agent.clone());
        Arc::new(move || {
            if !slot.get().is_some_and(|device| device.console.booted()) {
                return Ok(None);
            }
            let state = agent
                .call("power.state", json!({}), Duration::from_secs(10))
                .map_err(|error| error.to_string())?;
            Ok(Some(
                state.get("awake").and_then(Value::as_bool) == Some(true),
            ))
        })
    }
}

/// The gamepad, and the file crosvm makes its input device of.
fn gamepad(
    spec: &DeviceSpec,
    input: &dyn Fn(&str) -> Result<InputDevice, String>,
) -> Result<Option<Gamepad>, String> {
    if !spec.gamepad {
        return Ok(None);
    }
    let description = Gamepad::description().to_string();
    fs::write(spec.file(GAMEPAD_FILE), description).map_err(|e| format!("{GAMEPAD_FILE}: {e}"))?;
    Ok(Some(Gamepad::new(input(GAMEPAD)?)))
}

/// Android's phone process waits for the radio HAL in every mode; without a mobile network it finds no SIM card.
fn radio(
    spec: &DeviceSpec,
    net: &Network,
    time_zone: Option<&str>,
    log: &LogFn,
) -> Result<Arc<Modem>, String> {
    let mobile = net.mode == "mobile";
    let mut subscriber = match &net.subscriber {
        Some(subscriber) if mobile => subscriber.clone(),
        _ => Subscriber::absent(&net.imei),
    };
    // The network tells a phone the time zone; it says the chosen one.
    if let Some(zone) = time_zone.filter(|_| mobile) {
        subscriber.timezone = zone.into();
    }
    let options = ModemOptions {
        log: log.clone(),
        trace: Some(spec.file("modem.log")),
        sim_inserted: mobile,
    };
    let modem = Modem::new(subscriber, options).map_err(|e| format!("modem: {e}"))?;
    Ok(Arc::new(modem))
}
