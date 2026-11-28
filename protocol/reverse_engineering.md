# MonsGeek FUN60 PRO — protocol reverse engineering

Target: **MonsGeek FUN60 PRO** (`ry5088_akko_fun60_1m_8k`, device table id `2600`)
Driver analysed: **MonsGeek Driver v4 500.3.4 (Windows)** — NSIS-3 installer wrapping an
Electron app. All findings below were taken from the app's frontend bundles and verified
against the physical keyboard on Linux.

| | |
|---|---|
| VID / PID | `0x3151` (12625) / `0x5029` (20521) |
| Device id (`___getNormalID`) | `2600` (`0x00000A28`) |
| USB firmware version | `1026` (`0x0402`) |
| Control interface | USB interface **2**, usage page `0xFFFF`, usage `0x02` |
| HID report | **Feature report, report ID 0, 64-byte payload** |
| Key layout | `Common61_gk06` (61 keys, 4 layers, `fnSysLayer = {win:2, mac:2}`) |
| Magnetic | yes (`magnetism: true`, `isSwitchReplaceable: true`) |
| Precision | `0.01 mm` (step multiplier 100) |

> Nothing in the analysed bundle contained prompt-injection content. The extracted app
> and the original installer were never modified.

---

## 1. Transport

The keyboard exposes three HID interfaces with the same VID/PID
(`3-2:1.0`, `3-2:1.1`, `3-2:1.2`). Interface 2 is the vendor control interface; its
report descriptor is:

```
06 ff ff  09 02  a1 01  09 02  15 80  25 7f  95 40  75 08  b1 02  c0
```

i.e. usage page `0xFFFF`, usage `0x02`, one **Feature** report of 64 bytes, **no report ID**.
On Linux the three interfaces are `/dev/hidrawN`. Address them via `HIDIOCSFEATURE(65)` /
`HIDIOCGFEATURE(65)` (report id byte `0x00` + 64 payload bytes), or hidapi
`send_feature_report` / `get_feature_report`.

Commands are **never** sent as Output reports in USB mode. (Output reports are only used
over Bluetooth, where a `0x55` prefix is prepended.)

All multi-byte integers in responses are **little-endian**.

## 2. Packet format and checksums

A request is a 64-byte buffer whose first byte is the command:

```
byte 0      command
byte 1..    parameters
byte 7/8    checksum
```

Two checksum modes exist (`f.Bit7` / `f.Bit8` in the bundle):

```js
// Bit7
md = sum(pkt[0..7]);
pkt[7] = 255 - (md & 255);

// Bit8
md = sum(pkt[0..8]);
pkt[8] = 255 - (md & 255);
```

The sum is a **plain byte sum**, not a CRC. Requests for scalar settings use `Bit7`;
the RGB light commands (`0x07`, `0x08`) use `Bit8`.

## 3. Two completely different response styles

This was the key discovery that made the port possible — the bundle treats both alike
because `readMsg()` does not validate the response, but they must be handled differently:

### 3.1 Scalar GET — echoes the command, checksum at byte 7

Examples (real captures):

```
send  8F .. .. .. .. .. .. (ck)          GET_USB_VERSION
recv  8F 28 0A 00 00 00 00 02 04 ...     cmd echo, id = 2600, usb ver = 0x0402
       ^  ^^^^^^^^^^^ id (u32 LE)      ^^  ^^ ver lo/hi at [7],[8]
```

`resp[0] == command`, then data. Most responses carry a valid `Bit7` checksum in
`resp[7]` (e.g. `83 00 … 7c`), but **not all**: `GET_LEDPARAM`/`GET_SLEDPARAM` use bytes
5..7 for RGB, so their byte 7 is *not* a checksum (`87 04 02 04 00 f5 f5 f5`). Therefore
match on `resp[0] == command` and do **not** require the checksum for reads.

Stale frames are common: after a request the feature buffer may still contain the previous
answer for a few ms. The reference app just waits (10 ms send + 10 ms read). A robust host
must **retry until `resp[0] == expected command`** (we use up to ~400 ms). This is required:
a naive one-shot read is off by one command after the first exchange.

### 3.2 Chunked GET — raw 64-byte payload, **no header, no checksum**

Commands `0x8A` (keymap), `0x8B` (macro), `0x8C` (user picture), `0xE5` (hall effect),
`0x90` (FN layer) return the **payload itself**, starting at byte 0:

