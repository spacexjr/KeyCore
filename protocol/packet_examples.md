# Real captured packets — FUN60 PRO (3151:5029)

All frames below were captured on Linux from `/dev/hidraw7` (USB interface 2) by sending a
64-byte feature report (report id 0) and reading the feature report back. Responses are
shown stripped of the leading report-id byte.

## Scalar GETs

```
GET_USB_VERSION      send 8F … … … … … … <ck>
  recv 8F 28 0A 00 00 00 00 02 04 00 …
       cmd  ^^^^^^^^^^^^ id=0x00000A28=2600
       version = resp[8]<<8|resp[7] = 0x0402 = 1026

GET_REPORT (0x83)
  recv 83 00 00 00 00 00 00 7C 00 …            resp[2]=0 -> 8000 Hz, ck=0x7C

GET_PROFILE (0x84)
  recv 84 00 00 00 00 00 00 7B 00 …            profile 0

GET_LEDONOFF (0x85)
  recv 85 00 00 00 00 00 00 7A 00 …

GET_DEBOUNCE (0x86)
  recv 86 00 00 00 00 00 00 79 00 …            debounce 0

GET_LEDPARAM (0x87)
  recv 87 04 02 04 00 F5 F5 F5 00 …
       effect=4 (Wave) speed=2 bright=4 option_byte=0x00 rgb=(245,245,245)
       NOTE: byte 7 is blue, not a checksum.
       The low nibble of the option byte selects a COMMONCOLOR entry; 0 = red,
       which is what the vendor UI displays for these bytes.

GET_SLEDPARAM (0x88)
  recv 88 01 03 04 08 FF FF FF 00 …            AlwaysOn, speed 3, bright 4, dazzle, white

GET_KBOPTION (0x89)
  recv 89 00 00 00 00 00 00 76 00 …            win, fn=0, anti-touch off, RT 0, no WASD swap

GET_SLEEPTIME (0x91)
  recv 91 00 00 00 00 00 00 6E 78 00 78 00 0C 03 E0 01
       bt=120 s, 24g=120 s, deep_bt=780 s, deep_24=480 s

GET_FEATURE_LIST (0xE6)
  recv E6 00 00 00 00 00 00 19 00 …            resp[1]!=0xAA -> unsupported on this model

GET_MLED_VERSION (0xAE) / GET_OLED_VERSION (0xAD)
  recv AE 00 00 00 00 00 00 51 00 …            version 0
  recv AD 00 00 00 00 00 00 52 00 …
```

## Chunked GET — raw payload, no header

```
GET_KEYMATRIX layer 0 chunk 0
  send 8A 00 FF 00 00 …
  recv 00 00 00 00 00 00 29 00 00 00 2B 00 00 00 39 00
       00 00 E1 00 00 00 E0 00 00 00 00 00 00 00 1E 00
       00 00 14 00 00 00 04 00 00 00 00 00 00 00 00 00
       00 00 00 00 00 00 1F 00 00 00 1A 00 00 00 16 00
  == class _0.defaultMatrix[0..64] byte-for-byte
  key usage ids at offset 2 of each 4-byte slot: 41(Esc) 43(Tab) 57(Caps) 225(Shift) …

GET_MACRO 0 chunk 0
  send 8B 00 00 …
  recv 05 00 04 9E 04 1E 05 9E 05 1E 06 9E 06 1E 2C 9E 2C 1E 00 00 …
       repeat=5, A↓ A↑ B↓ B↑ C↓ C↑ Space↓ Space↑

GET_MACRO 2 chunk 0
  recv FF FF FF FF …                          unprogrammed flash -> empty

GET_MULTI_MAGNETISM sub 0 (travel) page 0
  send E5 00 01 00 …
  recv C8 00 23 00 23 00 23 00 23 00 23 00 C8 00 23 00 …
       u16 LE per key; 0x0023=35 -> 0.35 mm, 0x00C8=200 -> 2.00 mm (unused slots)

GET_MULTI_MAGNETISM sub 1 (lift travel) page 0
  recv C8 00 81 00 81 00 81 00 81 00 81 00 C8 00 81 00 …
       real keys 0x0081=129 -> 1.29 mm, unused slots 2.00 mm

GET_MULTI_MAGNETISM sub 7 (key modes) page 0
  recv 80 01 01 01 01 01 80 01 01 01 80 80 80 01 …
       0x80 = normal+fire, 0x01 = mode 1

GET_MULTI_MAGNETISM sub 9 (SnapKey bind) page 0
  recv FF FF FF FF FF FF FF FF FF 15 FF FF ...
       slot 9 (A) -> 21 (D), slot 21 -> 9; all others 0xFF = unbound

GET_MULTI_MAGNETISM sub 11 (SOCD direction) page 0
  send E5 0B 01 00 00 00 00 0E
  recv E5 0B 01 00 00 00 00 0E ...    <-- echoes the request; unsupported
```

## SET lighting — colour fix confirmed on hardware

```
SET_LEDPARAM AlwaysOn green (correct, FUN60 PRO low nibble 0x08)
  send 07 01 02 04 58 00 FF 00 9A ...
       effect=1 speed=2 bright=4 option=0x58 (5<<4 | NORMAL=8) rgb=00 ff 00
  recv 87 01 02 04 58 00 FF 00 9A ...    read-back stores the written RGB

SET_LEDPARAM AlwaysOn magenta
  send 07 01 02 04 58 FF 00 FF ...
  recv 87 01 02 04 58 FF 00 FF ...       verified

Restored factory state:
  send 07 04 02 04 08 F5 F5 F5 ...
  recv 87 04 02 04 08 F5 F5 F5 ...    Wave, speed 2, bright 4, palette red
```

## SET magnetic — Rapid Trigger and SnapKey

```
SET_MULTI_MAGNETISM rapid trigger on, slot 9
  send 65 07 00 09 01 00 00 89 87 ...
       mode 0x87 (was 0x07) -- fire bit toggled, snap mode preserved
  recv (after settle) mode 0x87

SET_MULTI_MAGNETISM SnapKey pair A(9) <-> D(21), vendor setSnapKeySimple sequence
  send 65 07 00 09 00 00 00 8A 87 ...   mode snap+fire slot A, last=0
  send 65 07 00 15 00 00 00 7E 87 ...   mode snap+fire slot B, last=0
  send 65 09 00 09 00 00 00 88 15 ...   bind A->B, last=0
  send 65 09 00 15 01 00 00 7B 09 ...   bind B->A, last=1  (commit)
```

## Timing observations

* Scalar response ready in ~10–20 ms; a one-shot read is often one command behind → retry.
* Chunked response ready in ~20–40 ms; read twice, keep the second frame.
* Reading is non-destructive: all frames above were captured with read-only commands.
