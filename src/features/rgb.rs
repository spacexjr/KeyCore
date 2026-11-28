//! Main and side RGB lighting (`0x07` / `0x08`, checksum Bit8).

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::device::protocol::{self, cmd, Checksum};
use crate::device::Device;

pub const MAX_SPEED: u8 = 4;
// FUN60 PRO inherits from the vendor class `u`, which inverts the base values:
// `DAZZLE = 7`, `NORMAL = 8` (see 1e3e004f.js, `class _0 extends u`).
pub const NORMAL: u8 = 8;
pub const DAZZLE: u8 = 7;
pub const WHITE: u32 = 0x00FF_FFFF;
/// The vendor encodes pure white as 0xFAFFFA in the light report.
pub const WIRE_WHITE: u32 = 0x00FA_FFFA;

pub const LIGHT_EFFECTS: [&str; 26] = [
    "LightOff",
    "LightAlwaysOn",
    "LightBreath",
    "LightNeon",
    "LightWave",
    "LightRipple",
    "Raindrop",
    "Snake",
    "PressAction",
    "Converage",
    "SineWave",
    "Kaleidoscope",
    "LineWave",
    "UserPicture",
    "Laser",
    "CircleWave",
    "Dazzing",
    "RainDown",
    "Meteor",
    "PressActionOff",
    "MusicFollow3",
    "ScreenColor",
    "MusicFollow2",
    "Train",
    "FireWorks",
    "UserColor",
];

/// `COMMONCOLOR` of the class the FUN60 PRO inherits from (not the base class):
/// red, green, blue, orange, purple, yellow, white.
pub const COMMON_COLORS: [(u8, u32); 7] = [
    (0, 0x00FF_0000),
    (1, 0x0000_FF00),
    (2, 0x0000_00FF),
    (3, 0x00FF_8000),
    (4, 0x0077_00FF),
    (5, 0x00FF_FF00),
    (6, 0x00FF_FFFF),
];

pub const SIDE_EFFECTS: [&str; 7] = [
    "LightOff",
    "LightAlwaysOn",
    "LightBreath",
    "LightNeon",
    "LightWave",
    "LightSnake",
    "MusicFollow2",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightState {
    pub effect_index: u8,
    pub effect: String,
    pub speed: u8,
    pub bright: u8,
    pub option: u8,
    pub dazzle: bool,
    pub rgb: [u8; 3],
}

pub fn effect_name(index: u8) -> &'static str {
    LIGHT_EFFECTS
        .get(index as usize)
        .copied()
        .unwrap_or("Unknown")
}

pub fn effect_index(name: &str) -> Option<u8> {
    LIGHT_EFFECTS
        .iter()
        .position(|e| e.eq_ignore_ascii_case(name))
        .map(|i| i as u8)
}

fn wire_rgb(rgb: [u8; 3]) -> [u8; 3] {
    if rgb == [0xFF, 0xFF, 0xFF] {
        [0xFA, 0xFF, 0xFA]
    } else {
        rgb
    }
}

fn display_rgb(rgb: [u8; 3]) -> [u8; 3] {
    if rgb == [0xFA, 0xFF, 0xFA] {
        [0xFF, 0xFF, 0xFF]
    } else {
        rgb
    }
}

impl LightState {
    pub fn encode(&self) -> [u8; protocol::PAYLOAD_LEN] {
        let effect = self.effect_index;
        let mut option_byte = (self.option << 4) | if self.dazzle { DAZZLE } else { NORMAL };
        let mut rgb = wire_rgb(self.rgb);

        match effect {
            13 => {
                // LightUserPicture: no low nibble, fixed colour.
                option_byte = self.option << 4;
                rgb = [0, 200, 200];
            }
            20 | 22 => {
                // MusicFollow3 / MusicFollow2: low nibble 0 or 4.
                option_byte = (self.option << 4) | if self.dazzle { 0 } else { 4 };
            }
            21 => option_byte = 0, // LightScreenColor
            _ => {}
        }

        protocol::make(
            cmd::SET_LEDPARAM,
            Checksum::Bit8,
            &[
                (1, effect),
                (2, MAX_SPEED.saturating_sub(self.speed.min(MAX_SPEED))),
                (3, self.bright),
                (4, option_byte),
                (5, rgb[0]),
                (6, rgb[1]),
                (7, rgb[2]),
            ],
        )
    }