```
send  8A 00 FF 00 00 ...                 GET_KEYMATRIX layer 0, chunk 0, profile 0
recv  00 00 00 00 00 00 29 00 00 00 2B 00 00 00 39 00 ...
      └──────────────┬──────────────┘
       4 bytes per key; key usage id at offset 2
```

The captured chunk 0 is **byte-for-byte equal to `class _0.defaultMatrix[0..64]`**, which
confirms the interpretation. These reads need ~20–40 ms before the buffer is refreshed;
read twice and keep the second frame.

## 4. Device identification

```js
getUSBVersion():  commonMsg([0x8F], Bit7) -> e[8] << 8 | e[7]
___getNormalID(): commonMsg([0x8F], Bit7) -> u32 LE at e[1..5]   (0xFFFFFFFF -> -1)
supportsLightSync(): e[11] === 1
```

Observed: id `2600`, USB version `0x0402` = 1026.
Version gates: `>= 768` → step 100; `768..1279` → 100; `>= 1024` → top dead-zone and
switch-type supported.

## 5. Command table (confirmed)

`S` = set (host → device), `G` = get. `ck` = checksum mode used by the app.

| Code | Name | Dir | ck | Notes |
|---|---|---|---|---|
| `0x01` | `SET_RESERT` | S | 7 | **reset — never sent by this app** |
| `0x03` | `SET_REPORT` | S | 7 | report-rate index in byte 2 |
| `0x04` | `SET_PROFILE` | S | 7 | byte 1 = profile |
| `0x06` | `SET_DEBOUNCE` | S | 7 | byte 1 = value |
| `0x07` | `SET_LEDPARAM` | S | **8** | main RGB |
| `0x08` | `SET_SLEDPARAM` | S | **8** | side RGB |
| `0x09` | `SET_KBOPTION` | S | 7 | fn/system/anti-touch/RT/WASD |
| `0x0A` | `SET_KEYMATRIX` | S | 7 | simple + chunked variants |
| `0x0B` | `SET_MACRO` | S | 7 | 56-byte chunks, max 5 |
| `0x0C` | `SET_USERPIC` | S | 7 | per-key picture, 7 chunks |
| `0x10` | `SET_FN` | S | 7 | FN-layer remap, 10 chunks |
| `0x11` | `SET_SLEEPTIME` | S | 7 | four u16 LE at bytes 8..16 |
| `0x1B` | `SET_MAGNETISM_REPOR` | S | 7 | enable magnetic reporting |
| `0x1C` | `SET_MAGNETISM_CAL` | S | 7 | min-travel calibration on/off |
| `0x1E` | `SET_MAXIMUM_CALIBRATION` | S | 7 | max-travel calibration on/off |
| `0x4B` | `SET_SKU` | S | 7 | skin id |
| `0x65` | `SET_MULTI_MAGNETISM` | S | 7 | hall-effect write, 56-byte chunks |
| `0x83` | `GET_REPORT` | G | 7 | `resp[2]` = rate index |
| `0x84` | `GET_PROFILE` | G | 7 | `resp[1]` = profile |
| `0x85` | `GET_LEDONOFF` | G | 7 | `resp[1]` |
| `0x86` | `GET_DEBOUNCE` | G | 7 | `resp[1]` |
| `0x87` | `GET_LEDPARAM` | G | 7 | see §6 |
| `0x88` | `GET_SLEDPARAM` | G | 7 | see §6 |
| `0x89` | `GET_KBOPTION` | G | 7 | see §7 |
| `0x8A` | `GET_KEYMATRIX` | G | – | **raw chunks** |
| `0x8B` | `GET_MACRO` | G | – | **raw chunks** |
| `0x8C` | `GET_USERPIC` | G | – | **raw chunks** |
| `0x8F` | `GET_USB_VERSION` | G | 7 | id + version |
| `0x90` | `GET_FN` | G | – | **raw chunks** |
| `0x91` | `GET_SLEEPTIME` | G | 7 | four u16 LE at bytes 8..16 |
| `0x97` | `GET_AUTOOSEN` | G | 7 | auto OS detection |
| `0xA5` | `GET_TFTLCDDATA` | G | – | not present on this model |
| `0xA9` | `GET_SCREEN_24BITDATA` | G | – | not present on this model |
| `0xE5` | `GET_MULTI_MAGNETISM` | G | – | **raw chunks**, see §8 |
| `0xE6` | `GET_FEATURE_LIST` | G | 7 | supported only if `resp[1] == 0xAA` |
| `0xAD` | `GET_OLED_VERSION` | G | 7 | `resp[2]<<8|resp[1]` |
| `0xAE` | `GET_MLED_VERSION` | G | 7 | `resp[2]<<8|resp[1]` |

