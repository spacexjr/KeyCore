//! Discovery of the FUN60 PRO HID interfaces.
//!
//! The keyboard exposes three interfaces with the same VID/PID. Interface 2 carries
//! the vendor Feature report used for all commands, so it is tried first.

use anyhow::{bail, Result};
use hidapi::HidApi;

pub const VID: u16 = 0x3151;
pub const PID: u16 = 0x5029;
pub const PREFERRED_INTERFACE: i32 = 2;

#[derive(Debug, Clone)]
pub struct Candidate {
    pub interface: i32,
    pub path: String,
    pub product: Option<String>,
}

impl Candidate {
    fn priority(&self) -> u8 {
        if self.interface == PREFERRED_INTERFACE {
            0
        } else {
            1
        }
    }
}

/// Enumerate matching interfaces, ordered with interface 2 first.
pub fn find(api: &HidApi) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = api
        .device_list()
        .filter(|info| info.vendor_id() == VID && info.product_id() == PID)
        .map(|info| Candidate {
            interface: info.interface_number(),
            path: info.path().to_string_lossy().into_owned(),
            product: info.product_string().map(str::to_owned),
        })
        .collect();
    out.sort_by_key(Candidate::priority);
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// Return the ordered candidates or a helpful error if none exist.
pub fn find_or_error(api: &HidApi) -> Result<Vec<Candidate>> {
    let found = find(api);
    if found.is_empty() {
        bail!(
            "no MonsGeek FUN60 PRO found (VID {:04X}, PID {:04X}). \
             Connect it over USB and check `lsusb`.",
            VID,
            PID
        );
    }
    Ok(found)
}
