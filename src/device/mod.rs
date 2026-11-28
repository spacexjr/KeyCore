//! Device connection, request/response handling and identification.

pub mod discovery;
pub mod protocol;
pub mod state;
pub mod transport;

use std::ffi::CString;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use protocol::{cmd, Checksum, PAYLOAD_LEN};
use transport::Transport;

/// Identification data returned by `GET_USB_VERSION` (`0x8F`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Identity {
    /// Device-table id (2600 = `ry5088_akko_fun60_1m_8k`).
    pub device_id: u32,
    /// USB firmware version (`resp[8] << 8 | resp[7]`).
    pub usb_version: u16,
    /// `resp[11] == 1` in the vendor code.
    pub light_sync: bool,
    /// Feature list (`0xE6`) supported only when `resp[1] == 0xAA`.
    pub feature_list_supported: bool,
    /// HID interface number used for control.
    pub interface: i32,
}

impl Identity {
    pub fn is_fun60_pro(&self) -> bool {
        self.device_id == 2600
    }

    /// 100 for USB versions 768..=1279 (this device, version 1026).
    pub fn travel_step_multiplier(&self) -> u16 {
        match self.usb_version {
            v if v < 768 => 10,
            v if v < 1280 => 100,
            _ => 200,
        }
    }

    pub fn supports_top_dead_zone(&self) -> bool {
        self.usb_version >= 1024
    }
}

pub struct Device {
    transport: Transport,
    pub identity: Identity,
}

const SCALAR_TIMEOUT: Duration = Duration::from_millis(700);
const SEND_GAP: Duration = Duration::from_millis(8);
const CHUNK_SETTLE: Duration = Duration::from_millis(35);

impl Device {
    /// Open the first interface that answers `GET_USB_VERSION`.
    pub fn open() -> Result<Self> {
        let api = hidapi::HidApi::new().context("initialising hidapi")?;
        let candidates = discovery::find_or_error(&api)?;

        let mut last_err: Option<anyhow::Error> = None;
        for cand in &candidates {
            let cpath = CString::new(cand.path.clone()).context("invalid HID path")?;
            match api.open_path(&cpath) {
                Ok(dev) => {
                    let mut device = Device {
                        transport: Transport::new(dev),
                        identity: Identity {
                            device_id: 0,
                            usb_version: 0,
                            light_sync: false,
                            feature_list_supported: false,
                            interface: cand.interface,
                        },
                    };
                    match device.read_identity() {
                        Ok(identity) => {
                            device.identity = identity;
                            return Ok(device);
                        }
                        Err(e) => {
                            last_err = Some(e.context(format!(
                                "interface {} ({}) did not answer identification",
                                cand.interface, cand.path
                            )))
                        }
                    }
                }
                Err(e) => {
                    last_err = Some(anyhow::anyhow!(
                        "opening {} (interface {}): {e}",
                        cand.path,
                        cand.interface
                    ));
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow::anyhow!(transport::open_hint())))
    }

    pub fn path_interface(&self) -> i32 {
        self.identity.interface
    }

    /// Send request, then keep reading until the command byte matches `expected`.
    pub fn transact(&self, pkt: &[u8; PAYLOAD_LEN], expected: u8) -> Result<[u8; PAYLOAD_LEN]> {
        self.transport.send(pkt)?;
        let start = Instant::now();
        let mut last;
        loop {
            std::thread::sleep(SEND_GAP);
            let resp = self.transport.read()?;
            last = resp[0];
            if resp[0] == expected {
                return Ok(resp);
            }
            if start.elapsed() >= SCALAR_TIMEOUT {
                bail!(
                    "timeout waiting for response 0x{expected:02x} (last command byte 0x{last:02x})"
                );
            }
        }
    }

    /// Send a chunked request and return the raw 64-byte payload.
    pub fn read_chunk(&self, pkt: &[u8; PAYLOAD_LEN]) -> Result<[u8; PAYLOAD_LEN]> {
        self.transport.send(pkt)?;
        std::thread::sleep(CHUNK_SETTLE);
        let _first = self.transport.read()?;
        std::thread::sleep(Duration::from_millis(6));
        self.transport.read()
    }

    /// Send a command that has no response.
    pub fn write(&self, pkt: &[u8; PAYLOAD_LEN]) -> Result<()> {
        self.transport.send(pkt)?;
        std::thread::sleep(SEND_GAP);
        Ok(())
    }

    /// Build and send a scalar getter request.
    pub fn get(&self, command: u8, extra: &[(usize, u8)]) -> Result<[u8; PAYLOAD_LEN]> {
        let pkt = protocol::make(command, Checksum::Bit7, extra);
        self.transact(&pkt, command)
    }

    fn read_identity(&mut self) -> Result<Identity> {
        let resp = self.get(cmd::GET_USB_VERSION, &[])?;
        let device_id = protocol::u32le(&resp, 1);
        if device_id == 0xFFFF_FFFF || device_id == 0 {
            bail!("device returned an invalid id (0x{device_id:08x})");
        }
        let usb_version = protocol::u16le(&resp, 7);

        // Feature-list support is signalled by 0xAA at resp[1].
        let feature_list_supported = self
            .get(cmd::GET_FEATURE_LIST, &[])
            .map(|r| r[1] == 0xAA)
            .unwrap_or(false);

        Ok(Identity {
            device_id,
            usb_version,
            light_sync: resp[11] == 1,
            feature_list_supported,
            interface: self.identity.interface,
        })
    }
}