    pub fn parse(resp: &[u8; protocol::PAYLOAD_LEN]) -> Result<Self> {
        let effect_index = resp[1];
        if effect_index as usize >= LIGHT_EFFECTS.len() {
            bail!("device reported unknown light effect {effect_index}");
        }
        let speed = MAX_SPEED.saturating_sub(resp[2].min(MAX_SPEED));
        let option_byte = resp[4];
        let option = option_byte >> 4;
        let low = option_byte & 0x0F;
        let effect = effect_name(effect_index).to_string();

        let mut rgb = display_rgb([resp[5], resp[6], resp[7]]);
        // The low nibble carries NORMAL/DAZZLE or a common-colour index. The vendor
        // applies the palette for every effect except MusicFollow2 and ScreenColor.
        if effect != "MusicFollow2" && effect != "ScreenColor" && low != NORMAL && low != DAZZLE {
            if let Some((_, colour)) = COMMON_COLORS.iter().find(|(i, _)| *i == low) {
                rgb = [
                    ((colour >> 16) & 0xFF) as u8,
                    ((colour >> 8) & 0xFF) as u8,
                    (colour & 0xFF) as u8,
                ];
            }
        }

        let dazzle = if effect == "MusicFollow2" || effect == "MusicFollow3" {
            low == 0
        } else {
            low == DAZZLE
        };

        Ok(Self {
            effect_index,
            effect,
            speed,
            bright: resp[3],
            option,
            dazzle,
            rgb,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SideLightState {
    pub effect_index: u8,
    pub effect: String,
    pub speed: u8,
    pub bright: u8,
    pub option: u8,
    pub dazzle: bool,
    pub rgb: [u8; 3],
}

impl SideLightState {
    pub fn encode(&self) -> [u8; protocol::PAYLOAD_LEN] {
        let effect = self.effect_index.min(6);
        let mut option_byte = (self.option << 4) | if self.dazzle { DAZZLE } else { NORMAL };
        if effect == 3 {
            option_byte = DAZZLE; // Neon
        }
        if effect == 6 {
            option_byte = (self.option << 4) | if self.dazzle { 0 } else { 4 };
        }
        let rgb = wire_rgb(self.rgb);
        protocol::make(
            cmd::SET_SLEDPARAM,
            Checksum::Bit8,
            &[
                (1, effect),
                (2, self.speed),
                (3, self.bright),
                (4, option_byte),
                (5, rgb[0]),
                (6, rgb[1]),
                (7, rgb[2]),
            ],
        )
    }

    pub fn parse(resp: &[u8; protocol::PAYLOAD_LEN]) -> Result<Self> {
        let effect_index = resp[1];
        let effect = SIDE_EFFECTS
            .get(effect_index as usize)
            .copied()
            .unwrap_or("Unknown")
            .to_string();
        let low = resp[4] & 0x0F;
        let mut rgb = display_rgb([resp[5], resp[6], resp[7]]);
        if effect != "MusicFollow2" && low != NORMAL && low != DAZZLE {
            if let Some((_, colour)) = COMMON_COLORS.iter().find(|(i, _)| *i == low) {
                rgb = [
                    ((colour >> 16) & 0xFF) as u8,
                    ((colour >> 8) & 0xFF) as u8,
                    (colour & 0xFF) as u8,
                ];
            }
        }
        Ok(Self {
            effect_index,
            effect,
            speed: resp[2],
            bright: resp[3],
            option: resp[4] >> 4,
            dazzle: low == DAZZLE,
            rgb,
        })
    }
}

impl Device {
    pub fn get_light(&self) -> Result<LightState> {
        let resp = self.get(cmd::GET_LEDPARAM, &[])?;
        LightState::parse(&resp)
    }

    pub fn set_light(&self, state: &LightState) -> Result<()> {
        self.write(&state.encode())
    }

    pub fn get_side_light(&self) -> Result<SideLightState> {
        let resp = self.get(cmd::GET_SLEDPARAM, &[])?;
        SideLightState::parse(&resp)
    }

    pub fn set_side_light(&self, state: &SideLightState) -> Result<()> {
        self.write(&state.encode())
    }
}
