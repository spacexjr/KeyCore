# KeyCore

<p align="center">
  <strong>Native Linux control for the MonsGeek FUN60 PRO — no Wine, no root, no vendor service.</strong>
</p>

KeyCore is a small Rust CLI + GUI that talks directly to the keyboard's HID control
interface (`3151:5029`, device id `2600`). Everything is reconstructed from the
official Windows driver and checked against real hardware.

```
┌──────────────────────────────────────────────────────────────┐
│  KeyCore — MonsGeek FUN60 PRO                                │
│                                                              │
│  Visão geral  Iluminação  Desempenho  Teclas  Magnetismo     │
│                                                              │
│  [preview de 61 teclas]   ☑ Rapid Trigger                    │
│                           A ↔ D   [Escolher tecla parceira]  │
└──────────────────────────────────────────────────────────────┘
```

## Why

The vendor driver is a Windows-only Electron app. KeyCore replaces it with a native
binary: read any setting, change lighting, remap keys and tune magnetic switches from
Linux. **Reads are always safe. Writes are dry-run by default** — nothing is sent to the
keyboard unless you pass `--apply` (CLI) or press an **Apply** button (GUI). Every write
saves a JSON backup first.

## Install

```bash
export PATH="$HOME/.cargo/bin:$PATH"   # rustup may not be on PATH
cargo build --release                  # target/release/keycore + keycore-gui
cargo test
```

Allow your user to open the vendor interface without root:

```bash
sudo install -m 644 udev/99-monsgeek-fun60pro.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
# unplug and replug the keyboard
```

The rule uses `TAG+="uaccess"` — no `MODE 0666`, no daemon.

## GUI

```bash
cargo run --release --bin keycore-gui
```

| Tab | What you can do |
|---|---|
| **Visão geral** | Firmware, profile, report rate, current lighting |
| **Iluminação** | Effect grid, vendor palette, colour picks, brightness/speed, side lighting |
| **Desempenho** | Debounce, sleep timers, keyboard options, global RT stabilization |
| **Teclas** | 4 layers + FN layers, click a key in the preview to remap |
| **Magnetismo** | 61-key preview, per-key Rapid Trigger, SnapKey (SOCD) pairs, travel in mm |

The magnetic editor was designed to avoid protocol jargon: **Rapid Trigger** is a
simple on/off switch, **SnapKey** is a pair you pick by clicking two keys in the
preview (`A ↔ D`), and raw channels live under *Ajustes avançados*.

## CLI

```bash
keycore info                              # identity + current settings
keycore snapshot -o state.json            # full read-only snapshot
keycore lighting get
keycore side-lighting get
keycore keymap dump --layer 0
keycore fn dump --system win --layer 0
keycore macro dump 0
keycore hall dump
```

Writes print the exact packet first. Add `--apply` to transmit:

```bash
keycore --apply lighting set --effect LightWave --speed 3 --bright 4 --color f5f5f5
keycore --apply side-lighting set --effect LightAlwaysOn --color ffffff
keycore --apply profile set 1
keycore --apply rate set 4000
keycore --apply debounce set 5
keycore --apply sleep set --bt 300 --wired 300 --deep-bt 1800 --deep-24g 900
keycore --apply kb-option set --fn-index 0 --anti-false-touch true
keycore --apply keymap set --layer 0 --slot 71 --usage 0x29
keycore --apply fn set --system win --layer 0 --slot 12 --usage 0x04
keycore --apply hall rapid 9 --on
keycore --apply hall snap 9 21            # A ↔ D; add --off to remove
```

Units follow the vendor: lighting speed `0..=4` (`4` fastest), hall travel in mm
(`0.01 mm` steps), sleep in seconds, `rts-stab-ms` in 25 ms steps.

`keycore --help` and `keycore <command> --help` list every option.

## Library

`src/lib.rs` exposes the same API used by both binaries:

```rust
use keycore::Device;

let dev = Device::open()?;
let settings = dev.read_settings()?;
let hall = dev.read_hall()?;
```

## Support matrix

| Area | Read | Write |
|---|---|---|
| Identification / firmware | ✅ confirmed | – |
| Profile, report rate, debounce | ✅ confirmed | vendor packet, `--apply` |
| Sleep timers | ✅ confirmed | vendor packet, `--apply` |
| Keyboard options (FN, anti-mistouch, RTS, WASD) | ✅ confirmed | vendor packet, `--apply` |
| Main / side RGB | ✅ confirmed | FUN60 PRO `NORMAL=8` fix, `--apply` |
| Keymap (4 layers) + FN layers | ✅ confirmed | simple slots, `--apply` |
| Macros | ✅ confirmed | chunked writer, `--apply` |
| Hall effect (travel, DKS, MT, …) | ✅ confirmed | chunked writer, `--apply` |
| Rapid Trigger (`fire` bit) | ✅ confirmed on hardware | per-key toggle, `--apply` |
| SnapKey / "SOCD" (A↔D) | vendor-derived | two-key mode-7 binding, `--apply` |

Deliberately **not** implemented: factory reset (`0x01`), calibration (`0x1C`, `0x1E`),
flash erase / bootloader / firmware upgrade, and screen/OLED commands (absent on this model).

## Protocol

* Feature report id `0`, 64 bytes, USB interface 2.
* Checksum is a plain byte sum (`Bit7` / `Bit8`).
* Scalar GETs echo the command byte; chunked GETs return a raw payload.
* Reads can lag one command behind → retry until the echoed command matches.
* FUN60 PRO inverts the vendor RGB constants (`NORMAL=8`, `DAZZLE=7`) and has its
  own 7-colour palette — this is why colour changes used to appear stuck on red.

Full analysis, real captures and the confirmed/unconfirmed list are in
[`protocol/reverse_engineering.md`](protocol/reverse_engineering.md) and
[`protocol/packet_examples.md`](protocol/packet_examples.md). Remaining work is tracked
in [`TODO.md`](TODO.md).

## License

MIT
