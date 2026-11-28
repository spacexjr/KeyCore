//! `keycore` — native Linux control for the MonsGeek FUN60 PRO.
//!
//! All write commands are dry-run unless `--apply` is passed.

use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{ArgAction, Parser, Subcommand};

use keycore::config::storage;
use keycore::device::protocol::{self, PAYLOAD_LEN};
use keycore::device::Device;
use keycore::features::fn_layer::FnSystem;
use keycore::features::profiles::{KbOption, SleepTimes};
use keycore::features::{hall_effect, keymap, profiles, rgb};

#[derive(Parser)]
#[command(
    name = "keycore",
    version,
    about = "KeyCore — native control for the MonsGeek FUN60 PRO (3151:5029)"
)]
struct Cli {
    /// Actually send write commands (default: print the packet only).
    #[arg(long, global = true)]
    apply: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print identification and current settings.
    Info,
    /// Read the full read-only state and save it as JSON.
    Snapshot {
        /// Destination file (default: timestamped file in the config directory).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Number of macro slots to read.
        #[arg(long = "macros", default_value_t = 5)]
        macro_count: u8,
    },
    /// Main RGB lighting.
    Lighting {
        #[command(subcommand)]
        cmd: LightingCmd,
    },
    /// Side RGB lighting.
    SideLighting {
        #[command(subcommand)]
        cmd: SideLightingCmd,
    },
    /// Sleep / power-save timers.
    Sleep {
        #[command(subcommand)]
        cmd: SleepCmd,
    },
    /// Keyboard options (FN index, anti-mistouch, RTS, WASD swap).
    KbOption {
        #[command(subcommand)]
        cmd: KbOptionCmd,
    },
    /// FN-layer remaps.
    Fn {
        #[command(subcommand)]
        cmd: FnCmd,
    },
    /// Active profile.
    Profile {
        #[command(subcommand)]
        cmd: ProfileCmd,
    },
    /// Debounce time.
    Debounce {
        #[command(subcommand)]
        cmd: DebounceCmd,
    },
    /// USB report rate.
    Rate {
        #[command(subcommand)]
        cmd: RateCmd,
    },
    /// Keymap layers.
    Keymap {
        #[command(subcommand)]
        cmd: KeymapCmd,
    },
    /// Macros.
    Macro {
        #[command(subcommand)]
        cmd: MacroCmd,
    },
    /// Hall-effect channels.
    Hall {
        #[command(subcommand)]
        cmd: HallCmd,
    },
}

#[derive(Subcommand)]
enum LightingCmd {
    /// Read the current main lighting.
    Get,
    /// Change main lighting; unset fields keep their current value.
    Set {
        /// Effect name (e.g. LightWave) or index.
        #[arg(long)]
        effect: Option<String>,
        /// 0..=4 (4 = fastest).
        #[arg(long)]
        speed: Option<u8>,
        /// 0..=255.
        #[arg(long)]
        bright: Option<u8>,
        /// Effect-specific option (high nibble of the option byte).
        #[arg(long)]
        option: Option<u8>,
        /// RRGGBB colour.
        #[arg(long)]
        color: Option<String>,
        #[arg(long, action = ArgAction::SetTrue)]
        dazzle: bool,
        #[arg(long = "no-dazzle", action = ArgAction::SetTrue)]
        no_dazzle: bool,
    },
}

