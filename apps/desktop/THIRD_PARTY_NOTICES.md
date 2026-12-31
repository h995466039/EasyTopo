# Third-Party Notices

## Lucide Icons 1.96.0 (subset)

The desktop application bundles a 61-glyph TTF subset of Lucide Icons in
`assets/fonts/lucide-subset.ttf`.

- Upstream package: `lucide-static@1.96.0`
- Upstream files: `font/lucide.ttf` and `font/codepoints.json`
- Distribution source: https://unpkg.com/lucide-static@1.96.0/font/lucide.ttf
- License: ISC; selected icons derived from Feather are also covered by the
  Feather MIT license reproduced below.

### ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY
AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM
LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR
OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.

### Feather MIT License

The following 21 bundled glyphs are derived from the Feather project. Current
Lucide names from `codepoints.json` are shown first, with the matching Feather
attribution alias in parentheses where it differs:

`arrow-down`, `arrow-up`, `check`, `chevron-down`, `chevron-right`,
`circle-alert` (`alert-circle`), `compass`, `crosshair`, `database`, `link`,
`monitor`, `move`, `panel-left` (`sidebar`), `radio`, `search`, `server`,
`target`, `triangle-alert` (`alert-triangle`), `x`, `zoom-in`, and `zoom-out`.

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Note: the bundled font subset contains 61 icon glyphs from the upstream Lucide
font. The subset was generated locally with FontTools without modifying glyph
outlines.

## Parsing Plugin Runtime Dependencies

The desktop distribution includes `plugin-runner`. The table below covers the
union of the normal dependency closure for Windows x64 and macOS arm64, plus
the locked `string-interner` dependency chain recorded for `wasmi_collections`.
Versions match `Cargo.lock`, and license expressions are copied verbatim from
the corresponding locked crate manifests. The legacy `MIT/Apache-2.0` spelling
is retained where upstream declares it.

| Crate | Version | License | Upstream |
| --- | --- | --- | --- |
| `adler2` | `2.0.1` | `0BSD OR MIT OR Apache-2.0` | https://github.com/oyvindln/adler2 |
| `arrayvec` | `0.7.9` | `MIT OR Apache-2.0` | https://github.com/bluss/arrayvec |
| `bitflags` | `2.13.3` | `MIT OR Apache-2.0` | https://github.com/bitflags/bitflags |
| `block-buffer` | `0.10.4` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `bumpalo` | `3.20.4` | `MIT OR Apache-2.0` | https://github.com/fitzgen/bumpalo |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/cfg-if |
| `cpufeatures` | `0.2.17` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/utils |
| `crc32fast` | `1.5.6` | `MIT OR Apache-2.0` | https://github.com/srijs/rust-crc32fast |
| `crypto-common` | `0.1.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `digest` | `0.10.7` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/traits |
| `downcast-rs` | `2.0.2` | `MIT OR Apache-2.0` | https://github.com/marcianx/downcast-rs |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/equivalent |
| `errno` | `0.3.15` | `MIT OR Apache-2.0` | https://github.com/lambda-fairy/rust-errno |
| `fastrand` | `2.5.0` | `Apache-2.0 OR MIT` | https://github.com/smol-rs/fastrand |
| `flate2` | `1.2.0` | `MIT OR Apache-2.0` | https://github.com/rust-lang/flate2-rs |
| `foldhash` | `0.1.5` | `Zlib` | https://github.com/orlp/foldhash |
| `generic-array` | `0.14.7` | `MIT` | https://github.com/fizyk20/generic-array.git |
| `getrandom` | `0.4.4` | `MIT OR Apache-2.0` | https://github.com/rust-random/getrandom |
| `hashbrown` | `0.15.5` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `hashbrown` | `0.17.2` | `MIT OR Apache-2.0` | https://github.com/rust-lang/hashbrown |
| `indexmap` | `2.15.0` | `Apache-2.0 OR MIT` | https://github.com/indexmap-rs/indexmap |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | https://github.com/dtolnay/itoa |
| `libc` | `0.2.192` | `MIT OR Apache-2.0` | https://github.com/rust-lang/libc |
| `libm` | `0.2.16` | `MIT` | https://github.com/rust-lang/compiler-builtins |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | https://github.com/rust-lang/log |
| `memchr` | `2.8.4` | `Unlicense OR MIT` | https://github.com/BurntSushi/memchr |
| `miniz_oxide` | `0.9.1` | `MIT OR Zlib OR Apache-2.0` | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| `multi-stash` | `0.2.0` | `MIT/Apache-2.0` | https://github.com/robbepop/multi-stash |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | https://github.com/matklad/once_cell |
| `proc-macro2` | `1.0.113` | `MIT OR Apache-2.0` | https://github.com/dtolnay/proc-macro2 |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | https://github.com/dtolnay/quote |
| `rustix` | `1.1.7` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/rustix |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.230` | `MIT OR Apache-2.0` | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | https://github.com/serde-rs/json |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` | https://github.com/RustCrypto/hashes |
| `simd-adler32` | `0.3.10` | `MIT` | https://github.com/mcountryman/simd-adler32 |
| `smallvec` | `1.16.7` | `MIT OR Apache-2.0` | https://github.com/smallvec/smallvec |
| `spin` | `0.9.9` | `MIT` | https://github.com/mvdnes/spin-rs.git |
| `string-interner` | `0.19.0` | `MIT/Apache-2.0` | https://github.com/robbepop/string-interner |
| `syn` | `3.0.12` | `MIT OR Apache-2.0` | https://github.com/dtolnay/syn |
| `tempfile` | `3.27.0` | `MIT OR Apache-2.0` | https://github.com/Stebalien/tempfile |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` | https://github.com/Lokathor/tinyvec |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` | https://github.com/paholg/typenum |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/dtolnay/unicode-ident |
| `unicode-normalization` | `0.1.26` | `(MIT OR Apache-2.0) AND Unicode-3.0` | https://github.com/unicode-rs/unicode-normalization |
| `wasmi` | `0.46.0` | `MIT/Apache-2.0` | https://github.com/wasmi-labs/wasmi |
| `wasmi_collections` | `0.46.0` | `MIT/Apache-2.0` | https://github.com/wasmi-labs/wasmi |
| `wasmi_core` | `0.46.0` | `MIT/Apache-2.0` | https://github.com/wasmi-labs/wasmi |
| `wasmi_ir` | `0.46.0` | `MIT/Apache-2.0` | https://github.com/wasmi-labs/wasmi |
| `wasmparser` | `0.228.0` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | https://github.com/bytecodealliance/wasm-tools/tree/main/crates/wasmparser |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | https://github.com/microsoft/windows-rs |
| `zip` | `2.6.1` | `MIT` | https://github.com/zip-rs/zip2.git |
| `zmij` | `1.0.23` | `MIT` | https://github.com/dtolnay/zmij |
| `zopfli` | `0.8.4` | `Apache-2.0` | https://github.com/zopfli-rs/zopfli |
