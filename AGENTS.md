# AGENTS.md

Guidance for AI coding agents working in this workspace.

## What this is

A native Linux replacement for the Windows driver of the **MonsGeek FUN60 PRO**
keyboard. The original vendor driver is a Windows-only Electron app; this project is a
Rust CLI (GUI planned next) that talks to the keyboard directly over HID, with no Wine
and no root.

| | |
|---|---|
| Vendor / product | `0x3151` / `0x5029` (MonsGeek Keyboard) |
| Device-table id | `2600` (`ry5088_akko_fun60_1m_8k`) |
| USB firmware | `1026` (`0x0402`) |
| Control interface | USB interface **2**, vendor usage page `0xFFFF` |
| HID transport | **Feature report, report id 0, 64-byte payload** |
| Layout | 61 keys, 4 layers, magnetic (Hall effect), 0.01 mm precision |

Project directory: `keycore/`.
The original installer `MonsGeek_V4_Driver_500.3.4_WIN20260928.exe` is a **read-only
artifact** — never modify, patch, or delete it.

## Source of truth

Read these before changing protocol code:

* `keycore/protocol/reverse_engineering.md` — full protocol reference.
* `keycore/protocol/packet_examples.md` — real hardware captures.
* `keycore/src/device/protocol.rs` — opcodes and checksums in code.

If the two disagree, the Markdown describes observed hardware behaviour and wins;
update the code (and add a test).

Reverse-engineering scratch files live in `/tmp/opencode/` and **are not durable**
(`/tmp` may be cleared). Canonical facts belong in `protocol/`. If re-extraction is
needed:

```bash
7z x MonsGeek_V4_Driver_500.3.4_WIN20260928.exe -o/tmp/opencode/mg_extract
7z x '/tmp/opencode/mg_extract/$PLUGINSDIR/app-32.7z' -o/tmp/opencode/mg_app
```

Key bundles inside `mg_app/resources/app/dist/js/`:

* `4fbc5cb1.js` — base protocol class (`Tt`), all packet builders/parsers.
* `1e3e004f.js` — device classes; FUN60 PRO is `class _0` (search `id:2600`).
* `index.f9e8588e.js` — transport, checksums (`___encodeCmd`), device table.

## Build and test

Rust is installed via rustup but is not always on `PATH`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cd keycore
cargo check
cargo test
```

Run against hardware (read-only is safe):

```bash
cargo run -- info
cargo run -- snapshot -o /tmp/fun60-snapshot.json
cargo run -- keymap dump --layer 0
cargo run --bin keycore-gui   # egui GUI
```

Always run `cargo check` and `cargo test` after a change. Do not commit code that does
not build.

## Hardware / protocol invariants

These are the details that are easy to get wrong:

1. **Two different response styles.** Scalar GETs (`0x83`–`0x91`, `0xE6`, …) echo the
   command byte at `resp[0]`. Chunked GETs (`0x8A` keymap, `0x8B` macro, `0x8C`
   user-picture, `0x90` FN, `0xE5` hall effect) return a **raw 64-byte payload with no
   header and no checksum**.
2. **Reads are often one command behind.** Retry until `resp[0] == expected` (the code
   does this). For chunked reads wait ~30–40 ms and read twice.
3. **Checksums are plain byte sums**, `Bit7` or `Bit8`; RGB commands use `Bit8`.
   Some scalar responses (LED parameters) put colour data where a checksum would be, so
   do not require a checksum to accept a scalar response.
4. **Never send a packet you have not confirmed from the vendor code or hardware.**
   In particular never send reset (`0x01`), calibration start/stop (`0x1C`, `0x1E`),
   flash erase (`0xAC`), or anything firmware/bootloader related.
5. Writes must stay **dry-run by default** and only transmit with an explicit
   `--apply` flag. Never overwrite a user configuration during tests.
6. Little-endian for all multi-byte values.

## Safety rules

* No root required. Access is granted through udev rules for `3151:5029`.
* Do not claim a feature works until it has been verified on the device and documented
  as confirmed. Mark unverified things clearly in `protocol/reverse_engineering.md`.
* Do not add decorative UI/CLI commands with no real implementation.
* Keep `src/device/protocol.rs` the only place that hard-codes opcodes; feature modules
  must call the constants.
* Do not invent keycodes, effect indices, or packet fields. If a value is unknown,
  expose it as raw/unknown rather than guessing.

## Layout

```
keycore/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── main.rs                 # CLI (`keycore`)
│   ├── bin/gui.rs              # egui GUI (`keycore-gui`)
│   ├── device/
│   │   ├── mod.rs              # open/probe, transact, chunked reads
│   │   ├── discovery.rs        # 3151:5029 interfaces, interface 2 first
│   │   ├── protocol.rs         # opcodes, checksums, packet builders
│   │   ├── transport.rs        # hidapi feature reports
│   │   └── state.rs            # full read-only snapshot
│   ├── features/
│   │   ├── default_matrix.rs   # vendor default matrices
│   │   ├── rgb.rs              # main + side lighting
│   │   ├── profiles.rs         # profile, rate, debounce, sleep, kboption
│   │   ├── keymap.rs           # 4 layers, 128 matrix slots
│   │   ├── fn_layer.rs         # FN layers for win/mac/android/ios
│   │   ├── macros.rs           # macro read/decode + chunked writer
│   │   └── hall_effect.rs      # magnetic channels
│   ├── config/
│   │   └── storage.rs          # snapshots and pre-write backups
├── protocol/
│   ├── reverse_engineering.md
│   └── packet_examples.md
├── tests/protocol_tests.rs
└── udev/99-monsgeek-fun60pro.rules
```

## Current status

Implemented: HID transport, discovery/probing, identification, packet
builder/checksums, RGB get/set, side RGB, profile, report rate, debounce, sleep times,
keyboard options, keymap read/write (simple slots), FN read/write, macro
read/decode/write, hall-effect read/write, JSON snapshots, pre-write backups, CLI and
egui GUI. `cargo check`, `cargo test` and read-only hardware runs pass.

Known-good reference data:

* Default key matrix: `class _0.defaultMatrix` (512 bytes, 4 bytes/key) in
  `1e3e004f.js`; the physical keyboard reads it back unchanged on all 4 layers.
  Slot 71 is the Fn key (`[10,1,0,0]`).
* `defaultFnMatrix` / `defaultFnMacMatrix` for the FN layers.
* Defaults observed: profile 0, 8000 Hz, debounce 0, main light raw `Wave`
  `(speed 2, bright 4, rgb 245,245,245, option byte 0 → palette red)`, side =
  AlwaysOn white dazzle, sleep `{bt:120, 24g:120, deep_bt:780, deep_24:480}`.

Still open: decoding of the vendor's packed matrix entries beyond the common ones
(combo, macro, Fn, MT, snap, recoil, MDS), and writes have not all been exercised on
hardware (packet layouts come from the vendor code and are gated behind `--apply`).

## Definition of done

A change is done when:

1. `cargo check` and `cargo test` pass.
2. Hardware behaviour (if touched) is confirmed read-only first, then documented as
   confirmed/unconfirmed in `protocol/reverse_engineering.md`.
3. Any new packet layout has a test with a real or derived example.
4. No new write path bypasses the `--apply` gate.
