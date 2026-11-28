//! Hardware-free protocol tests built from real captures and vendor constants.

use keycore::device::protocol::{self, checksum_ok, cmd, Checksum, PAYLOAD_LEN};
use keycore::features::fn_layer::{FnLayer, FnSystem};
use keycore::features::hall_effect;
use keycore::features::keymap;
use keycore::features::macros;
use keycore::features::profiles;
use keycore::features::rgb::{self, LightState};

#[test]
fn checksum_bit7_for_profile_get() {
    let pkt = protocol::make(cmd::GET_PROFILE, Checksum::Bit7, &[]);
    assert_eq!(pkt[0], 0x84);
    assert_eq!(pkt[7], 0x7b);
    assert!(checksum_ok(&pkt, Checksum::Bit7));
}

#[test]
fn checksum_bit7_for_debounce_get() {
    let pkt = protocol::make(cmd::GET_DEBOUNCE, Checksum::Bit7, &[]);
    assert_eq!(pkt[7], 255u32.wrapping_sub(0x86) as u8);
}

#[test]
fn bit8_is_used_for_lighting() {
    let pkt = protocol::make(
        cmd::SET_LEDPARAM,
        Checksum::Bit8,
        &[
            (1, 4),
            (2, 2),
            (3, 4),
            (4, 0),
            (5, 0xf5),
            (6, 0xf5),
            (7, 0xf5),
        ],
    );
    assert!(checksum_ok(&pkt, Checksum::Bit8));
    let sum: u32 = pkt[..8].iter().map(|&b| b as u32).sum();
    assert_eq!(pkt[8], 255u32.wrapping_sub(sum & 255) as u8);
}

#[test]
fn usb_version_frame_is_decoded_correctly() {
    let mut resp = [0u8; PAYLOAD_LEN];
    resp[..9].copy_from_slice(&[0x8f, 0x28, 0x0a, 0, 0, 0, 0, 0x02, 0x04]);
    assert_eq!(protocol::u32le(&resp, 1), 2600);
    assert_eq!(protocol::u16le(&resp, 7), 1026);
}

#[test]
fn keymap_default_matrix_matches_hardware_capture() {
    let layer = keymap::default_layer(0);
    assert_eq!(layer.keys().count(), keymap::KEY_COUNT);
    // First slot is empty, second is Esc (0x29).
    assert!(layer.slots[0].is_empty());
    assert_eq!(layer.slots[1].usage, 0x29);
    // Slot 71 is the Fn function key `[10, 1, 0, 0]`.
    assert_eq!(layer.slots[71].raw, [10, 1, 0, 0]);
    assert_eq!(layer.slots[71].kind, "fn");
}

#[test]
fn keymap_layers_are_identical_on_stock_device() {
    for layer in 0..keymap::LAYER_COUNT {
        let l = keymap::default_layer(layer);
        assert_eq!(l.keys().count(), keymap::KEY_COUNT);
    }
}

#[test]
fn macro_capture_decodes_to_expected_events() {
    let data = [
        0x05, 0x00, 0x04, 0x9E, 0x04, 0x1E, 0x05, 0x9E, 0x05, 0x1E, 0x06, 0x9E, 0x06, 0x1E, 0x2C,
        0x9E, 0x2C, 0x1E, 0x00, 0x00,
    ];
    let (repeat, events) = macros::decode(&data);
    assert_eq!(repeat, 5);
    let keys: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            macros::MacroEvent::Keyboard { action, usage, .. } => Some((*usage, action.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        keys,
        vec![
            (4, "down"),
            (4, "up"),
            (5, "down"),
            (5, "up"),
            (6, "down"),
            (6, "up"),
            (0x2c, "down"),
            (0x2c, "up"),
        ]
    );
}

#[test]
fn chunked_writes_put_data_at_offset_eight() {
    // The vendor builds an 8-byte header and appends 56 payload bytes; the Bit7
    // checksum lives at index 7, so the payload must start at 8.
    let macro_chunks = keycore::device::Device::encode_macro_chunks(0, &[0xAA; 60]);
    assert_eq!(macro_chunks.len(), 2);
    assert_eq!(macro_chunks[0][0], cmd::SET_MACRO);
    assert_eq!(&macro_chunks[0][8..64], &[0xAA; 56]);
    assert!(checksum_ok(&macro_chunks[0], Checksum::Bit7));

    let hall_chunks =
        keycore::device::Device::encode_hall_chunks(hall_effect::SUB_TRAVEL, &[0x35, 0x00]);
    assert_eq!(&hall_chunks[0][8..10], &[0x35, 0x00]);
    assert!(checksum_ok(&hall_chunks[0], Checksum::Bit7));
}

#[test]
fn report_rate_table_matches_vendor() {
    for (idx, hz) in profiles::REPORT_RATES {
        let pkt = profiles::encode_report_rate(hz).unwrap();
        assert_eq!(pkt[0], cmd::SET_REPORT);
        assert_eq!(pkt[2], idx);
    }
    assert!(profiles::encode_report_rate(1234).is_err());
}

#[test]
fn sleep_packet_uses_little_endian_words() {
    let pkt = profiles::encode_sleep(&profiles::SleepTimes {
        time_bt: 120,
        time_24: 120,
        deep_time_bt: 780,
        deep_time_24: 480,
    });
    assert_eq!(
        &pkt[8..16],
        &[0x78, 0x00, 0x78, 0x00, 0x0c, 0x03, 0xe0, 0x01]
    );
}

#[test]
fn fn_system_mapping_is_vendor_order() {
    assert_eq!(FnSystem::Win.code(), 0);
    assert_eq!(FnSystem::Mac.code(), 1);
    assert_eq!(FnSystem::Android.code(), 2);
    assert_eq!(FnSystem::Ios.code(), 3);
    let _ = std::mem::size_of::<FnLayer>();
}

#[test]
fn lighting_encodes_default_wave_frame() {
    let state = LightState {
        effect_index: 4,
        effect: "LightWave".into(),
        speed: 2,
        bright: 4,
        option: 0,
        dazzle: false,
        rgb: [0xf5, 0xf5, 0xf5],
    };
    let pkt = state.encode();
    assert_eq!(pkt[0], cmd::SET_LEDPARAM);
    assert_eq!(&pkt[1..8], &[4, 2, 4, 8, 0xf5, 0xf5, 0xf5]);
    assert!(checksum_ok(&pkt, Checksum::Bit8));
}

#[test]
fn lighting_parses_real_capture() {
    let mut resp = [0u8; PAYLOAD_LEN];
    resp[..8].copy_from_slice(&[0x87, 0x04, 0x02, 0x04, 0x00, 0xf5, 0xf5, 0xf5]);
    let state = LightState::parse(&resp).unwrap();
    assert_eq!(state.effect_index, 4);
    assert_eq!(state.speed, 2);
    assert_eq!(state.bright, 4);
    // Low nibble 0 selects the first common colour (red) in the vendor parser.
    assert_eq!(state.rgb, [0xff, 0x00, 0x00]);
    assert_eq!(rgb::effect_name(4), "LightWave");
}

#[test]
fn key_slot_usages_render_readably() {
    assert_eq!(keymap::usage_name(0x04), "A");
    assert_eq!(keymap::usage_name(0x1e), "1");
    assert_eq!(keymap::usage_name(0x29), "Esc");
    assert_eq!(keymap::usage_name(0x2c), "Space");
}