#[derive(Subcommand)]
enum SideLightingCmd {
    Get,
    Set {
        /// Effect name (LightOff, LightAlwaysOn, LightBreath, LightNeon, LightWave,
        /// LightSnake, MusicFollow2) or index 0..=6.
        #[arg(long)]
        effect: Option<String>,
        #[arg(long)]
        speed: Option<u8>,
        #[arg(long)]
        bright: Option<u8>,
        #[arg(long)]
        option: Option<u8>,
        #[arg(long)]
        color: Option<String>,
        #[arg(long, action = ArgAction::SetTrue)]
        dazzle: bool,
        #[arg(long = "no-dazzle", action = ArgAction::SetTrue)]
        no_dazzle: bool,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    Get,
    Set { value: u8 },
}

#[derive(Subcommand)]
enum DebounceCmd {
    Get,
    Set { value: u8 },
}

#[derive(Subcommand)]
enum RateCmd {
    Get,
    /// One of 8000, 4000, 2000, 1000, 500, 250, 125.
    Set {
        hz: u32,
    },
}

#[derive(Subcommand)]
enum SleepCmd {
    Get,
    /// Set the four timers; unset values keep their current value.
    Set {
        /// Bluetooth sleep (seconds).
        #[arg(long)]
        bt: Option<u16>,
        /// 2.4 GHz sleep (seconds).
        #[arg(long)]
        wired: Option<u16>,
        /// Bluetooth deep sleep (seconds).
        #[arg(long = "deep-bt")]
        deep_bt: Option<u16>,
        /// 2.4 GHz deep sleep (seconds).
        #[arg(long = "deep-24g")]
        deep_24: Option<u16>,
    },
}

#[derive(Subcommand)]
enum KbOptionCmd {
    Get,
    /// Change keyboard options; unset values keep their current value.
    Set {
        #[arg(long = "fn-index")]
        fn_index: Option<u8>,
        #[arg(long = "anti-false-touch")]
        anti_false_touch: Option<bool>,
        #[arg(long = "rts-stab-ms")]
        rts_stab_ms: Option<u8>,
        #[arg(long = "wasd-swap")]
        wasd_swap: Option<bool>,
    },
}

#[derive(Subcommand)]
enum FnCmd {
    /// Dump an FN layer as JSON.
    Dump {
        /// win, mac, android or ios.
        #[arg(long, default_value = "win")]
        system: String,
        #[arg(long, default_value_t = 0)]
        layer: u8,
    },
    /// Bind one FN-layer slot to a HID usage id.
    Set {
        #[arg(long, default_value = "win")]
        system: String,
        #[arg(long, default_value_t = 0)]
        layer: u8,
        #[arg(long)]
        slot: u8,
        #[arg(long)]
        usage: String,
    },
}

#[derive(Subcommand)]
enum KeymapCmd {
    /// Dump a layer as JSON.
    Dump {
        #[arg(long, default_value_t = 0)]
        layer: u8,
        #[arg(long, default_value_t = 0)]
        profile: u8,
    },
    /// Bind one matrix slot to a HID usage id (0..=255).
    Set {
        #[arg(long)]
        layer: u8,
        #[arg(long)]
        slot: u8,
        /// Usage id, decimal or 0x-prefixed.
        #[arg(long)]
        usage: String,
        #[arg(long, default_value_t = 0)]
        profile: u8,
    },
}

#[derive(Subcommand)]
enum MacroCmd {
    /// Dump a macro slot as JSON (raw capture plus decoded events).
    Dump {
        #[arg(default_value_t = 0)]
        index: u8,
    },
}

#[derive(Subcommand)]
enum HallCmd {
    /// Dump every hall-effect channel as JSON.
    Dump,
    /// Turn Rapid Trigger (fire) on/off for one magnetic key.
    Rapid {
        slot: u8,
        #[arg(long)]
        on: bool,
    },
    /// Bind two keys as a SnapKey pair (the FUN60 PRO's "SOCD").
    Snap {
        slot_a: u8,
        slot_b: u8,
        /// Remove the binding instead of creating it.
        #[arg(long)]
        off: bool,
    },
    /// Write one travel channel (0 travel, 1 lift, 2 fire press, 3 fire lift, 6 dead zone).
    Travel {
        slot: u8,
        #[arg(long)]
        sub: u8,
        #[arg(long)]
        mm: f32,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let device = Device::open()?;
    run(&device, &cli)
}

fn run(device: &Device, cli: &Cli) -> Result<()> {
    match &cli.command {
        Command::Info => cmd_info(device),
        Command::Snapshot { out, macro_count } => {
            let snapshot = device.read_snapshot(*macro_count)?;
            let path = storage::save_snapshot(&snapshot, out.as_deref())?;
            println!("{}", path.display());
            Ok(())
        }
        Command::Lighting { cmd } => cmd_lighting(device, cli.apply, cmd),
        Command::SideLighting { cmd } => cmd_side_lighting(device, cli.apply, cmd),
        Command::Profile { cmd } => match cmd {
            ProfileCmd::Get => {
                println!("{}", device.get_profile()?);
                Ok(())
            }
            ProfileCmd::Set { value } => show(
                device,
                cli.apply,
                "profile",
                &profiles::encode_profile(*value),
            ),
        },
        Command::Debounce { cmd } => match cmd {
            DebounceCmd::Get => {
                println!("{}", device.get_debounce()?);
                Ok(())
            }
            DebounceCmd::Set { value } => show(
                device,
                cli.apply,
                "debounce",
                &profiles::encode_debounce(*value),
            ),
        },
        Command::Rate { cmd } => match cmd {
            RateCmd::Get => {
                println!("{}", device.get_report_rate()?);
                Ok(())
            }
            RateCmd::Set { hz } => show(
                device,
                cli.apply,
                "report rate",
                &profiles::encode_report_rate(*hz)?,
            ),
        },
        Command::Keymap { cmd } => cmd_keymap(device, cli.apply, cmd),
        Command::Sleep { cmd } => cmd_sleep(device, cli.apply, cmd),
        Command::KbOption { cmd } => cmd_kb_option(device, cli.apply, cmd),
        Command::Fn { cmd } => cmd_fn(device, cli.apply, cmd),
        Command::Macro { cmd } => match cmd {
            MacroCmd::Dump { index } => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&device.read_macro(*index)?)?
                );
                Ok(())
            }
        },
        Command::Hall { cmd } => match cmd {
            HallCmd::Dump => {
                println!("{}", serde_json::to_string_pretty(&device.read_hall()?)?);
                Ok(())
            }
            HallCmd::Rapid { slot, on } => {
                let hall = device.read_hall()?;
                let mode = hall.key_modes.get(*slot as usize).copied().unwrap_or(0);
                let next = if *on { mode | 0x80 } else { mode & 0x7F };
                let packet =
                    Device::encode_hall_simple(hall_effect::SUB_KEY_MODES, *slot, true, &[next]);
                print_packet("rapid trigger", &packet);
                if cli.apply {
                    backup_current(device)?;
                    device.set_rapid_trigger(*slot, *on)?;
                    println!("sent");
                }
                Ok(())
            }
            HallCmd::Snap {
                slot_a,
                slot_b,
                off,
            } => {
                let hall = device.read_hall()?;
                let packets = if *off {
                    vec![
                        Device::encode_hall_simple(
                            hall_effect::SUB_KEY_MODES,
                            *slot_a,
                            false,
                            &[hall.key_modes.get(*slot_a as usize).copied().unwrap_or(0) & 0x80],
                        ),
                        Device::encode_hall_simple(
                            hall_effect::SUB_KEY_MODES,
                            *slot_b,
                            false,
                            &[hall.key_modes.get(*slot_b as usize).copied().unwrap_or(0) & 0x80],
                        ),
                        Device::encode_hall_simple(
                            hall_effect::SUB_SNAP_BIND,
                            *slot_a,
                            false,
                            &[0xFF],
                        ),
                        Device::encode_hall_simple(
                            hall_effect::SUB_SNAP_BIND,
                            *slot_b,
                            true,
                            &[0xFF],
                        ),
                    ]
                } else {
                    let mode = 0x87; // snap + fire
                    vec![
                        Device::encode_hall_simple(
                            hall_effect::SUB_KEY_MODES,
                            *slot_a,
                            false,
                            &[mode],
                        ),
                        Device::encode_hall_simple(
                            hall_effect::SUB_KEY_MODES,
                            *slot_b,
                            false,
                            &[mode],
                        ),
                        Device::encode_hall_simple(
                            hall_effect::SUB_SNAP_BIND,
                            *slot_a,
                            false,
                            &[*slot_b],
                        ),
                        Device::encode_hall_simple(
                            hall_effect::SUB_SNAP_BIND,
                            *slot_b,
                            true,
                            &[*slot_a],
                        ),
                    ]
                };
                for p in &packets {
                    print_packet("snap", p);
                }
                if cli.apply {
                    backup_current(device)?;
                    if *off {
                        device.clear_snap(*slot_a, *slot_b)?;
                    } else {
                        device.set_snap(*slot_a, *slot_b, true)?;
                    }
                    println!("sent");
                }
                Ok(())
            }
            HallCmd::Travel { slot, sub, mm } => {
                let step = device.identity.travel_step_multiplier();
                let raw = (*mm * step as f32).round() as u16;
                let packet = Device::encode_hall_simple(*sub, *slot, true, &raw.to_le_bytes());
                print_packet("hall travel", &packet);
                if cli.apply {
                    backup_current(device)?;
                    device.set_hall_slot_mm(*sub, *slot, *mm)?;
                    println!("sent");
                }
                Ok(())
            }
        },
    }
}

