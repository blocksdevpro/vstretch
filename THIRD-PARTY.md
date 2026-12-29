# Third-party software

vstretch is under the [MIT license](LICENSE). `vstretch.exe` also contains work by other people, under their own licenses.

| What | Where it is used | Copyright | License |
| --- | --- | --- | --- |
| [GPUI](https://crates.io/crates/gpui) | Draws the settings window | 2022-2025 Zed Industries, Inc. | [Apache-2.0](crates/ui/LICENSE-APACHE) |
| [Inter](https://github.com/rsms/inter) 4.001 | The window's typeface. Reduced to the characters it needs | 2016 The Inter Project Authors | [SIL Open Font License 1.1](crates/ui/fonts/LICENSE.txt) |
| [Lucide](https://lucide.dev) | The window's icons | 2026 Lucide Icons and Contributors. Some icons are from Feather, 2013-present Cole Bemis | [ISC and MIT](crates/ui/icons/LICENSE.txt) |
| [NVAPI](https://github.com/NVIDIA/nvapi) | Custom-size driver structures and interface IDs | NVIDIA CORPORATION & AFFILIATES | [MIT](crates/core/src/display/win32/NVAPI-LICENSE.txt) |

The other Rust crates are listed with their exact versions in [Cargo.lock](Cargo.lock). They use permissive licenses, mostly MIT or Apache-2.0, also BSD, ISC, Zlib and Unicode-3.0. One is worth naming:

- [option-ext](https://crates.io/crates/option-ext) is under the [Mozilla Public License 2.0](https://www.mozilla.org/MPL/2.0/). vstretch uses it unchanged. Its source is on that page.

To list the license of every crate for the Windows build:

```powershell
cargo tree --target x86_64-pc-windows-msvc --edges normal --prefix none --format "{p} {l}"
```
