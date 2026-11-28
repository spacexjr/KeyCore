//! KeyCore — native Linux control library for the MonsGeek FUN60 PRO.
//!
//! Protocol reconstructed from MonsGeek Driver v4 500.3.4 and verified against the
//! physical keyboard. See `protocol/reverse_engineering.md`.

pub mod config;
pub mod device;
pub mod features;

pub use device::{Device, Identity};