fn cmd_info(device: &Device) -> Result<()> {
    let id = &device.identity;
    let settings = device.read_settings()?;
    let light = device.get_light()?;
    let side = device.get_side_light()?;

    println!("MonsGeek FUN60 PRO");
    println!("  interface        : {}", id.interface);
    println!("  device id        : {}", id.device_id);
    println!(
        "  usb version      : {} ({:#06x})",
        id.usb_version, id.usb_version
    );
    println!(
        "  travel step      : {} (0.01 mm)",
        id.travel_step_multiplier()
    );
    println!("  light sync       : {}", id.light_sync);
    println!("  feature list     : {}", id.feature_list_supported);
    println!("  profile          : {}", settings.profile);
    println!("  report rate      : {} Hz", settings.report_rate_hz);
    println!("  debounce         : {}", settings.debounce);
    println!("  power-save mode  : {}", settings.power_save_mode);
    println!("  system           : {}", settings.kb_option.system);
    println!("  fn index         : {}", settings.kb_option.fn_index);
    println!(
        "  anti-false-touch : {}",
        settings.kb_option.anti_false_touch
    );
    println!("  rts stab         : {} ms", settings.kb_option.rts_stab_ms);
    println!("  wasd swap        : {}", settings.kb_option.wasd_swap);
    println!(
        "  sleep            : bt {} s, 2.4g {} s, deep bt {} s, deep 2.4g {} s",
        settings.sleep.time_bt,
        settings.sleep.time_24,
        settings.sleep.deep_time_bt,
        settings.sleep.deep_time_24
    );
    println!(
        "  main light       : {} #{:02x}{:02x}{:02x} speed={} bright={} dazzle={}",
        light.effect,
        light.rgb[0],
        light.rgb[1],
        light.rgb[2],
        light.speed,
        light.bright,
        light.dazzle
    );
    println!(
        "  side light       : {} #{:02x}{:02x}{:02x} speed={} bright={} dazzle={}",
        side.effect, side.rgb[0], side.rgb[1], side.rgb[2], side.speed, side.bright, side.dazzle
    );
    Ok(())
}

