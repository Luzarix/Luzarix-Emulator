// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The two channels: control (`list-sensors` → the mask, then the driver's orders) and data (the paced stream of
//! readings).

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use super::readings::{batch, message};
use super::{RATE_HZ, SensorsService, sensor_mask};
use crate::wire;

/// How long `stride` ticks of the model take.
fn period(stride: i64) -> Duration {
    Duration::from_secs_f64(stride as f64 / f64::from(RATE_HZ))
}

impl SensorsService {
    /// Serves the control channel until it closes: answers `list-sensors` with the sensor mask. The driver then opens
    /// its channels anew and gives its orders (`time:`, `set-delay:`, `set:`), which are not followed (the rate comes from
    /// `set_active`) but tell that it listens.
    pub fn serve_control(&self, mut reader: impl Read, mut writer: impl Write) -> io::Result<()> {
        loop {
            let mut header = [0u8; 8];
            if let Err(error) = reader.read_exact(&mut header) {
                return if error.kind() == io::ErrorKind::UnexpectedEof {
                    Ok(())
                } else {
                    Err(error)
                };
            }
            let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
            let mut payload = vec![0u8; size];
            reader.read_exact(&mut payload)?;
            if !payload.starts_with(b"list-sensors") {
                self.listens();
            } else {
                self.starts();
                writer.write_all(&message(format!("{}\n", sensor_mask()).as_bytes()))?;
            }
        }
    }

    fn measure(&self, window: &mut (Instant, u32)) {
        let now = Instant::now();
        let elapsed = now.duration_since(window.0).as_secs_f64();
        if elapsed >= 2.0 {
            self.lock().rate_hz = f64::from(window.1 + 1) / elapsed;
            *window = (now, 0);
        } else {
            window.1 += 1;
        }
    }

    /// Streams readings to the data channel while the gate is open, paced at the stride's rate, until a write fails.
    pub fn serve_data(&self, mut writer: impl Write) -> io::Result<()> {
        let mut deadline = Instant::now();
        let mut window = (Instant::now(), 0u32);
        let (mut tick, mut stride) = (0i64, 1i64);
        loop {
            self.may_send();
            let written = writer.write_all(&batch(&self.readings(tick, stride)));
            self.measure(&mut window);
            self.sent();
            written?;
            stride = i64::from(self.lock().pace.stride());
            let sent = deadline;
            deadline += period(stride);
            let now = Instant::now();
            if self.hurried_before(deadline) {
                let ticks = sent.elapsed().as_secs_f64() * f64::from(RATE_HZ);
                stride = (ticks as i64).clamp(1, stride);
                deadline = Instant::now();
            } else if now.saturating_duration_since(deadline) > Duration::from_secs(1) {
                deadline = now; // fell far behind (host busy, gate closed): start over
            }
            tick += stride;
        }
    }

    /// Starts `sensors-control` and `sensors-data`, each connecting to its channel pipe.
    pub fn start(&self, control_pipe: &str, data_pipe: &str) -> io::Result<()> {
        let (service, pipe) = (self.clone(), control_pipe.to_string());
        wire::spawn("sensors-control", move || {
            let result = wire::connect(&pipe).and_then(|(r, w)| service.serve_control(r, w));
            if let Err(error) = result {
                (service.log)(&format!("sensors: control: {error}"));
            }
        })?;
        let (service, pipe) = (self.clone(), data_pipe.to_string());
        wire::spawn("sensors-data", move || {
            let result = wire::connect(&pipe).and_then(|(_r, w)| service.serve_data(w));
            if let Err(error) = result {
                (service.log)(&format!("sensors: data: {error}"));
            }
        })?;
        Ok(())
    }
}
