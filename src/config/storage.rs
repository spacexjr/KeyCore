//! JSON persistence for snapshots and backups.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::device::state::Snapshot;
use crate::device::Identity;
use crate::features::profiles::Settings;
use crate::features::rgb::{LightState, SideLightState};

pub fn config_dir() -> Result<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return Ok(PathBuf::from(xdg).join("keycore"));
        }
    }
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config").join("keycore"))
}

pub fn ensure_config_dir() -> Result<PathBuf> {
    let dir = config_dir()?;
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    let text = serde_json::to_string_pretty(value)?;
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

/// Save a snapshot to `path`, or to a timestamped file in the config directory.
pub fn save_snapshot(snapshot: &Snapshot, path: Option<&Path>) -> Result<PathBuf> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => {
            let dir = ensure_config_dir()?;
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            dir.join(format!("snapshot-{stamp}.json"))
        }
    };
    write_json(&path, snapshot)?;
    Ok(path)
}

/// Small pre-write backup of the scalar settings and lighting.
#[derive(serde::Serialize)]
pub struct ScalarBackup<'a> {
    pub identity: &'a Identity,
    pub settings: &'a Settings,
    pub lighting: &'a LightState,
    pub side_lighting: &'a SideLightState,
}

pub fn save_backup(
    identity: &Identity,
    settings: &Settings,
    lighting: &LightState,
    side_lighting: &SideLightState,
) -> Result<PathBuf> {
    let path = backup_path()?;
    write_json(
        &path,
        &ScalarBackup {
            identity,
            settings,
            lighting,
            side_lighting,
        },
    )?;
    Ok(path)
}

/// Path for a timestamped backup of the current state before applying writes.
pub fn backup_path() -> Result<PathBuf> {
    let dir = ensure_config_dir()?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(dir.join(format!("backup-{stamp}.json")))
}
