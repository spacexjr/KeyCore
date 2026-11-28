//! Read-only snapshot of the whole device state.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::device::{Device, Identity};
use crate::features::hall_effect::HallState;
use crate::features::keymap::{KeymapLayer, LAYER_COUNT};
use crate::features::macros::MacroInfo;
use crate::features::profiles::Settings;
use crate::features::rgb::{LightState, SideLightState};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub identity: Identity,
    pub settings: Settings,
    pub lighting: LightState,
    pub side_lighting: SideLightState,
    pub keymaps: Vec<KeymapLayer>,
    pub macros: Vec<MacroInfo>,
    pub hall: HallState,
}

impl Device {
    /// Read everything the vendor app can display, without writing anything.
    pub fn read_snapshot(&self, macro_count: u8) -> Result<Snapshot> {
        let keymaps = (0..LAYER_COUNT)
            .map(|layer| self.read_keymap(layer, 0))
            .collect::<Result<Vec<_>>>()?;

        let macro_count = macro_count.max(1);
        let macros = (0..macro_count)
            .map(|i| self.read_macro(i))
            .collect::<Result<Vec<_>>>()?;

        Ok(Snapshot {
            identity: self.identity.clone(),
            settings: self.read_settings()?,
            lighting: self.get_light()?,
            side_lighting: self.get_side_light()?,
            keymaps,
            macros,
            hall: self.read_hall()?,
        })
    }
}