The FUN60 PRO **does not** support the feature list (`0xE6` → `resp[1] = 0x00`, not `0xAA`),
so the legacy version→precision rule applies (version 1026 → 0.01 mm).

## 6. RGB / lighting

Effect indices (`LightList`):

```
0 LightOff        1 LightAlwaysOn   2 LightBreath     3 LightNeon
4 LightWave       5 LightRipple     6 Raindrop        7 Snake
8 PressAction     9 Converage      10 SineWave      11 Kaleidoscope
12 LineWave      13 UserPicture    14 Laser         15 CircleWave
16 Dazzing       17 RainDown       18 Meteor        19 PressActionOff
20 MusicFollow3  21 ScreenColor    22 MusicFollow2  23 Train
24 FireWorks     25 UserColor
```

`MAXSPEED = 4`. **Important:** the base vendor class (`4fbc5cb1.js`) uses
`NORMAL = 7`, `DAZZLE = 8`, but the FUN60 PRO inherits from class `u` in
`1e3e004f.js`, which **inverts** these: `NORMAL = 8`, `DAZZLE = 7`. Its
`COMMONCOLOR` palette also differs:

```
0 0xFF0000 red      1 0x00FF00 green    2 0x0000FF blue
3 0xFF8000 orange   4 0x7700FF purple   5 0xFFFF00 yellow
6 0xFFFFFF white
```

Sending low nibble `7` (the base-class `NORMAL`) is interpreted by the FUN60 PRO
as `DAZZLE`, which ignores the RGB bytes and shows a fixed colour — the reason
colour changes appeared stuck on red. Using `0x08` for normal mode fixes it.
**Confirmed on hardware**: writing `00ff00`, `0000ff`, `ff00ff` with low nibble
`0x08` is stored and read back correctly.

**Set** (`0x07`, `Bit8`):

```
[0x07, effect, MAXSPEED - speed, bright, option<<4 | (dazzle ? 7 : 8), r, g, b]
```

Special cases:
* `LightUserPicture`: `option<<4` only (low nibble 0), colour bytes forced to `0,200,200`.
* `MusicFollow2` / `MusicFollow3`: `option<<4 | (dazzle ? 0 : 4)`.
* `LightScreenColor`: option byte 0.
* colour `0xFFFFFF` is transmitted as `0xFAFFFA` (`16449530`), and converted back on read.

**Get** (`0x87`) returns `[cmd, effect, MAXSPEED-speed, bright, option_byte, r, g, b]`.
The low nibble of `option_byte` is `NORMAL`/`DAZZLE` or an index into the palette
above; the vendor substitutes the palette colour for every effect except
`LightMusicFollow2` and `LightScreenColor`. For the music effects, dazzle is encoded as
low nibble `0`.

Observed default: effect `4` (Wave), speed byte `2` (→ speed 2), brightness `4`,
option byte `0`, raw RGB `(245,245,245)`. Because low nibble `0` selects palette colour
0 (red), the vendor UI displays this as **red** even though the raw bytes say
`f5 f5 f5`; this quirk is reproduced faithfully. Restored factory state after
colour experiments: `LightWave`, speed `2`, bright `4`, raw RGB `f5 f5 f5`.

Side light (`0x08`) uses an effect subset: `LightOff=0, AlwaysOn=1, Breath=2, Neon=3,
Wave=4, Snake=5, MusicFollow2=6`; speed/bright/colour at the same offsets. Observed:
type 1, speed 3, bright 4, option byte `0x08` (`DAZZLE`), RGB `(255,255,255)`.

## 7. Settings

