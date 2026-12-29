// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where in the world the device is (ADR 0053): the time zone Android gets, the hour its light sensor goes by, and the
//! place of a device that was nowhere yet.

use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use luz_agent::{Agent, AgentError, CALL_TIMEOUT};
use luz_device::spec::DeviceSpec;
use luz_hal_host::gnss::Position;
use luz_hal_host::zones::{country_zone, zone_offset};
use luz_platform::time_zone;
use luz_signals::network::Network;
use luz_signals::places;
use serde_json::json;

/// `time_zone` of `device.json` for the one of this computer.
const COMPUTER: &str = "computer";
/// The time zone Android was given last, in the device folder.
const GIVEN: &str = "time-zone";

pub struct Region {
    /// For Android; none: it keeps what it has, or a mobile network tells it.
    zone: Option<String>,
    /// Seconds its clock is ahead of UTC.
    offset: i32,
    given: PathBuf,
}

impl Region {
    pub fn of(spec: &DeviceSpec, net: &Network) -> Region {
        let given = spec.device_dir.join(GIVEN);
        if spec.time_zone.as_deref() == Some(COMPUTER) {
            return Region {
                zone: time_zone::name(),
                offset: time_zone::utc_offset_seconds(),
                given,
            };
        }
        let zone = spec.time_zone.clone();
        let country = country(net).map(|country| country_zone(country).to_string());
        // Android goes by the last one it was given, and by GMT before that.
        let kept = || fs::read_to_string(&given).ok();
        let known = zone.clone().or(country).or_else(kept);
        Region {
            offset: known.map_or(0, |zone| seconds_ahead(&zone)),
            zone,
            given,
        }
    }

    pub fn offset(&self) -> i32 {
        self.offset
    }

    /// The time zone the mobile network of the device tells it, when somebody chose one.
    pub fn told_by_network(&self) -> Option<&str> {
        self.zone.as_deref()
    }

    /// Where the device was last, or a place near `spec.place`, of its SIM's country or of its time zone.
    pub fn first_position(&self, spec: &DeviceSpec, net: &Network) -> Result<Position, String> {
        let near = spec.place.map(|place| (place.latitude, place.longitude));
        let place = places::initial(&spec.device_dir, near, country(net), self.offset / 3600)
            .map_err(|e| format!("location: {e}"))?;
        Ok(Position::at(
            place.latitude,
            place.longitude,
            place.altitude_m,
        ))
    }

    /// Gives Android the time zone when it is another one than last time: what a person sets on the device stays. The one
    /// given now, if any.
    pub fn settle(&self, agent: &dyn Agent, mobile: bool) -> Result<Option<&str>, AgentError> {
        if mobile {
            // The network tells it. Back on Wi-Fi the device is given that of there again.
            let _ = fs::remove_file(&self.given);
            return Ok(None);
        }
        let given = fs::read_to_string(&self.given).ok();
        let Some(zone) = self
            .zone
            .as_deref()
            .filter(|zone| given.as_deref() != Some(*zone))
        else {
            return Ok(None);
        };
        agent.call("timezone.set", json!({ "zone": zone }), CALL_TIMEOUT)?;
        // Not written: it is given again at the next start.
        let _ = fs::write(&self.given, zone);
        Ok(Some(zone))
    }
}

/// The country of the SIM card.
fn country(net: &Network) -> Option<&str> {
    let subscriber = net.subscriber.as_ref().filter(|_| net.mode == "mobile");
    subscriber.map(|subscriber| subscriber.country.as_str())
}

fn seconds_ahead(zone: &str) -> i32 {
    i32::try_from(zone_offset(zone, SystemTime::now()).0).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use serde_json::Value;

    use super::*;

    /// Android as far as it is told a time zone.
    #[derive(Default)]
    struct Guest(Mutex<Vec<String>>);

    impl Agent for Guest {
        fn call(&self, method: &str, params: Value, _: Duration) -> Result<Value, AgentError> {
            assert_eq!(method, "timezone.set");
            self.0
                .lock()
                .unwrap()
                .push(params["zone"].as_str().unwrap().into());
            Ok(json!({}))
        }
    }

    struct Device(PathBuf);

    impl Drop for Device {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Device {
        fn new(name: &str) -> Device {
            let dir =
                std::env::temp_dir().join(format!("luz-region-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Device(dir)
        }

        fn starts(&self, network: Value, members: Value) -> (Region, Network, DeviceSpec) {
            let mut spec = json!({ "uuid": "u", "name": "n", "device_dir": self.0, "image_dir": "i", "crosvm": "c",
                "network": network });
            for (member, value) in members.as_object().unwrap() {
                spec[member] = value.clone();
            }
            let spec: DeviceSpec = serde_json::from_value(spec).unwrap();
            let net = luz_signals::network::resolve(&spec.device_dir, Some(&spec.network)).unwrap();
            (Region::of(&spec, &net), net, spec)
        }
    }

    #[test]
    fn android_is_given_a_time_zone_once() {
        let device = Device::new("once");
        let guest = Guest::default();
        let wifi = || json!({ "mode": "wifi" });
        let zone = |name: &str| json!({ "time_zone": name });
        let (region, ..) = device.starts(wifi(), zone("Asia/Tokyo"));
        assert_eq!(region.offset(), 9 * 3600);
        assert_eq!(region.settle(&guest, false).unwrap(), Some("Asia/Tokyo"));
        assert_eq!(region.settle(&guest, false).unwrap(), None);
        let (region, ..) = device.starts(wifi(), json!({}));
        assert_eq!(
            region.settle(&guest, false).unwrap(),
            None,
            "nobody knows it"
        );
        assert_eq!(region.offset(), 9 * 3600, "Android keeps it");
        let mobile = json!({ "mode": "mobile", "mobile": { "country": "DE" } });
        let (region, ..) = device.starts(mobile, json!({}));
        assert_eq!(region.told_by_network(), None);
        assert!([3600, 7200].contains(&region.offset()));
        assert_eq!(region.settle(&guest, true).unwrap(), None);
        let (region, ..) = device.starts(wifi(), zone("Asia/Tokyo"));
        assert_eq!(region.settle(&guest, false).unwrap(), Some("Asia/Tokyo"));
        assert_eq!(guest.0.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_device_that_was_nowhere_is_near_the_place_it_goes_online_from() {
        let place = json!({ "place": { "latitude": 60.17, "longitude": 24.94 } });
        let device = Device::new("near");
        let (region, net, spec) = device.starts(json!({ "mode": "wifi" }), place);
        assert_eq!(region.offset(), 0, "nothing tells where this computer is");
        region.first_position(&spec, &net).unwrap();
        let kept = places::load(&spec.device_dir).unwrap();
        assert!((kept.latitude - 60.17).abs() < 0.04 && (kept.longitude - 24.94).abs() < 0.04);
    }
}