fn cmd_lighting(device: &Device, apply: bool, cmd: &LightingCmd) -> Result<()> {
    match cmd {
        LightingCmd::Get => {
            println!("{}", serde_json::to_string_pretty(&device.get_light()?)?);
            Ok(())
        }
        LightingCmd::Set {
            effect,
            speed,
            bright,
            option,
            color,
            dazzle,
            no_dazzle,
        } => {
            let mut state = device.get_light()?;
            if let Some(effect) = effect {
                state.effect_index = parse_effect(effect)?;
                state.effect = rgb::effect_name(state.effect_index).to_string();
            }
            if let Some(speed) = *speed {
                if speed > rgb::MAX_SPEED {
                    bail!("speed must be 0..={}", rgb::MAX_SPEED);
                }
                state.speed = speed;
            }
            if let Some(bright) = *bright {
                if bright > 4 {
                    bail!("brightness must be 0..=4 (the vendor UI maximum)");
                }
                state.bright = bright;
            }
            if let Some(option) = *option {
                state.option = option;
            }
            if let Some(color) = color {
                state.rgb = parse_color(color)?;
            }
            if *dazzle {
                state.dazzle = true;
            }
            if *no_dazzle {
                state.dazzle = false;
            }
            show(device, apply, "main lighting", &state.encode())
        }
    }
}

