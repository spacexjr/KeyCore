//! Keymap read/write (`GET_KEYMATRIX 0x8A` raw chunks, `SET_KEYMATRIX 0x0A`).
//!
//! The matrix is 8 chunks of 64 bytes = 512 bytes = 128 slots x 4 bytes.
//! A normal key is stored as `[0, 0, usage_id, 0]`.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use super::default_matrix::DEFAULT_MATRIX;
use crate::device::protocol::{self, cmd, Checksum};
use crate::device::Device;

pub const SLOT_COUNT: usize = 128;
pub const KEY_COUNT: usize = 61;
pub const CHUNK_COUNT: u8 = 8;
pub const LAYER_COUNT: u8 = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeySlot {
    /// Matrix slot, 0..=127 (not the physical position).
    pub slot: u8,
    /// HID usage id for simple keys, 0 otherwise.
    pub usage: u16,
    /// `key`, `macro`, `fn`, `combo`, `mt`, `snap`, `recoil`, `mds`, `config`, or `empty`.
    pub kind: String,
    /// Human-readable label.
    pub label: String,
    /// Raw 4-byte matrix entry.
    pub raw: [u8; 4],
}

impl KeySlot {
    pub fn is_empty(&self) -> bool {
        self.kind == "empty"
    }

    pub fn name(&self) -> &str {
        &self.label
    }
}