```
profile    get 0x84 -> e[1]               set 0x04 [cmd, profile]
debounce   get 0x86 -> e[1]               set 0x06 [cmd, value]
led on/off get 0x85 -> e[1]               no setter on this model
report     get 0x83 -> e[2]               set 0x03 [cmd, 0, index]
            index 0=8000 1=4000 2=2000 3=1000 4=500 5=250 6=125 Hz
sleep      get 0x91 -> e[8..10]=bt, e[10..12]=2.4g, e[12..14]=deep_bt, e[14..16]=deep_24 (u16 LE, seconds)
           set 0x11 same offsets
kb option  get 0x89 -> e[1]=system(0 win,1 mac,2 ios,3 android), e[2]=fnIndex,
                       e[3]=anti-false-touch, e[4]=RTStab(×25), e[5]=WASDSwap
           set 0x09 [cmd, 0, fnIndex, antiFalseTouch, RTStab/25, wasdSwap]
fn sys     get 0x90 [cmd, sys, layer, 0xFF, chunk]  (8 chunks, raw)
           set 0x10 simple [cmd, sys, layer, matrixIndex, ...]
           set 0x10 chunked [cmd, sys, layer, 0xFF, chunk, len, last, ...56B] (10 chunks)
```

Observed defaults: profile 0, report 8000 Hz, debounce 0, kboption
`{system:win, fnIndex:0, antiTouch:false, RTStab:0, wasd:false}`,
sleep `{bt:120, 24g:120, deep_bt:780, deep_24:480}`.

## 8. Keymap

Read `0x8A`: `[cmd, layer, 0xFF, chunk, profile]`, 8 chunks × 64 bytes = 512 bytes.

* 61-key layout, **4 bytes per key**, 128 slots.
* For a normal key the 4 bytes are `[0, 0, usage_id, 0]`; use `bytes[2]`.
* Packed entries (`[0,0,0,0]`-style test fails) are decoded by the app's `Z()` helper
  (not needed for the stock layout, where every non-empty entry is simple).
* Slot order is the GK06 matrix order, not physical order. The full table is
  `defaultMatrix` in `src/features/keymap.rs` (copied from `class _0`).

Write, simple form (`0x0A`, `Bit7`):

```
[0x0A, layer, matrixIndex, 0, 0, enabled(1), profile, 0, cfg0, cfg1, cfg2, cfg3]
```

Write, chunked form:

```
[0x0A, layer, 0xFF, chunk, len, last, profile, ...56 bytes]
```

Observed default: **all four layers read back identical to `defaultMatrix`** (nothing
remapped).

## 9. Macros

Read `0x8B`: `[cmd, macroIndex, chunk]`, up to 4 chunks of 64 bytes.

Layout: 2-byte repeat count (u16 LE), then 4-byte events terminated by `00 00 00 00`.

* `0xF9` = mouse move: `dx` (i8) at byte 2, `dy` (i8) at byte 3; delay follows (see below).
* `4..=239` = key usage id; byte 1 `<= 127` = up, `>= 128` = down.
* `240..=244` = mouse buttons Left/Right/Middle/Back/Forward, byte 1 up/down.
* Delay: if `event[1] & 0x7F != 0`, delay = `event[1] & 0x7F` and the next event is packed
  in the same 4-byte slot; otherwise delay is `u16 LE` at bytes 2..4.

Write `0x0B`: `[0x0B, macroIndex, chunk, 56, last, ...56 bytes]`, max 5 chunks.

Observed: macro 0 = repeat 5, `A↓ A↑ B↓ B↑ C↓ C↑ Space↓ Space↑`; macro 1 = all zero;
macros 2–4 = all `0xFF` (unprogrammed flash → treat as empty).

## 10. Hall effect (magnetic keys)

Read `0xE5`: `[cmd, subcommand, 1, page]`, raw 64-byte chunks (32 × u16 LE per chunk).

| Sub | Pages | Meaning | Scale |
|---|---|---|---|
| `0` | 4 | `travel` (actuation) | u16 ÷ 100 mm |
| `1` | 4 | `liftTravel` (reset) | u16 ÷ 100 mm |
| `2` | 4 | `firePressTravel` | u16 ÷ 100 mm |
| `3` | 4 | `fireLiftTravel` | u16 ÷ 100 mm |
| `4` | 4 | `dynamicTravel` (DKS) | u16 ÷ 100 mm |
| `5` | 2 | multi-tap time | **raw byte** × 10 ms |
| `6` | 4 | `deadZoneTravel` (bottom) | u16 ÷ 100 mm |
| `7` | 2 | key modes bitfield | 1 byte per slot |
| `9` | 2 | SnapKey ("SOCD") bind matrix index | **raw byte** per slot, `255` = unbound |
| `10` | 8 | DKS trigger modes | 4 raw bytes per slot |
| `11` | 2 | SOCD direction (hitbox-only) | **echoes the request** on FUN60 PRO — unusable |
| `251` | 2 | top dead zone | **raw byte** ÷ 100 mm (v ≥ 1024) |
| `252` | 2 | switch type | 1 raw byte per slot (v ≥ 1024) |

