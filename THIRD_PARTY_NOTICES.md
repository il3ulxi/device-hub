# Third-Party Notices

Device HUB bundles or derives from the following third-party works.

## Vendored code

| Package | Copyright | License | Notes |
| --- | --- | --- | --- |
| `vendor/gpui-pre`, `vendor/gpui-pre-windows` | Zed Industries | Apache-2.0 (`LICENSE-APACHE` in each source dir; `licenses/gpui-pre*-LICENSE-APACHE` in Windows packages) | GPUI fork with a GPU backdrop-filter patch; see `vendor/README.md` in the source tree |
| Shader material adapted from gpui-liquid-glass | 1234igor | MIT (`licenses/gpui-liquid-glass-LICENSE-MIT`) | DirectX adaptation of revision `c002c4d3758f934fdfaf173e8214a24eb65a05cd` |

## Code ported from forks of this project

| Code | Origin | License | Notes |
| --- | --- | --- | --- |
| `crates/devhub-hid/src/logitech.rs`, `crates/devhub-hid/fixtures/logitech/g703-wired-profile1.txt` | [fujisha/device-hub](https://github.com/fujisha/device-hub) at `eb4ca0d` (Logitech HID++ 2.0 driver, verified there on a G703 LIGHTSPEED) | Apache-2.0 OR MIT (same as this project) | Ported to this tree for the G502 X LIGHTSPEED. Changed here: nothing is written when the device is opened, lighting is declared only when the device has it, replies are matched by a rotating software id, directory entries use the padding byte seen on real hardware, and writes are disabled until backup and read-back verification exist. Its notes credit the public HID++ 2.0 specification, libratbag and Solaar for the protocol layout. |
| `crates/devhub-hid/examples/logiread.rs` | Conversation layer modelled on `examples/logiprobe.rs` of fujisha/device-hub | Apache-2.0 OR MIT | Rewritten as a read-only probe with an allow-list of requests. |
| G502 button order and profile sector layout notes in `docs/LOGITECH_G502X.md` | Cross-checked against `docs/LOGITECH.md` of [karupoka47/device-hub](https://github.com/karupoka47/device-hub) at `d33af12` (G502 HERO) | Apache-2.0 OR MIT | No code copied. |

## Bundled fonts (`crates/device-hub/fonts/`)

All embedded into `device-hub.exe` at build time.

| Font | Copyright | License |
| --- | --- | --- |
| Geist | The Geist Project Authors | SIL OFL 1.1 (`licenses/Geist-OFL.txt`) |
| IBM Plex Sans JP | IBM Corp. | SIL OFL 1.1 (`licenses/IBMPlexSansJP-OFL.txt`) |
| Zen Maru Gothic | The Zen Maru Gothic Authors | SIL OFL 1.1 (`licenses/ZenMaruGothic-OFL.txt`) |

## Icons

The UI includes SVG paths derived from [Lucide](https://lucide.dev) (ISC,
with MIT terms for icons derived from Feather). See `licenses/lucide-LICENSE`.

## Analysis material

The repository documents observed protocol behavior and includes device
report captures used as test fixtures. Copies of vendor web bundles and
extracted source files are kept outside the tracked source tree.
