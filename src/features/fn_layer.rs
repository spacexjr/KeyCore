//! FN-layer remapping (`GET_FN 0x90` raw chunks, `SET_FN 0x10`).
//!
//! Request: `[0x90, system, layer, 0xFF, chunk]`, 8 chunks = 512 bytes.
//! `system` encoding differs from `GET_KBOPTION`: win 0, mac 1, android 2, ios 3.
//!
//! The default content matches `defaultFnMatrix` (win) and `defaultFnMacMatrix`
//! (mac) except for a few slots.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use super::keymap::{parse_slots, KeySlot};
use crate::device::protocol::{self, cmd, Checksum};
use crate::device::Device;

pub const CHUNK_COUNT: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FnSystem {
    Win,
    Mac,
    Android,
    Ios,
}

impl FnSystem {
    pub fn code(self) -> u8 {
        match self {
            FnSystem::Win => 0,
            FnSystem::Mac => 1,
            FnSystem::Android => 2,
            FnSystem::Ios => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FnSystem::Win => "win",
            FnSystem::Mac => "mac",
            FnSystem::Android => "android",
            FnSystem::Ios => "ios",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "win" | "windows" => Some(FnSystem::Win),
            "mac" | "macos" => Some(FnSystem::Mac),
            "android" => Some(FnSystem::Android),
            "ios" => Some(FnSystem::Ios),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FnLayer {
    pub system: String,
    pub layer: u8,
    pub slots: Vec<KeySlot>,
}

impl Device {
    /// Read the FN layer for `system` and `layer` (8 raw chunks).
    pub fn read_fn(&self, system: FnSystem, layer: u8) -> Result<FnLayer> {
        let mut data = Vec::with_capacity(512);
        for chunk in 0..CHUNK_COUNT {
            let pkt = protocol::make(
                cmd::GET_FN,
                Checksum::Bit7,
                &[(1, system.code()), (2, layer), (3, 255), (4, chunk)],
            );
            let resp = self.read_chunk(&pkt)?;
            data.extend_from_slice(&resp);
        }
        Ok(FnLayer {
            system: system.name().to_string(),
            layer,
            slots: parse_slots(&data),
        })
    }

    /// Encode a single-slot FN remap (`SET_FN`, simple form).
    pub fn encode_fn_slot(
        system: FnSystem,
        layer: u8,
        slot: u8,
        usage: u16,
    ) -> Result<[u8; protocol::PAYLOAD_LEN]> {
        if slot >= 128 {
            bail!("slot must be < 128");
        }
        if usage > 0xFF {
            bail!("only simple HID usages 0..=0xFF are supported");
        }
        Ok(protocol::make(
            cmd::SET_FN,
            Checksum::Bit7,
            &[
                (1, system.code()),
                (2, layer),
                (3, slot),
                (8, 0),
                (9, 0),
                (10, (usage & 0xFF) as u8),
                (11, 0),
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_codes_match_vendor() {
        assert_eq!(FnSystem::Win.code(), 0);
        assert_eq!(FnSystem::Mac.code(), 1);
        assert_eq!(FnSystem::Android.code(), 2);
        assert_eq!(FnSystem::Ios.code(), 3);
    }

    #[test]
    fn fn_slot_packet_layout() {
        let pkt = Device::encode_fn_slot(FnSystem::Mac, 1, 5, 0x04).unwrap();
        assert_eq!(pkt[0], 0x10);
        assert_eq!(pkt[1], 1);
        assert_eq!(pkt[2], 1);
        assert_eq!(pkt[3], 5);
        assert_eq!(pkt[8..12], [0, 0, 0x04, 0]);
        assert!(protocol::checksum_ok(&pkt, Checksum::Bit7));
    }
}