fn cmd_side_lighting(device: &Device, apply: bool, cmd: &SideLightingCmd) -> Result<()> {
    match cmd {
        SideLightingCmd::Get => {
            println!(
                "{}",
                serde_json::to_string_pretty(&device.get_side_light()?)?
            );
            Ok(())
        }
        SideLightingCmd::Set {
            effect,
            speed,
            bright,
            option,
            color,
            dazzle,
            no_dazzle,
        } => {
            let mut state = device.get_side_light()?;
            if let Some(effect) = effect {
                state.effect_index = parse_side_effect(effect)?;
                state.effect = rgb::SIDE_EFFECTS[state.effect_index as usize].to_string();
            }
            if let Some(speed) = *speed {
                if speed > 4 {
                    bail!("side-light speed must be 0..=4");
                }
                state.speed = speed;
            }
            if let Some(bright) = *bright {
                if bright > 4 {
                    bail!("brightness must be 0..=4 (the vendor UI maximum)");
                }
                state.bright = bright;
            }
            if let Some(option) = *option {
                state.option = option;
            }
            if let Some(color) = color {
                state.rgb = parse_color(color)?;
            }
            if *dazzle {
                state.dazzle = true;
            }
            if *no_dazzle {
                state.dazzle = false;
            }
            show(device, apply, "side lighting", &state.encode())
        }
    }
}

fn cmd_keymap(device: &Device, apply: bool, cmd: &KeymapCmd) -> Result<()> {
    match cmd {
        KeymapCmd::Dump { layer, profile } => {
            let map = device.read_keymap(*layer, *profile)?;
            println!("{}", serde_json::to_string_pretty(&map)?);
            Ok(())
        }
        KeymapCmd::Set {
            layer,
            slot,
            usage,
            profile,
        } => {
            if *layer >= keymap::LAYER_COUNT {
                bail!("layer must be 0..={}", keymap::LAYER_COUNT - 1);
            }
            let usage = parse_usage(usage)?;
            let packet = keymap::encode_simple_slot(*layer, *profile, *slot, usage, true);
            show(device, apply, "keymap slot", &packet)
        }
    }
}

fn cmd_sleep(device: &Device, apply: bool, cmd: &SleepCmd) -> Result<()> {
    match cmd {
        SleepCmd::Get => {
            println!("{}", serde_json::to_string_pretty(&device.get_sleep()?)?);
            Ok(())
        }
        SleepCmd::Set {
            bt,
            wired,
            deep_bt,
            deep_24,
        } => {
            let current = device.get_sleep()?;
            let next = SleepTimes {
                time_bt: bt.unwrap_or(current.time_bt),
                time_24: wired.unwrap_or(current.time_24),
                deep_time_bt: deep_bt.unwrap_or(current.deep_time_bt),
                deep_time_24: deep_24.unwrap_or(current.deep_time_24),
            };
            show(device, apply, "sleep times", &profiles::encode_sleep(&next))
        }
    }
}

