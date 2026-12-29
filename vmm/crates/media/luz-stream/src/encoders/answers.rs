// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The kept answers. Two streams that ask the same at once get one trial; different questions do not wait for each other.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use luz_platform::media::Codec;

use super::{Found, child};

/// A refusal may pass (all sessions of the encoder in use, a driver being updated): it is asked for again after this.
const REFUSED_FOR: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    /// The graphics card whose textures are encoded; `None`: pictures of the processor.
    pub adapter: Option<u64>,
    pub codec: Codec,
}

type Answer = Result<Found, String>;
type Place = Arc<Mutex<Option<(Instant, Answer)>>>;

#[derive(Default)]
struct Answers {
    places: Mutex<HashMap<Key, Place>>,
}

impl Answers {
    fn get(&self, key: Key, ask: impl FnOnce() -> Answer) -> Answer {
        let place = {
            let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
            places.entry(key).or_default().clone()
        };
        let mut kept = place.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, answer)) = &*kept
            && (answer.is_ok() || at.elapsed() < REFUSED_FOR)
        {
            return answer.clone();
        }
        let answer = ask();
        *kept = Some((Instant::now(), answer.clone()));
        answer
    }

    fn forget(&self) {
        self.places
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

static ANSWERS: LazyLock<Answers> = LazyLock::new(Answers::default);

pub fn hardware_of(key: Key) -> Answer {
    // For tests of the software encoder.
    let software = std::env::var("LUZ_H264_ENCODER").is_ok_and(|kind| kind == "software");
    if software && key.codec == Codec::H264 && key.adapter.is_none() {
        return Err("LUZ_H264_ENCODER asks for the software encoder".into());
    }
    ANSWERS.get(key, || child::ask(key))
}

/// The next question about an encoder is asked anew (`host.check` with `refresh`: another driver, another card).
pub fn forget() {
    ANSWERS.forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encoder_is_tried_once_until_it_is_forgotten() {
        let answers = Answers::default();
        let key = |codec| Key {
            adapter: None,
            codec,
        };
        let found = Found {
            id: "a".into(),
            name: "A".into(),
        };
        assert!(answers.get(key(Codec::Hevc), || Ok(found.clone())).is_ok());
        let again = answers.get(key(Codec::Hevc), || panic!("it is kept"));
        assert_eq!(again, Ok(found));
        let other = answers.get(key(Codec::Av1), || Err("none".into()));
        assert_eq!(other, Err("none".into()), "each codec has its own");
        assert!(answers.get(key(Codec::Av1), || panic!("kept too")).is_err());
        answers.forget();
        let anew = answers.get(key(Codec::Hevc), || Err("gone".into()));
        assert_eq!(anew, Err("gone".into()));
    }
}
