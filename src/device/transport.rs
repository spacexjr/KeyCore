//! HID feature-report transport.
//!
//! Interface 2 of the keyboard exposes a single vendor Feature report:
//! report id 0, 64-byte payload (`06 ff ff 09 02 a1 01 ... 95 40 75 08 b1 02`).

use anyhow::{bail, Result};
use hidapi::{HidDevice, HidError};

use super::protocol::PAYLOAD_LEN;

/// Report id used by the control interface. The descriptor declares no report IDs,
/// so each transfer is prefixed with 0x00.
pub const REPORT_ID: u8 = 0x00;

pub struct Transport {
    dev: HidDevice,
    /// Number of bytes the last get_feature_report returned (for diagnostics).
    pub last_read_len: std::cell::Cell<usize>,
}

impl Transport {
    pub fn new(dev: HidDevice) -> Self {
        Self {
            dev,
            last_read_len: std::cell::Cell::new(0),
        }
    }

    /// Send a 64-byte payload as feature report 0.
    pub fn send(&self, payload: &[u8; PAYLOAD_LEN]) -> Result<()> {
        let mut buf = [0u8; PAYLOAD_LEN + 1];
        buf[0] = REPORT_ID;
        buf[1..].copy_from_slice(payload);
        self.dev
            .send_feature_report(&buf)
            .map_err(|e| anyhow::anyhow!("send_feature_report failed: {e}"))?;
        Ok(())
    }

    /// Read the feature report and return the 64-byte payload (report id stripped).
    pub fn read(&self) -> Result<[u8; PAYLOAD_LEN]> {
        let mut buf = [0u8; PAYLOAD_LEN + 1];
        buf[0] = REPORT_ID;
        let n = self
            .dev
            .get_feature_report(&mut buf)
            .map_err(|e| map_read_err(e))?;
        self.last_read_len.set(n);

        // hidraw returns the report id as byte 0 (65 bytes total). Some hidapi
        // backends strip it and return 64 bytes; support both.
        let mut out = [0u8; PAYLOAD_LEN];
        if n >= PAYLOAD_LEN + 1 {
            out.copy_from_slice(&buf[1..PAYLOAD_LEN + 1]);
        } else if n == PAYLOAD_LEN {
            out.copy_from_slice(&buf[..PAYLOAD_LEN]);
        } else if n > 0 {
            let take = n.min(PAYLOAD_LEN);
            out[..take].copy_from_slice(&buf[..take]);
        } else {
            bail!("empty feature report read");
        }
        Ok(out)
    }
}

fn map_read_err(e: HidError) -> anyhow::Error {
    let msg = e.to_string();
    if msg.contains("Permission") || msg.contains("permission") {
        anyhow::anyhow!(
            "permission denied opening the HID device; install udev/99-monsgeek-fun60pro.rules \
             and re-plug the keyboard ({msg})"
        )
    } else {
        anyhow::anyhow!("get_feature_report failed: {msg}")
    }
}

/// Hint shown when no usable interface could be opened.
pub fn open_hint() -> &'static str {
    "could not open the keyboard. Check that it is connected over USB and that the \
     udev rules are installed (see README)."
}