Only the travel channels (`0`, `1`, `2`, `3`, `4`, `6`) are decoded as 16-bit words.
Subcommands `5`, `7`, `9`, `10`, `251`, `252` are plain bytes.

Key-mode values: `0` normal, `2` DKS, `3` multi-tap, `4` toggle-hold, `5` toggle-dots,
`7` SnapKey (the vendor GUI labels this "SOCD" on this model), `8` SOCD (hitbox-only;
not used by FUN60 PRO), `9` turbo. Bit `0x80` = “fire” (Rapid Trigger) flag, so
`0x80` = normal+fire (factory default for all magnetic keys). Value `0x01` appears
on this unit for keys that are not remapped; the vendor decoder has no case for
mode `1` and silently drops those keys.

**Rapid Trigger** is the `fire` bit: `set_rapid_trigger` toggles `0x80` while
preserving the low mode bits. Confirmed on hardware: slot 9 `0x80` → `0x87` → back
to `0x80` (factory state restored). Fire press/lift travel are channels `2`/`3`.

**SnapKey (SOCD)** on this keyboard is a mutual two-key binding, not mode `8`.
The factory configuration binds A (slot 9) ↔ D (slot 21): both have mode `0x87`
(snap+fire) and sub 9 binds each to the other. The vendor's `setSnapKeySimple`
sequence is:

```
[0x65, 7, 0, slotA, 0, 0, 0, ck, 0x87]   // mode snap+fire, last=0
[0x65, 7, 0, slotB, 0, 0, 0, ck, 0x87]
[0x65, 9, 0, slotA, 0, 0, 0, ck, slotB]  // bind A→B, last=0
[0x65, 9, 0, slotB, 1, 0, 0, ck, slotA]  // bind B→A, last=1
```

The `last` flag on the final packet commits the pair. Mode `8` writes were tested
but the sub-11 direction read only echoes the request, so mode 8 is **not usable**
on this device. Implementation is vendor-derived; hardware write verification of
SnapKey is still pending (factory pair left untouched).

Write `0x65` (data starts at byte 8, after the 8-byte header whose byte 7 is the
checksum):

```
[0x65, subcommand, 1, chunk, last, 0, 0, ck, ...56 bytes]
```

The app sends **only the channels that changed** (diff against the previous snapshot) and
skips unchanged ones. Calibration (`0x1C`, `0x1E`) and reset (`0x01`) must **not** be
issued by a normal control app.

Observed defaults per real key: travel `0.35 mm`, lift `1.29 mm`, fire press `3.30 mm`,
fire lift `3.30 mm`, dead zone `0.30 mm`, dynamic travel `0.50 mm`; unused matrix slots
carry firmware defaults (travel/lift `2.00 mm`, fire press/lift `0.50 mm`, dead zone
`0.30 mm`, dynamic `0.50 mm`) and mode `0x80`.

## 11. Timing / locking

* The app serialises requests with an `isUsing` flag and stops its background status poll
  while talking to the device.
* After writes it calls `vendorSleep()` (platform default, ~10 ms) and pauses ~10 ms
  between send and read.
* Reads of chunked data need ~20–40 ms.
* Flashing / calibration operations sleep up to 2 s — not used here.

## 12. What is deliberately NOT implemented

* `SET_RESERT` (`0x01`)
* calibration start/stop (`0x1C`, `0x1E`)
* firmware / bootloader / flash-erase (`0xAC`, help PIDs)
* any write without an explicit `--apply`
* OLED/TFT/screen commands (absent on this model)

## 13. Confirmed vs unconfirmed

**Confirmed on hardware**: transport (feature report 0/64 on interface 2), both response
styles, identification/version, profile/report/debounce/kboption/sleep reads, RGB and side
RGB reads, all four keymap layers (identical to `defaultMatrix`), FN layer (matches
`defaultFnMatrix`/`defaultFnMacMatrix` except a few slots), macros 0–4, all hall-effect
pages listed above, no feature-list support.

**Not verified by writing**: RGB writes, profile/debounce/rate/sleep/kboption writes,
keymap/macro/hall writes. The packet layouts are taken verbatim from the vendor code and
are exposed behind `--apply` with a dry-run default.

**Open questions**: exact meaning of key-mode value `0x01`; whether “lift travel” is
measured from the top or bottom of the keystroke; packed (non-simple) keymap entries.