/// Decode the non-simple 4-byte entries the vendor app understands.
/// Function names come from the vendor `Fw` table; unknown configs stay raw.
fn classify(raw: [u8; 4]) -> (String, String, u16) {
    if raw == [0, 0, 0, 0] {
        return ("empty".into(), "—".into(), 0);
    }
    if raw[0] == 0 && raw[1] == 0 && raw[3] == 0 {
        let usage = raw[2] as u16;
        return ("key".into(), usage_name(usage), usage);
    }
    match raw[0] {
        9 => {
            let macro_type = match raw[1] {
                1 => "on/off",
                2 => "touch/repeat",
                _ => "repeat",
            };
            (
                "macro".into(),
                format!("Macro {} ({macro_type})", raw[2]),
                0,
            )
        }
        10 if raw == [10, 1, 0, 0] => ("fn".into(), "Fn".into(), 0),
        0 => (
            "combo".into(),
            format!("Combo skey={} key={} key2={}", raw[1], raw[2], raw[3]),
            0,
        ),
        24 => (
            "mt".into(),
            format!("MultiTap {} / {} ({}0 ms)", raw[1], raw[2], raw[3]),
            0,
        ),
        22 => (
            "snap".into(),
            format!("Snap/Recoil #{}, key={}", raw[1], raw[2]),
            0,
        ),
        23 => ("mds".into(), format!("MDS #{}, key={}", raw[1], raw[2]), 0),
        11 => ("recoil".into(), "Fire control".into(), 0),
        _ => (
            "config".into(),
            format!(
                "Config {:02x}{:02x}{:02x}{:02x}",
                raw[0], raw[1], raw[2], raw[3]
            ),
            0,
        ),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeymapLayer {
    pub layer: u8,
    pub profile: u8,
    pub slots: Vec<KeySlot>,
}

impl KeymapLayer {
    pub fn keys(&self) -> impl Iterator<Item = &KeySlot> {
        self.slots.iter().filter(|s| !s.is_empty())
    }
}

pub fn parse_slots(data: &[u8]) -> Vec<KeySlot> {
    data.chunks_exact(4)
        .take(SLOT_COUNT)
        .enumerate()
        .map(|(i, c)| {
            let raw = [c[0], c[1], c[2], c[3]];
            let (kind, label, usage) = classify(raw);
            KeySlot {
                slot: i as u8,
                usage,
                kind,
                label,
                raw,
            }
        })
        .collect()
}

pub fn default_layer(layer: u8) -> KeymapLayer {
    KeymapLayer {
        layer,
        profile: 0,
        slots: parse_slots(&DEFAULT_MATRIX),
    }
}

pub fn encode_simple_slot(
    layer: u8,
    profile: u8,
    slot: u8,
    usage: u16,
    enabled: bool,
) -> [u8; protocol::PAYLOAD_LEN] {
    // Simple keys are stored as [0, 0, usage, 0]; usages above 0xFF use a packed
    // encoding that is not implemented yet (callers reject them).
    let cfg = [0, 0, (usage & 0xFF) as u8, 0];
    protocol::make(
        cmd::SET_KEYMATRIX,
        Checksum::Bit7,
        &[
            (1, layer),
            (2, slot),
            (5, u8::from(enabled)),
            (6, profile),
            (8, cfg[0]),
            (9, cfg[1]),
            (10, cfg[2]),
            (11, cfg[3]),
        ],
    )
}

impl Device {
    /// Read one layer (8 raw chunks).
    pub fn read_keymap(&self, layer: u8, profile: u8) -> Result<KeymapLayer> {
        if layer >= LAYER_COUNT {
            bail!("layer must be 0..={}", LAYER_COUNT - 1);
        }
        let mut data = Vec::with_capacity(SLOT_COUNT * 4);
        for chunk in 0..CHUNK_COUNT {
            let pkt = protocol::make(
                cmd::GET_KEYMATRIX,
                Checksum::Bit7,
                &[(1, layer), (2, 255), (3, chunk), (4, profile)],
            );
            let resp = self.read_chunk(&pkt)?;
            data.extend_from_slice(&resp);
        }
        Ok(KeymapLayer {
            layer,
            profile,
            slots: parse_slots(&data),
        })
    }

    pub fn write_key_slot(
        &self,
        layer: u8,
        profile: u8,
        slot: u8,
        usage: u16,
        apply: bool,
    ) -> Result<[u8; protocol::PAYLOAD_LEN]> {
        if slot as usize >= SLOT_COUNT {
            bail!("slot must be < {SLOT_COUNT}");
        }
        if usage > 0xFF {
            bail!("only simple HID usages 0..=0xFF are supported by the simple writer");
        }
        let pkt = encode_simple_slot(layer, profile, slot, usage, true);
        if apply {
            self.write(&pkt)?;
        }
        Ok(pkt)
    }
}

/// Human-readable name for common HID keyboard usage ids.
pub fn usage_name(usage: u16) -> String {
    let name = match usage {
        0 => "None",
        0x04..=0x1D => {
            // A..Z
            return ((b'A' + (usage as u8 - 0x04)) as char).to_string();
        }
        0x1E..=0x26 => {
            // 1..9
            return ((b'1' + (usage as u8 - 0x1E)) as char).to_string();
        }
        0x27 => "0",
        0x28 => "Enter",
        0x29 => "Esc",
        0x2A => "Backspace",
        0x2B => "Tab",
        0x2C => "Space",
        0x2D => "-",
        0x2E => "=",
        0x2F => "[",
        0x30 => "]",
        0x31 => "\\",
        0x32 => "NonUS#",
        0x33 => ";",
        0x34 => "'",
        0x35 => "`",
        0x36 => ",",
        0x37 => ".",
        0x38 => "/",
        0x39 => "CapsLock",
        0x3A => "F1",
        0x3B => "F2",
        0x3C => "F3",
        0x3D => "F4",
        0x3E => "F5",
        0x3F => "F6",
        0x40 => "F7",
        0x41 => "F8",
        0x42 => "F9",
        0x43 => "F10",
        0x44 => "F11",
        0x45 => "F12",
        0x46 => "PrintScreen",
        0x47 => "ScrollLock",
        0x48 => "Pause",
        0x49 => "Insert",
        0x4A => "Home",
        0x4B => "PageUp",
        0x4C => "Delete",
        0x4D => "End",
        0x4E => "PageDown",
        0x4F => "Right",
        0x50 => "Left",
        0x51 => "Down",
        0x52 => "Up",
        0x53 => "NumLock",
        0x54 => "Keypad/",
        0x55 => "Keypad*",
        0x56 => "Keypad-",
        0x57 => "Keypad+",
        0x58 => "KeypadEnter",
        0x59..=0x61 => {
            return format!("Keypad{}", usage - 0x58);
        }
        0x62 => "Keypad0",
        0x63 => "Keypad.",
        0x64 => "NonUS\\",
        0x65 => "Application",
        0x66 => "Power",
        0x67 => "Keypad=",
        0x68..=0x73 => "F13-F24",
        0xE0 => "LCtrl",
        0xE1 => "LShift",
        0xE2 => "LAlt",
        0xE3 => "LGui",
        0xE4 => "RCtrl",
        0xE5 => "RShift",
        0xE6 => "RAlt",
        0xE7 => "RGui",
        _ => return format!("Usage(0x{usage:03X})"),
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_matrix_has_61_keys() {
        let layer = default_layer(0);
        assert_eq!(layer.keys().count(), KEY_COUNT);
        assert_eq!(layer.slots.len(), SLOT_COUNT);
        assert_eq!(layer.slots[1].usage, 0x29); // Esc
    }

    #[test]
    fn simple_slot_packet_layout() {
        let pkt = encode_simple_slot(1, 0, 42, 0x04, true);
        assert_eq!(pkt[0], 0x0A);
        assert_eq!(pkt[1], 1);
        assert_eq!(pkt[2], 42);
        assert_eq!(pkt[5], 1);
        assert_eq!(pkt[8..12], [0, 0, 0x04, 0x00]);
        assert!(protocol::checksum_ok(&pkt, Checksum::Bit7));
    }
}
