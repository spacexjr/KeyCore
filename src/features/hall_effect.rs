//! Hall-effect (magnetic) channels: read `GET_MULTI_MAGNETISM 0xE5`, write `0x65`.
//!
//! Request: `[cmd, subcommand, 1, page]`; the response is a raw 64-byte page.
//! 16-bit channels are little-endian; travel values are hundredths of a millimetre
//! for this device (USB version 1026 → step multiplier 100).

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::device::protocol::{self, cmd, Checksum};
use crate::device::Device;

pub const SUB_TRAVEL: u8 = 0;
pub const SUB_LIFT_TRAVEL: u8 = 1;
pub const SUB_FIRE_PRESS: u8 = 2;
pub const SUB_FIRE_LIFT: u8 = 3;
pub const SUB_DYNAMIC_TRAVEL: u8 = 4;
pub const SUB_MULTI_TAP: u8 = 5;
pub const SUB_DEAD_ZONE: u8 = 6;
pub const SUB_KEY_MODES: u8 = 7;
pub const SUB_SNAP_BIND: u8 = 9;
pub const SUB_DKS_TRIGGER: u8 = 10;
/// Sub 11 (SOCD direction) is echoed by FUN60 PRO firmware and is not usable.
/// The vendor UI exposes "SnapKey" (labelled SOCD) via sub 9 instead.
pub const SUB_SOCD_BIND_UNSUPPORTED: u8 = 11;
pub const SUB_TOP_DEAD_ZONE: u8 = 251;
pub const SUB_SWITCH_TYPE: u8 = 252;

pub const WRITE_CHUNK: usize = 56;
pub const PAGE: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HallState {
    pub step_multiplier: u16,
    /// 128 values, hundredths of a millimetre divided by the step multiplier.
    pub travel_mm: Vec<f32>,
    pub lift_travel_mm: Vec<f32>,
    pub fire_press_mm: Vec<f32>,
    pub fire_lift_mm: Vec<f32>,
    pub dead_zone_mm: Vec<f32>,
    pub dynamic_travel_mm: Vec<f32>,
    pub top_dead_zone_mm: Vec<f32>,
    /// Multi-tap window in milliseconds (raw byte × 10), one per matrix slot.
    pub multi_tap_ms: Vec<u16>,
    /// Raw key-mode bytes; low 7 bits = mode, bit 7 = fire.
    pub key_modes: Vec<u8>,
    /// SnapKey (vendor's "SOCD") binding: slot index of the paired key, or 255.
    pub snap_bind: Vec<u8>,
    pub switch_type: Vec<u8>,
    pub dks_trigger_modes: Vec<u8>,
}

pub fn mode_name(value: u8) -> &'static str {
    match value & 0x7F {
        0 => "normal",
        2 => "dks",
        3 => "mt",
        4 => "tgl_hold",
        5 => "tgl_dots",
        7 => "snap",
        8 => "socd",
        9 => "turbo",
        _ => "unknown",
    }
}

