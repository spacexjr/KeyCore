//! Macro read/decode (`GET_MACRO 0x8B`, raw chunks) and write (`SET_MACRO 0x0B`).
//!
//! Wire format: 2-byte repeat count (u16 LE), then events. Events step 2 bytes in
//! the common case: `[usage, flags]` where bit 7 = down and low 7 bits = delay in ms
//! (if non-zero). A zero delay field is followed by a u16 LE delay. `0xF9` introduces
//! a 4-byte mouse-move event. The stream ends with `00 00 00 00`.
//!
//! Slots that have never been written read back as `0xFF` (erased flash).

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::device::protocol::{self, cmd, Checksum};
use crate::device::Device;

pub const CHUNK_COUNT: u8 = 4;
pub const MAX_CHUNKS_WRITE: usize = 5;
pub const WRITE_CHUNK: usize = 56;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MacroEvent {
    Keyboard {
        action: String,
        usage: u8,
        name: String,
    },
    MouseButton {
        action: String,
        button: String,
    },
    MouseMove {
        dx: i8,
        dy: i8,
    },
    Delay {
        ms: u16,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroInfo {
    pub index: u8,
    pub repeat: u16,
    pub empty: bool,
    pub events: Vec<MacroEvent>,
    pub raw_hex: String,
}

fn event_key_name(usage: u8) -> String {
    crate::features::keymap::usage_name(usage as u16)
}

fn mouse_button_name(code: u8) -> Option<&'static str> {
    match code {
        240 => Some("Left"),
        241 => Some("Right"),
        242 => Some("Middle"),
        243 => Some("Back"),
        244 => Some("Forward"),
        _ => None,
    }
}

fn read4(data: &[u8], at: usize) -> Option<[u8; 4]> {
    data.get(at..at + 4).map(|s| [s[0], s[1], s[2], s[3]])
}

/// Decode the event stream. Returns `(repeat_count, events)`.
pub fn decode(data: &[u8]) -> (u16, Vec<MacroEvent>) {
    if data.len() < 2 {
        return (0, Vec::new());
    }
    let repeat = u16::from_le_bytes([data[0], data[1]]);
    let mut events = Vec::new();
    if data.len() < 6 {
        return (repeat, events);
    }

    let mut i = 2usize;
    let mut s = match read4(data, i) {
        Some(s) => s,
        None => return (repeat, events),
    };
    i += 4;

    loop {
        if s == [0, 0, 0, 0] {
            break;
        }

        let mut step_back = false;
        if s[0] == 0xF9 {
            events.push(MacroEvent::MouseMove {
                dx: s[2] as i8,
                dy: s[3] as i8,
            });
            let delay = if s[1] != 0 {
                (s[1] >> 1) as u16
            } else if let Some(d) = data.get(i..i + 2) {
                i += 2;
                u16::from_le_bytes([d[0], d[1]])
            } else {
                0
            };
            events.push(MacroEvent::Delay { ms: delay });
        } else {
            if (4..=239).contains(&s[0]) {
                events.push(MacroEvent::Keyboard {
                    action: if s[1] <= 127 { "up" } else { "down" }.to_string(),
                    usage: s[0],
                    name: event_key_name(s[0]),
                });
            } else if let Some(button) = mouse_button_name(s[0]) {
                events.push(MacroEvent::MouseButton {
                    action: if s[1] <= 127 { "up" } else { "down" }.to_string(),
                    button: button.to_string(),
                });
            }

            let delay = if s[1] & 0x7F != 0 {
                step_back = true;
                (s[1] & 0x7F) as u16
            } else {
                u16::from_le_bytes([s[2], s[3]])
            };
            events.push(MacroEvent::Delay { ms: delay });
        }

        // Key/mouse-button events with an inline delay advance by 2 bytes.
        if step_back {
            i -= 2;
        }

        s = match read4(data, i) {
            Some(s) => s,
            None => break,
        };
        i += 4;
    }

    // The vendor drops zero-length delays.
    events.retain(|e| !matches!(e, MacroEvent::Delay { ms: 0 }));
    (repeat, events)
}

fn is_blank(data: &[u8]) -> bool {
    data.iter().all(|&b| b == 0xFF) || data.iter().all(|&b| b == 0x00)
}

impl Device {
    pub fn read_macro(&self, index: u8) -> Result<MacroInfo> {
        let mut data = Vec::with_capacity(CHUNK_COUNT as usize * 64);
        for chunk in 0..CHUNK_COUNT {
            let pkt = protocol::make(cmd::GET_MACRO, Checksum::Bit7, &[(1, index), (2, chunk)]);
            let resp = self.read_chunk(&pkt)?;
            data.extend_from_slice(&resp);
        }
        let empty = is_blank(&data);
        let (repeat, events) = if empty {
            (0, Vec::new())
        } else {
            decode(&data)
        };
        Ok(MacroInfo {
            index,
            repeat,
            empty,
            events,
            raw_hex: protocol::hex(&data),
        })
    }

    /// Encode `data` into `SET_MACRO` chunks (56 payload bytes each, max 5).
    pub fn encode_macro_chunks(index: u8, data: &[u8]) -> Vec<[u8; protocol::PAYLOAD_LEN]> {
        let mut out = Vec::new();
        let chunk_count = data.len().div_ceil(WRITE_CHUNK).min(MAX_CHUNKS_WRITE);
        for chunk in 0..chunk_count {
            let start = chunk * WRITE_CHUNK;
            let end = (start + WRITE_CHUNK).min(data.len());
            let last = u8::from(chunk + 1 == chunk_count);
            out.push(protocol::make_with_data(
                cmd::SET_MACRO,
                Checksum::Bit7,
                &[
                    (1, index),
                    (2, chunk as u8),
                    (3, WRITE_CHUNK as u8),
                    (4, last),
                ],
                8,
                &data[start..end],
            ));
        }
        out
    }

    pub fn write_macro_chunks(
        &self,
        index: u8,
        data: &[u8],
        apply: bool,
    ) -> Result<Vec<[u8; protocol::PAYLOAD_LEN]>> {
        let packets = Self::encode_macro_chunks(index, data);
        if apply {
            for pkt in &packets {
                self.write(pkt)?;
            }
        }
        Ok(packets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_captured_macro() {
        // Real capture: repeat 5, A down/up, B down/up, C down/up, Space down/up, 30 ms.
        let data = [
            0x05, 0x00, 0x04, 0x9E, 0x04, 0x1E, 0x05, 0x9E, 0x05, 0x1E, 0x06, 0x9E, 0x06, 0x1E,
            0x2C, 0x9E, 0x2C, 0x1E, 0x00, 0x00,
        ];
        let (repeat, events) = decode(&data);
        assert_eq!(repeat, 5);
        let keys: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                MacroEvent::Keyboard { action, usage, .. } => Some((*usage, action.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            vec![
                (4, "down".into()),
                (4, "up".into()),
                (5, "down".into()),
                (5, "up".into()),
                (6, "down".into()),
                (6, "up".into()),
                (0x2C, "down".into()),
                (0x2C, "up".into()),
            ]
        );
        let delays: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                MacroEvent::Delay { ms } => Some(*ms),
                _ => None,
            })
            .collect();
        assert!(delays.iter().all(|&d| d == 30));
    }

    #[test]
    fn blank_ff_is_empty() {
        assert!(is_blank(&[0xFF; 256]));
        assert!(is_blank(&[0x00; 256]));
        assert!(!is_blank(&[0x05, 0x00, 0x04, 0x9E]));
    }
}