fn cmd_kb_option(device: &Device, apply: bool, cmd: &KbOptionCmd) -> Result<()> {
    match cmd {
        KbOptionCmd::Get => {
            println!(
                "{}",
                serde_json::to_string_pretty(&device.get_kb_option()?)?
            );
            Ok(())
        }
        KbOptionCmd::Set {
            fn_index,
            anti_false_touch,
            rts_stab_ms,
            wasd_swap,
        } => {
            let current = device.get_kb_option()?;
            let next = KbOption {
                system: current.system,
                fn_index: fn_index.unwrap_or(current.fn_index),
                anti_false_touch: anti_false_touch.unwrap_or(current.anti_false_touch),
                rts_stab_ms: rts_stab_ms.unwrap_or(current.rts_stab_ms),
                wasd_swap: wasd_swap.unwrap_or(current.wasd_swap),
            };
            show(
                device,
                apply,
                "kb option",
                &profiles::encode_kb_option(&next),
            )
        }
    }
}

fn cmd_fn(device: &Device, apply: bool, cmd: &FnCmd) -> Result<()> {
    match cmd {
        FnCmd::Dump { system, layer } => {
            let system = FnSystem::parse(system)
                .ok_or_else(|| anyhow::anyhow!("system must be win, mac, android or ios"))?;
            let map = device.read_fn(system, *layer)?;
            println!("{}", serde_json::to_string_pretty(&map)?);
            Ok(())
        }
        FnCmd::Set {
            system,
            layer,
            slot,
            usage,
        } => {
            let system = FnSystem::parse(system)
                .ok_or_else(|| anyhow::anyhow!("system must be win, mac, android or ios"))?;
            let usage = parse_usage(usage)?;
            let packet = Device::encode_fn_slot(system, *layer, *slot, usage)?;
            show(device, apply, "fn slot", &packet)
        }
    }
}

fn print_packet(what: &str, packet: &[u8; PAYLOAD_LEN]) {
    println!("{what} packet: {}", protocol::hex(packet));
}

fn show(device: &Device, apply: bool, what: &str, packet: &[u8; PAYLOAD_LEN]) -> Result<()> {
    println!("{what} packet: {}", protocol::hex(packet));
    if apply {
        backup_current(device)?;
        device.write(packet)?;
        println!("sent");
    } else {
        println!("dry-run (pass --apply to send; take a `snapshot` first)");
    }
    Ok(())
}

/// Save the scalar state to the config directory before any write.
fn backup_current(device: &Device) -> Result<()> {
    let settings = device.read_settings()?;
    let light = device.get_light()?;
    let side = device.get_side_light()?;
    let path = storage::save_backup(&device.identity, &settings, &light, &side)?;
    eprintln!("backup saved: {}", path.display());
    Ok(())
}

fn parse_color(input: &str) -> Result<[u8; 3]> {
    let hex = input.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("colour must be RRGGBB (got {input:?})");
    }
    let value = u32::from_str_radix(hex, 16)?;
    Ok([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

fn parse_usage(input: &str) -> Result<u16> {
    let text = input.trim();
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16)?
    } else {
        text.parse::<u16>()?
    };
    if value > 0xFF {
        bail!("simple key usages must be 0..=0xFF (got {value})");
    }
    Ok(value)
}

fn parse_effect(input: &str) -> Result<u8> {
    if let Ok(index) = input.parse::<u8>() {
        if (index as usize) < rgb::LIGHT_EFFECTS.len() {
            return Ok(index);
        }
        bail!("effect index must be 0..={}", rgb::LIGHT_EFFECTS.len() - 1);
    }
    rgb::effect_index(input).ok_or_else(|| {
        anyhow::anyhow!(
            "unknown effect {input:?}; known: {}",
            rgb::LIGHT_EFFECTS.join(", ")
        )
    })
}

fn parse_side_effect(input: &str) -> Result<u8> {
    if let Ok(index) = input.parse::<u8>() {
        if (index as usize) < rgb::SIDE_EFFECTS.len() {
            return Ok(index);
        }
        bail!(
            "side effect index must be 0..={}",
            rgb::SIDE_EFFECTS.len() - 1
        );
    }
    rgb::SIDE_EFFECTS
        .iter()
        .position(|e| e.eq_ignore_ascii_case(input))
        .map(|i| i as u8)
        .ok_or_else(|| anyhow::anyhow!("unknown side effect {input:?}"))
}
