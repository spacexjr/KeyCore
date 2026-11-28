//! Packet construction and checksums.
//!
//! A request is a 64-byte feature-report payload whose first byte is the command.
//! Two checksum modes exist (see `protocol/reverse_engineering.md` §2):
//!
//! * `Bit7`: `pkt[7] = 255 - (sum(pkt[0..7]) & 255)`
//! * `Bit8`: `pkt[8] = 255 - (sum(pkt[0..8]) & 255)`

pub const PAYLOAD_LEN: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checksum {
    Bit7,
    Bit8,
}

/// Command opcodes confirmed from the vendor bundles.
pub mod cmd {
    // setters
    pub const SET_RESET: u8 = 0x01; // never sent
    pub const SET_REPORT: u8 = 0x03;
    pub const SET_PROFILE: u8 = 0x04;
    pub const SET_DEBOUNCE: u8 = 0x06;
    pub const SET_LEDPARAM: u8 = 0x07;
    pub const SET_SLEDPARAM: u8 = 0x08;
    pub const SET_KBOPTION: u8 = 0x09;
    pub const SET_KEYMATRIX: u8 = 0x0A;
    pub const SET_MACRO: u8 = 0x0B;
    pub const SET_USERPIC: u8 = 0x0C;
    pub const SET_FN: u8 = 0x10;
    pub const SET_SLEEPTIME: u8 = 0x11;
    pub const SET_MAGNETISM_REPORT: u8 = 0x1B;
    pub const SET_MAGNETISM_CAL: u8 = 0x1C;
    pub const SET_MAXIMUM_CALIBRATION: u8 = 0x1E;
    pub const SET_SKU: u8 = 0x4B;
    pub const SET_MULTI_MAGNETISM: u8 = 0x65;

    // getters
    pub const GET_REPORT: u8 = 0x83;
    pub const GET_PROFILE: u8 = 0x84;
    pub const GET_LEDONOFF: u8 = 0x85;
    pub const GET_DEBOUNCE: u8 = 0x86;
    pub const GET_LEDPARAM: u8 = 0x87;
    pub const GET_SLEDPARAM: u8 = 0x88;
    pub const GET_KBOPTION: u8 = 0x89;
    pub const GET_KEYMATRIX: u8 = 0x8A;
    pub const GET_MACRO: u8 = 0x8B;
    pub const GET_USERPIC: u8 = 0x8C;
    pub const GET_USB_VERSION: u8 = 0x8F;
    pub const GET_FN: u8 = 0x90;
    pub const GET_SLEEPTIME: u8 = 0x91;
    pub const GET_AUTOOSEN: u8 = 0x97;
    pub const GET_MULTI_MAGNETISM: u8 = 0xE5;
    pub const GET_FEATURE_LIST: u8 = 0xE6;
    pub const GET_OLED_VERSION: u8 = 0xAD;
    pub const GET_MLED_VERSION: u8 = 0xAE;
}

/// Fill in the checksum for `mode` in place.
pub fn finalize(pkt: &mut [u8; PAYLOAD_LEN], mode: Checksum) {
    match mode {
        Checksum::Bit7 => {
            let sum: u32 = pkt[..7].iter().map(|&b| b as u32).sum();
            pkt[7] = (255u32 - (sum & 255)) as u8;
        }
        Checksum::Bit8 => {
            let sum: u32 = pkt[..8].iter().map(|&b| b as u32).sum();
            pkt[8] = (255u32 - (sum & 255)) as u8;
        }
    }
}

/// Verify the checksum for `mode`.
pub fn checksum_ok(pkt: &[u8; PAYLOAD_LEN], mode: Checksum) -> bool {
    match mode {
        Checksum::Bit7 => {
            let sum: u32 = pkt[..7].iter().map(|&b| b as u32).sum();
            pkt[7] == (255u32 - (sum & 255)) as u8
        }
        Checksum::Bit8 => {
            let sum: u32 = pkt[..8].iter().map(|&b| b as u32).sum();
            pkt[8] == (255u32 - (sum & 255)) as u8
        }
    }
}

/// Build a packet: command byte, sparse byte fields, then checksum.
pub fn make(cmd: u8, mode: Checksum, fields: &[(usize, u8)]) -> [u8; PAYLOAD_LEN] {
    let mut pkt = [0u8; PAYLOAD_LEN];
    pkt[0] = cmd;
    for &(idx, value) in fields {
        debug_assert!(idx < PAYLOAD_LEN);
        pkt[idx] = value;
    }
    finalize(&mut pkt, mode);
    pkt
}

/// Build a packet containing a contiguous data block (used by chunked writes).
pub fn make_with_data(
    cmd: u8,
    mode: Checksum,
    fields: &[(usize, u8)],
    offset: usize,
    data: &[u8],
) -> [u8; PAYLOAD_LEN] {
    let mut pkt = make(cmd, mode, fields);
    for (i, &b) in data.iter().enumerate() {
        if offset + i < PAYLOAD_LEN {
            pkt[offset + i] = b;
        }
    }
    finalize(&mut pkt, mode);
    pkt
}

pub fn u16le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

pub fn u32le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_checksum_matches_capture() {
        // GET_PROFILE request captured from the vendor app: 84 .. .. .. .. .. .. 7b
        let pkt = make(cmd::GET_PROFILE, Checksum::Bit7, &[]);
        assert_eq!(pkt[0], 0x84);
        assert_eq!(pkt[7], 0x7B);
        assert!(checksum_ok(&pkt, Checksum::Bit7));
    }

    #[test]
    fn usb_version_response_checksum_is_not_required() {
        // 8f 28 0a 00 00 00 00 02 04 .. : byte 7 is version low, not a checksum.
        let mut resp = [0u8; PAYLOAD_LEN];
        resp[..9].copy_from_slice(&[0x8F, 0x28, 0x0A, 0, 0, 0, 0, 0x02, 0x04]);
        assert!(!checksum_ok(&resp, Checksum::Bit7));
        assert_eq!(u32le(&resp, 1), 2600);
        assert_eq!(u16le(&resp, 7), 1026);
    }

    #[test]
    fn bit8_light_packet() {
        let pkt = make(
            cmd::SET_LEDPARAM,
            Checksum::Bit8,
            &[
                (1, 4),
                (2, 2),
                (3, 4),
                (4, 0x77),
                (5, 0xFF),
                (6, 0x00),
                (7, 0x00),
            ],
        );
        assert!(checksum_ok(&pkt, Checksum::Bit8));
        assert_eq!(
            pkt[8],
            255u32.wrapping_sub((7 + 4 + 2 + 4 + 0x77 + 0xFFu32) & 255) as u8
        );
    }
}
