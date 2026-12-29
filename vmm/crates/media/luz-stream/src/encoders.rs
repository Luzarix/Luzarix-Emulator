// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Which codecs this computer can send (ADR 0048). HEVC and AV1 only in hardware, H.264 also on the processor. An encoder
//! counts once it gave a picture; this is tried once per graphics card and codec, and kept.

use std::thread;

use luz_platform::media::Codec;

pub use answers::forget;
use answers::{Key, hardware_of};
pub use child::{SUBCOMMAND, probe_child, probe_with};

mod answers;
mod child;

/// A hardware encoder that runs here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What `luz_platform` opens it by.
    pub id: String,
    pub name: String,
}

/// An encoder for people (`host.check`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub codec: Codec,
    pub name: String,
    pub hardware: bool,
}

/// The hardware encoder of `codec` for a device whose frames are textures of the graphics card `adapter` (its LUID), or
/// pixels. The first question of its kind takes up to a few seconds.
pub fn hardware(adapter: Option<u64>, codec: Codec) -> Result<Found, String> {
    hardware_of(Key { adapter, codec })
}

/// Every codec with its answer, asked at the same time.
fn all(adapter: Option<u64>) -> Vec<(Codec, Result<Found, String>)> {
    thread::scope(|scope| {
        let asked = Codec::ALL.map(|codec| (codec, scope.spawn(move || hardware(adapter, codec))));
        let answers = asked.into_iter().map(|(codec, asked)| {
            let failed = |_| Err("the check of the encoder failed".into());
            (codec, asked.join().unwrap_or_else(failed))
        });
        answers.collect()
    })
}

/// The encoder each codec gets here, best codec first.
pub fn list(adapter: Option<u64>) -> Vec<Listed> {
    let listed = all(adapter).into_iter().filter_map(|(codec, found)| {
        let (name, hardware) = match found {
            Ok(found) => (found.name, true),
            Err(_) if codec == Codec::H264 && adapter.is_none() => (software()?, false),
            Err(_) => return None,
        };
        Some(Listed {
            codec,
            name,
            hardware,
        })
    });
    listed.collect()
}

#[cfg(windows)]
fn software() -> Option<String> {
    luz_platform::media::encoders::software().ok()
}

#[cfg(not(windows))]
fn software() -> Option<String> {
    None
}

/// Whether a device can be sent as `codec`: the reason when it cannot.
pub fn check(adapter: Option<u64>, codec: Codec) -> Result<(), String> {
    if codec == Codec::H264 && adapter.is_none() {
        return Ok(()); // the processor can
    }
    let found = hardware(adapter, codec).map(|_| ());
    found.map_err(|reason| {
        format!(
            "this computer cannot encode the device's screen as {}: {reason}",
            codec.name()
        )
    })
}

/// The codecs of an offer, the one we like best first: the `asked` one, or all that run here.
// Asked by the pipeline, which runs on Windows only for now.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn offered(adapter: Option<u64>, asked: Option<Codec>) -> Result<Vec<Codec>, String> {
    if let Some(codec) = asked {
        return check(adapter, codec).map(|()| vec![codec]);
    }
    let runs = |(codec, found): (Codec, Result<Found, String>)| {
        (found.is_ok() || (codec == Codec::H264 && adapter.is_none())).then_some(codec)
    };
    let codecs: Vec<Codec> = all(adapter).into_iter().filter_map(runs).collect();
    if codecs.is_empty() {
        check(adapter, Codec::H264)?;
    }
    Ok(codecs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offer_has_what_runs_here() {
        let codecs = offered(None, None).unwrap();
        assert_eq!(codecs.last(), Some(&Codec::H264), "it is always there");
        assert!(codecs.iter().all(|&codec| check(None, codec).is_ok()));
        for codec in Codec::ALL {
            match offered(None, Some(codec)) {
                Ok(offered) => assert_eq!(offered, [codec]),
                Err(reason) => {
                    assert!(!codecs.contains(&codec));
                    assert!(reason.contains(codec.name()), "{reason}");
                }
            }
        }
        // What is shown to people is what is offered; without Media Foundation there is no name for the last one.
        let listed: Vec<Codec> = list(None).iter().map(|encoder| encoder.codec).collect();
        assert!(codecs.starts_with(&listed), "{listed:?} {codecs:?}");
    }

    #[test]
    fn a_card_that_is_not_there_encodes_nothing() {
        let nobody = Some(u64::MAX);
        assert_eq!(list(nobody), []);
        let reason = offered(nobody, None).unwrap_err();
        assert!(reason.contains("H.264"), "{reason}");
    }
}