fn decode_u16(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

fn to_mm(values: &[u16], multiplier: u16) -> Vec<f32> {
    let m = multiplier.max(1) as f32;
    values.iter().map(|&v| v as f32 / m).collect()
}

impl Device {
    fn read_pages(&self, sub: u8, pages: u8) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(pages as usize * PAGE);
        for page in 0..pages {
            let pkt = protocol::make(
                cmd::GET_MULTI_MAGNETISM,
                Checksum::Bit7,
                &[(1, sub), (2, 1), (3, page), (4, 8)],
            );
            let resp = self.read_chunk(&pkt)?;
            out.extend_from_slice(&resp);
        }
        Ok(out)
    }

    pub fn read_hall(&self) -> Result<HallState> {
        let step = self.identity.travel_step_multiplier();
        let travel = decode_u16(&self.read_pages(SUB_TRAVEL, 4)?);
        let lift = decode_u16(&self.read_pages(SUB_LIFT_TRAVEL, 4)?);
        let fire_press = decode_u16(&self.read_pages(SUB_FIRE_PRESS, 4)?);
        let fire_lift = decode_u16(&self.read_pages(SUB_FIRE_LIFT, 4)?);
        let dead_zone = decode_u16(&self.read_pages(SUB_DEAD_ZONE, 4)?);
        let dynamic = decode_u16(&self.read_pages(SUB_DYNAMIC_TRAVEL, 4)?);
        // Sub 5 and 251/252 are raw bytes (one per slot), unlike the two-byte
        // travel channels.
        let multi_tap = self
            .read_pages(SUB_MULTI_TAP, 2)?
            .into_iter()
            .map(|v| (v as u16) * 10)
            .collect();
        let key_modes = self.read_pages(SUB_KEY_MODES, 2)?;
        let snap = self.read_pages(SUB_SNAP_BIND, 2)?;
        let dks = self.read_pages(SUB_DKS_TRIGGER, 8)?;

        let (top_dead_zone, switch_type) = if self.identity.supports_top_dead_zone() {
            let top: Vec<f32> = self
                .read_pages(SUB_TOP_DEAD_ZONE, 2)?
                .into_iter()
                .map(|v| v as f32 / step.max(1) as f32)
                .collect();
            (top, self.read_pages(SUB_SWITCH_TYPE, 2)?)
        } else {
            (Vec::new(), Vec::new())
        };

        Ok(HallState {
            step_multiplier: step,
            travel_mm: to_mm(&travel, step),
            lift_travel_mm: to_mm(&lift, step),
            fire_press_mm: to_mm(&fire_press, step),
            fire_lift_mm: to_mm(&fire_lift, step),
            dead_zone_mm: to_mm(&dead_zone, step),
            dynamic_travel_mm: to_mm(&dynamic, step),
            top_dead_zone_mm: top_dead_zone,
            multi_tap_ms: multi_tap,
            key_modes,
            snap_bind: snap,
            switch_type,
            dks_trigger_modes: dks,
        })
    }

    /// Encode a raw channel as 56-byte `SET_MULTI_MAGNETISM` chunks.
    pub fn encode_hall_chunks(sub: u8, data: &[u8]) -> Vec<[u8; protocol::PAYLOAD_LEN]> {
        let mut out = Vec::new();
        let count = data.len().div_ceil(WRITE_CHUNK).max(1);
        for chunk in 0..count {
            let start = chunk * WRITE_CHUNK;
            let end = (start + WRITE_CHUNK).min(data.len());
            let last = u8::from(chunk + 1 == count);
            out.push(protocol::make_with_data(
                cmd::SET_MULTI_MAGNETISM,
                Checksum::Bit7,
                &[(1, sub), (2, 1), (3, chunk as u8), (4, last)],
                8,
                &data[start..end],
            ));
        }
        out
    }

    /// Single-slot write, as used by the vendor's `_sendMagnetismInfoSimpleCMD`:
    /// `[0x65, sub, 0, slot, last, ck, data @ 8..]`.
    pub fn encode_hall_simple(
        sub: u8,
        slot: u8,
        last: bool,
        data: &[u8],
    ) -> [u8; protocol::PAYLOAD_LEN] {
        protocol::make_with_data(
            cmd::SET_MULTI_MAGNETISM,
            Checksum::Bit7,
            &[(1, sub), (2, 0), (3, slot), (4, u8::from(last))],
            8,
            data,
        )
    }

    fn write_hall_simple(&self, sub: u8, slot: u8, last: bool, data: &[u8]) -> Result<()> {
        self.write(&Self::encode_hall_simple(sub, slot, last, data))
    }

    fn hall_mode(&self, slot: u8) -> Result<u8> {
        if slot >= 128 {
            bail!("slot {slot} outside the 128 magnetic channels");
        }
        self.read_pages(SUB_KEY_MODES, 2)?
            .get(slot as usize)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("short key-mode response"))
    }

    /// Set the low 7 bits of a key's mode without touching its fire flag.
    pub fn set_hall_mode(&self, slot: u8, mode: u8) -> Result<()> {
        if mode > 0x7F {
            bail!("mode must fit in the low 7 bits");
        }
        let next = (self.hall_mode(slot)? & 0x80) | mode;
        self.write_hall_simple(SUB_KEY_MODES, slot, true, &[next])
    }

    /// Turn rapid trigger ("fire") on or off for one key, preserving its mode.
    pub fn set_rapid_trigger(&self, slot: u8, enabled: bool) -> Result<()> {
        let current = self.hall_mode(slot)?;
        let next = if enabled {
            current | 0x80
        } else {
            current & 0x7F
        };
        self.write_hall_simple(SUB_KEY_MODES, slot, true, &[next])
    }

    /// Bind two keys as a SnapKey pair — the FUN60 PRO's implementation of
    /// "SOCD" (simultaneous opposite-direction keys alternate output).
    ///
    /// Exact vendor sequence (`setSnapKeySimple` in 94f3ac01.js):
    /// 1. mode 7 (+ fire) for slot A, last=false
    /// 2. mode 7 (+ fire) for slot B, last=false
    /// 3. sub 9 slot A → B, last=false
    /// 4. sub 9 slot B → A, last=true
    pub fn set_snap(&self, a: u8, b: u8, fire: bool) -> Result<()> {
        if a >= 128 || b >= 128 || a == b {
            bail!("snap requires two distinct slots in 0..127");
        }
        let mode = 7 | if fire { 0x80 } else { 0 };
        self.write_hall_simple(SUB_KEY_MODES, a, false, &[mode])?;
        self.write_hall_simple(SUB_KEY_MODES, b, false, &[mode])?;
        self.write_hall_simple(SUB_SNAP_BIND, a, false, &[b])?;
        std::thread::sleep(std::time::Duration::from_millis(30));
        self.write_hall_simple(SUB_SNAP_BIND, b, true, &[a])
    }

    /// Remove a SnapKey pair, restoring both keys to normal mode and clearing
    /// their bindings (vendor's "恢复按键" path).
    pub fn clear_snap(&self, a: u8, b: u8) -> Result<()> {
        if a >= 128 || b >= 128 || a == b {
            bail!("snap requires two distinct slots in 0..127");
        }
        // Preserve the existing fire bit while restoring normal mode.
        let mode_a = self.hall_mode(a)? & 0x80;
        let mode_b = self.hall_mode(b)? & 0x80;
        self.write_hall_simple(SUB_KEY_MODES, a, false, &[mode_a])?;
        self.write_hall_simple(SUB_KEY_MODES, b, false, &[mode_b])?;
        self.write_hall_simple(SUB_SNAP_BIND, a, false, &[0xFF])?;
        std::thread::sleep(std::time::Duration::from_millis(30));
        self.write_hall_simple(SUB_SNAP_BIND, b, true, &[0xFF])
    }

    /// Write one travel channel for one slot, in millimetres.
    pub fn set_hall_slot_mm(&self, sub: u8, slot: u8, mm: f32) -> Result<()> {
        let step = self.identity.travel_step_multiplier();
        let raw = (mm * step as f32).round();
        if !(0.0..=u16::MAX as f32).contains(&raw) {
            bail!("travel value {mm} mm is out of range");
        }
        self.write_hall_simple(sub, slot, true, &(raw as u16).to_le_bytes())
    }

    /// Encode a millimetre channel using the device's step multiplier.
    pub fn encode_hall_mm(
        sub: u8,
        values_mm: &[f32],
        step: u16,
    ) -> Result<Vec<[u8; protocol::PAYLOAD_LEN]>> {
        if step == 0 {
            bail!("invalid travel step multiplier");
        }
        let mut bytes = Vec::with_capacity(values_mm.len() * 2);
        for &v in values_mm {
            let raw = (v * step as f32).round();
            if !(0.0..=u16::MAX as f32).contains(&raw) {
                bail!("travel value {v} mm is out of range");
            }
            bytes.extend_from_slice(&(raw as u16).to_le_bytes());
        }
        Ok(Self::encode_hall_chunks(sub, &bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_layout() {
        let data = [0x23u8, 0x00, 0xC8, 0x00];
        let chunks = Device::encode_hall_chunks(SUB_TRAVEL, &data);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0][0], 0x65);
        assert_eq!(chunks[0][1], SUB_TRAVEL);
        assert_eq!(chunks[0][2], 1);
        assert_eq!(chunks[0][3], 0);
        assert_eq!(chunks[0][4], 1); // last
        assert_eq!(&chunks[0][8..12], &data);
        assert!(protocol::checksum_ok(&chunks[0], Checksum::Bit7));
    }

    #[test]
    fn single_slot_write_layout() {
        let pkt = Device::encode_hall_simple(SUB_KEY_MODES, 42, true, &[0x88]);
        assert_eq!(pkt[0], 0x65);
        assert_eq!(pkt[2], 0); // single-slot writes use 0, chunked writes use 1
        assert_eq!(pkt[3], 42);
        assert_eq!(pkt[4], 1);
        assert_eq!(pkt[8], 0x88);
        assert!(protocol::checksum_ok(&pkt, Checksum::Bit7));
    }

    #[test]
    fn snap_key_layout() {
        // SnapKey is the FUN60 PRO's SOCD implementation (mode 7, sub 9).
        assert_eq!(mode_name(7), "snap");
        assert_eq!(mode_name(0x87), "snap");
        assert_eq!(mode_name(9), "turbo");
        let pkt = Device::encode_hall_simple(SUB_SNAP_BIND, 7, true, &[21]);
        assert_eq!(pkt[1], SUB_SNAP_BIND);
        assert_eq!(&pkt[8..9], &[21]);
        assert!(protocol::checksum_ok(&pkt, Checksum::Bit7));
    }

    #[test]
    fn mm_conversion() {
        let chunks = Device::encode_hall_mm(SUB_TRAVEL, &[0.35, 3.30], 100).unwrap();
        assert_eq!(&chunks[0][8..12], &[35, 0, 74, 1]);
    }
}
