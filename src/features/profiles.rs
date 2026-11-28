//! Profiles and scalar settings: profile, report rate, debounce, sleep, keyboard options.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::device::protocol::{self, cmd, Checksum};
use crate::device::Device;

pub const REPORT_RATES: [(u8, u32); 7] = [
    (0, 8000),
    (1, 4000),
    (2, 2000),
    (3, 1000),
    (4, 500),
    (5, 250),
    (6, 125),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepTimes {
    pub time_bt: u16,
    pub time_24: u16,
    pub deep_time_bt: u16,
    pub deep_time_24: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KbOption {
    pub system: String,
    pub fn_index: u8,
    pub anti_false_touch: bool,
    pub rts_stab_ms: u8,
    pub wasd_swap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub profile: u8,
    pub report_rate_hz: u32,
    pub report_rate_index: u8,
    pub debounce: u8,
    /// Value of `GET_LEDONOFF` byte 1; the vendor base class calls this
    /// `getKbPowerSaveMode`. Meaning is not fully confirmed.
    pub power_save_mode: bool,
    pub sleep: SleepTimes,
    pub kb_option: KbOption,
    pub auto_os_detection: bool,
}

fn system_name(v: u8) -> &'static str {
    match v {
        1 => "mac",
        2 => "ios",
        3 => "android",
        _ => "win",
    }
}

pub fn system_code(name: &str) -> Option<u8> {
    match name.to_ascii_lowercase().as_str() {
        "win" | "windows" => Some(0),
        "mac" | "macos" => Some(1),
        "ios" => Some(2),
        "android" => Some(3),
        _ => None,
    }
}

pub fn report_rate_index(hz: u32) -> Option<u8> {
    REPORT_RATES.iter().find(|(_, v)| *v == hz).map(|(i, _)| *i)
}

// --- pure encoders (used by the CLI so dry-run never touches the device) ---

pub fn encode_profile(profile: u8) -> [u8; protocol::PAYLOAD_LEN] {
    protocol::make(cmd::SET_PROFILE, Checksum::Bit7, &[(1, profile)])
}

pub fn encode_debounce(value: u8) -> [u8; protocol::PAYLOAD_LEN] {
    protocol::make(cmd::SET_DEBOUNCE, Checksum::Bit7, &[(1, value)])
}

pub fn encode_report_rate(hz: u32) -> Result<[u8; protocol::PAYLOAD_LEN]> {
    let idx = report_rate_index(hz).ok_or_else(|| {
        anyhow::anyhow!(
            "unsupported report rate {hz} Hz (allowed: 8000, 4000, 2000, 1000, 500, 250, 125)"
        )
    })?;
    Ok(protocol::make(cmd::SET_REPORT, Checksum::Bit7, &[(2, idx)]))
}

pub fn encode_sleep(s: &SleepTimes) -> [u8; protocol::PAYLOAD_LEN] {
    protocol::make(
        cmd::SET_SLEEPTIME,
        Checksum::Bit7,
        &[
            (8, (s.time_bt & 0xFF) as u8),
            (9, (s.time_bt >> 8) as u8),
            (10, (s.time_24 & 0xFF) as u8),
            (11, (s.time_24 >> 8) as u8),
            (12, (s.deep_time_bt & 0xFF) as u8),
            (13, (s.deep_time_bt >> 8) as u8),
            (14, (s.deep_time_24 & 0xFF) as u8),
            (15, (s.deep_time_24 >> 8) as u8),
        ],
    )
}

pub fn encode_kb_option(o: &KbOption) -> [u8; protocol::PAYLOAD_LEN] {
    // SET_KBOPTION carries fnIndex, anti-false-touch, RTS and WASD swap. The active
    // system is read back in byte 1 but the vendor setter does not write it.
    protocol::make(
        cmd::SET_KBOPTION,
        Checksum::Bit7,
        &[
            (2, o.fn_index),
            (3, u8::from(o.anti_false_touch)),
            (4, o.rts_stab_ms / 25),
            (5, u8::from(o.wasd_swap)),
        ],
    )
}

impl Device {
    pub fn get_profile(&self) -> Result<u8> {
        Ok(self
            .get(cmd::GET_PROFILE, &[])?
            .get(1)
            .copied()
            .unwrap_or(0))
    }

    pub fn set_profile(&self, profile: u8) -> Result<()> {
        self.write(&encode_profile(profile))
    }

    pub fn get_debounce(&self) -> Result<u8> {
        Ok(self
            .get(cmd::GET_DEBOUNCE, &[])?
            .get(1)
            .copied()
            .unwrap_or(0))
    }

    pub fn set_debounce(&self, value: u8) -> Result<()> {
        self.write(&encode_debounce(value))
    }

    pub fn get_power_save_mode(&self) -> Result<bool> {
        Ok(self
            .get(cmd::GET_LEDONOFF, &[])?
            .get(1)
            .copied()
            .unwrap_or(0)
            == 1)
    }

    pub fn get_report_rate_index(&self) -> Result<u8> {
        Ok(self.get(cmd::GET_REPORT, &[])?.get(2).copied().unwrap_or(0))
    }

    pub fn get_report_rate(&self) -> Result<u32> {
        let idx = self.get_report_rate_index()?;
        Ok(REPORT_RATES
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, hz)| *hz)
            .unwrap_or(0))
    }

    pub fn set_report_rate(&self, hz: u32) -> Result<()> {
        self.write(&encode_report_rate(hz)?)
    }

    pub fn get_sleep(&self) -> Result<SleepTimes> {
        let r = self.get(cmd::GET_SLEEPTIME, &[])?;
        Ok(SleepTimes {
            time_bt: protocol::u16le(&r, 8),
            time_24: protocol::u16le(&r, 10),
            deep_time_bt: protocol::u16le(&r, 12),
            deep_time_24: protocol::u16le(&r, 14),
        })
    }

    pub fn set_sleep(&self, s: &SleepTimes) -> Result<()> {
        self.write(&encode_sleep(s))
    }

    pub fn get_kb_option(&self) -> Result<KbOption> {
        let r = self.get(cmd::GET_KBOPTION, &[])?;
        Ok(KbOption {
            system: system_name(r[1]).to_string(),
            fn_index: r[2],
            anti_false_touch: r[3] != 0,
            rts_stab_ms: if r[4] > 5 { 0 } else { r[4] * 25 },
            wasd_swap: r[5] == 1,
        })
    }

    pub fn set_kb_option(&self, o: &KbOption) -> Result<()> {
        self.write(&encode_kb_option(o))
    }

    pub fn get_auto_os(&self) -> Result<bool> {
        Ok(self
            .get(cmd::GET_AUTOOSEN, &[])?
            .get(1)
            .copied()
            .unwrap_or(0)
            == 1)
    }

    pub fn read_settings(&self) -> Result<Settings> {
        let profile = self.get_profile()?;
        let report_rate_index = self.get_report_rate_index()?;
        let report_rate_hz = REPORT_RATES
            .iter()
            .find(|(i, _)| *i == report_rate_index)
            .map(|(_, hz)| *hz)
            .unwrap_or(0);
        Ok(Settings {
            profile,
            report_rate_hz,
            report_rate_index,
            debounce: self.get_debounce()?,
            power_save_mode: self.get_power_save_mode()?,
            sleep: self.get_sleep()?,
            kb_option: self.get_kb_option()?,
            auto_os_detection: self.get_auto_os()?,
        })
    }
}
