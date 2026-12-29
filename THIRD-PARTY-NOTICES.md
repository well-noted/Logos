# Third-party notices

**Not legal advice.** Code in Logos that comes
from other projects, with the notices their licences ask to be kept, and the licences of the
dependencies the programs use. A copy of this file and of `THIRD-PARTY-LICENSES.txt` goes with any binary build of Logos. The
part between the two `GENERATED` marker lines at the end is written by `cargo xtask licenses`;
the rest is by hand. Where the project's own licence stands is in the README's licence section.

## fdlibm 5.3

`crates/logos-strictmath/src/lib.rs` is a port to Rust of functions of fdlibm 5.3, the
C library Java's `StrictMath` is defined by, so that the native engine's logarithm, sine,
cosine and arctangents give NetLogo's results bit for bit: `log` from `e_log.c`; `sin` and
`cos` from `s_sin.c`, `s_cos.c`, `k_sin.c`, `k_cos.c` and `e_rem_pio2.c` (and, for arguments past
2^19 * pi/2, `k_rem_pio2.c` in `strict_pio2.rs`, taken from the Rust `libm` crate's port of it,
MIT or Apache-2.0, with fdlibm's notice below kept in that file too); `atan` and `atan2`
from `s_atan.c` and `e_atan2.c`; `tan` from `s_tan.c` and `k_tan.c`, `acos` from `e_acos.c`, and `asin` and
`pow` from `e_asin.c` and `e_pow.c` as ported in the Rust `libm` crate (MIT or Apache-2.0), in
`strict_funcs.rs`. The native engine and `crates/logos-landscape` both use that one crate (no copy), so
that the landscape primitives give the same bits in Rust and in Java. fdlibm's notice, also kept
in both files:

> Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
>
> Developed at SunSoft, a Sun Microsystems, Inc. business. Permission to use, copy, modify,
> and distribute this software is freely granted, provided that this notice is preserved.

## Written from published algorithms

These are implemented from their papers, with no code from a reference implementation, and so
carry no notice. They are listed so a reviewer can see where they are.

- MT19937, the Mersenne Twister (M. Matsumoto and T. Nishimura, 1998), as NetLogo seeds and
  draws from it: `crates/logos-engine-native/src/rng.rs`, checked against CPython's generator
  and the C++ standard's check value.
- Philox 4x32-10 (J. K. Salmon, M. A. Moraes, R. O. Dror and D. E. Shaw, "Parallel random
  numbers: as easy as 1, 2, 3", 2011), for parallel mode's fast mode:
  `crates/logos-engine-native/src/rng.rs` (`philox`).
- The sRGB transfer function (IEC 61966-2-1), for a gray image's colors as Java reads them:
  `crates/logos-engine-native/src/prims/images.rs` (`srgb`).

## The Independent JPEG Group's libjpeg

`crates/logos-engine-native/src/prims/jpeg.rs` decodes JPEG images with the arithmetic of the
IJG's libjpeg, which Java's image reader uses, so that the native engine's pixels are NetLogo's:
its integer inverse DCT, the way it spreads color samples kept at half size, and its YCbCr to
RGB conversion. The code was written for Logos from the JPEG standard and the facts of that
arithmetic; none of libjpeg's code is copied. As the decoder is based in part on libjpeg's
methods, the acknowledgment libjpeg's licence asks for goes with it:

> This software is based in part on the work of the Independent JPEG Group.

## Not code, but not under Logos's licence

- The NetLogo models in `corpus/` are under CC BY-NC-SA 3.0 (see `corpus/README.md` and
  `corpus/conformance-models/README.md`). The recordings made from them are published
  separately, as an archive attached to a release, under the same licence; they are not
  in the public source tree. A binary build contains none of these.
- The JVM bridge in `bridge/` is GPL-3.0-or-later and runs inside NetLogo's process. A
  build that includes it is under the GPL as a whole for that part; a copy of the GPL
  (`bridge/LICENSE`) goes with it.

## Natural Earth's populated places

The place search on the map step of New model from a place reads `app/src/placesearch/places.txt`:
about 7,300 places (name, region, country, latitude, longitude, population) from Natural Earth,
Populated Places (simple), 1:10m Cultural Vectors, version 4.1.0 (naturalearthdata.com), made by
`tools/place-search/build_places.py`. Natural Earth is in the public domain; its terms say no
permission is needed and credit is not required. The app credits it anyway, in the search list.
`places.dictionary.toml` beside the file records the source, license and error.

## ColorBrewer's color schemes

`crates/logos-engine-native/src/prims/schemes.txt` holds the colors of ColorBrewer's color
schemes, recorded from NetLogo 7.0.4's `palette` extension, which has them, so that the native
engine's `palette:scheme-colors` and `palette:scale-scheme` give the same colors. The colors stay in the engine. ColorBrewer is by Cynthia A. Brewer (The Pennsylvania State
University) and is under an Apache-style licence that asks for this acknowledgment in the
documentation that goes with a copy, and the full text of the license goes with a binary build:

> This product includes color specifications and designs developed by Cynthia Brewer
> (http://colorbrewer.org/).

## NetLogo's LLM extension

`crates/logos-engine-native/src/prims/llm.rs` runs the primitives of NetLogo's LLM extension
1.1.0 (`github.com/NetLogo/Netlogo-LLM-Extension`). No code is taken from it. The engine
was written from the extension's documentation and from what NetLogo 7.0.4 with the extension
installed does. Some of its text is reproduced as the extension gives it, so that a model sees
the same values:

- the setup instructions `llm:provider-help` reports;
- the model catalog `llm:list-models` shows;
- the instructions it sends with `llm:choose`, `llm:chat-json` and `llm:decide`;
- its error messages.

`crates/logos-engine-native/tests/llm/netlogo.json` records what the extension sent and
reported. The extension is under the BSD 3-Clause License:

> BSD 3-Clause License
>
> Copyright (c) 2025, JNK234
>
> Redistribution and use in source and binary forms, with or without modification, are
> permitted provided that the following conditions are met:
>
> 1. Redistributions of source code must retain the above copyright notice, this list of
>    conditions and the following disclaimer.
> 2. Redistributions in binary form must reproduce the above copyright notice, this list of
>    conditions and the following disclaimer in the documentation and/or other materials
>    provided with the distribution.
> 3. Neither the name of the copyright holder nor the names of its contributors may be used to
>    endorse or promote products derived from this software without specific prior written
>    permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS
> OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
> MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
> COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
> EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE
> GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
> ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
> NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED
> OF THE POSSIBILITY OF SUCH DAMAGE.

## The file readers

`crates/logos-readers` reads the files a user attaches to the assistant chat or grants it
(PDF, spreadsheets, Word and OpenDocument text, Parquet, Feather and Arrow, images). Its
crates are in the generated list below with the rest. SPSS, Stata and SAS files are read by the
project's own Python (pyreadstat or pandas), which Logos does not ship.

## Platform icons

The three icons next to the download links in the README (`docs/media/icons/`) are shown in a grey fill:

- **Apple and Linux:** from [Simple Icons](https://simpleicons.org) version 16.40.0, released under CC0 1.0 (public domain dedication). The Apple and Linux names and marks belong to their owners; the icons are used only to point to the matching download.
- **Windows:** the `windows` brand icon from [Font Awesome Free](https://fontawesome.com) 6.7.2, copyright Fonticons, Inc., released under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The fill color was changed. The Microsoft Windows name and logo belong to Microsoft.

## Logos's own models

The models Logos ships, listed in its Models Library from `examples/library.toml`, are not all
under Logos's license: some carry other people's code or data. Each model's license is the one
the license file in its folder states (`LICENSE.md`), and the Models Library shows it on the
model's entry. A model whose folder states none is marked "license not stated" until its
author decides.

- **Dust Bowl on a real place: Morton County, Kansas** (`Dust-Bowl-real-place-native.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later); its data keep their own terms
- **Alaska mixed economies** (`alaska-mixed-economies.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later); the three edge files in `data/alaska/` are the authors' (Baggio et al. 2016), GNU General Public License v3, kept byte for byte with their LICENSE and a NOTICE.md
- **Irrigation Game** (`irrigation-game.nlogox`): MIT OR Apache-2.0
- **Corded Ware households, graves and patrilines** (`corded-ware.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later); its data are figures and tables from published papers, each with its source and terms in its dictionary
- **Heatwave fires, 1941 and 2021** (`heatwave-fires.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later); its data keep their own terms, stated in each data file's dictionary
- **The CAP theorem** (`cap-theorem.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later)
- **Paxos** (`paxos.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later)
- **Raft** (`raft.nlogox`): GNU General Public License v3.0 or later (GPL-3.0-or-later)

The data files these models read keep their own sources and terms, recorded beside them
(`ATTRIBUTION.md`, `NOTICE.md` files and the `*.dictionary.toml` files).

## What was and was not checked

The license of each dependency is what its package says (Cargo.toml or package.json). The texts
and copyright notices that MIT, Apache, BSD, ISC, Zlib, MPL, OFL and similar licenses ask to
travel with a binary are in `THIRD-PARTY-LICENSES.txt`, written by `cargo xtask licenses` from the
package sources (Rust crates from the cargo registry; npm packages from `app/node_modules` or the
tarballs named in `package-lock.json`, checked against its integrity hashes): each distinct text
once, with the packages that carry it. A binary release includes that file, this file,
`LICENSE-MIT`, `LICENSE-APACHE` and, with the bridge, `bridge/LICENSE`. `cargo xtask licenses
--check` fails when a package has no license text or when either generated file is out of date.

What it does not do: a package that ships no license file gets the standard text of a license it
offers (MIT and BSD-3-Clause with the manifest's authors as the copyright holder; Apache-2.0,
MPL-2.0 and BSL-1.0 as other packages ship them) and is listed in the file under "Packages whose
text is the license's standard text"; the license field was not checked against the package's
own files; and nothing here is legal advice. NetLogo's own jars are not in the installer;
the bridge jar holds only the bridge's classes (`compileOnly` in `bridge/build.gradle.kts`).

### Dependencies (generated)

Made by `cargo xtask licenses` from `cargo metadata --locked` (the crates the programs in
`crates/` reach through normal and build dependencies with the default features, which
include the GPU through `wgpu`, on every target, so more than any one build) and
`app/package-lock.json` (packages that are not development-only). The licence is what the
package says. The texts and copyright notices themselves are in `THIRD-PARTY-LICENSES.txt`
(written by the same command), which goes with every binary build. `cargo xtask licenses
--check` fails when a licence is not on the allowed list, a package has no license text,
or either file is out of date. Not legal advice.

#### Needing attention

Allowed, but each is listed because its licence asks for more than a notice: MPL-2.0 is a
file-level copyleft (the source of those files must stay available, and changes to them
are shared under it); OFL-1.1 is a font licence with its own notice; CDLA-Permissive-2.0
is a data licence.

- Rust `cssparser` 0.37.0: MPL-2.0
- Rust `cssparser-macros` 0.7.1: MPL-2.0
- Rust `dtoa-short` 0.3.5: MPL-2.0
- Rust `imbl` 7.0.2: MPL-2.0+
- Rust `imbl-sized-chunks` 0.2.0: MPL-2.0+
- Rust `option-ext` 0.2.0: MPL-2.0
- Rust `selectors` 0.38.0: MPL-2.0
- Rust `webpki-root-certs` 1.0.12: CDLA-Permissive-2.0
- Rust `webpki-roots` 1.0.9: CDLA-Permissive-2.0
- npm `@fontsource/ibm-plex-mono` 5.3.0: OFL-1.1
- npm `@fontsource/ibm-plex-sans` 5.3.0: OFL-1.1

Offered under a choice that includes a copyleft licence; the permissive choice is taken:

- Rust `r-efi` 5.3.0: MIT OR Apache-2.0 OR LGPL-2.1-or-later
- Rust `r-efi` 6.0.0: MIT OR Apache-2.0 OR LGPL-2.1-or-later

#### The GPU (`wgpu`)

The preview build has the GPU (the `gpu` feature is a default of the app and the CLI).
`wgpu` and the crates it brings:

- `gpu-allocator` 0.28.0: MIT OR Apache-2.0
- `naga` 30.0.1: MIT OR Apache-2.0
- `pollster` 1.0.1: Apache-2.0/MIT
- `wgpu` 30.0.1: MIT OR Apache-2.0
- `wgpu-core` 30.0.1: MIT OR Apache-2.0
- `wgpu-core-deps-apple` 30.0.1: MIT OR Apache-2.0
- `wgpu-core-deps-emscripten` 30.0.1: MIT OR Apache-2.0
- `wgpu-core-deps-windows-linux-android` 30.0.1: MIT OR Apache-2.0
- `wgpu-hal` 30.0.1: MIT OR Apache-2.0
- `wgpu-naga-bridge` 30.0.1: MIT OR Apache-2.0
- `wgpu-types` 30.0.1: MIT OR Apache-2.0

#### JVM

The bridge (`bridge/`, GPL-3.0-or-later) is compiled against the jars of an installed
NetLogo 7.0.4 and uses them at run time from that install; no jar is bundled in it
(`bridge/build.gradle.kts`, `compileOnly`). NetLogo and the libraries in its install are
under their own licences, which come with NetLogo. The bridge's tests use JUnit 5
(EPL-2.0), which is not shipped.

#### Python (the client, `python/`)

Recorded by hand from `python/pyproject.toml` (no Python environment is read); the
client is not part of the app's binaries.

- `websockets` >=13: BSD-3-Clause
- `typing_extensions` >=4.6, Python < 3.11: PSF-2.0
- `pyarrow` >=14, optional: Apache-2.0
- `pandas` >=2, optional: BSD-3-Clause

#### Rust crates (802)

By licence:

- (Apache-2.0 OR MIT) AND BSD-3-Clause: 1
- (MIT OR Apache-2.0) AND Unicode-3.0: 2
- 0BSD OR MIT OR Apache-2.0: 1
- Apache-2.0: 24
- Apache-2.0 / MIT: 1
- Apache-2.0 AND ISC: 1
- Apache-2.0 AND MIT: 2
- Apache-2.0 OR ISC OR MIT: 3
- Apache-2.0 OR MIT: 62
- Apache-2.0 WITH LLVM-exception: 20
- Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT: 5
- Apache-2.0/MIT: 7
- BSD-2-Clause: 1
- BSD-2-Clause OR Apache-2.0: 1
- BSD-2-Clause OR Apache-2.0 OR MIT: 2
- BSD-2-Clause OR MIT OR Apache-2.0: 2
- BSD-3-Clause: 6
- BSD-3-Clause AND MIT: 1
- BSD-3-Clause OR Apache-2.0: 2
- BSD-3-Clause OR MIT OR Apache-2.0: 2
- BSD-3-Clause/MIT: 1
- BSL-1.0: 2
- CC0-1.0: 1
- CC0-1.0 OR MIT-0 OR Apache-2.0: 1
- CDLA-Permissive-2.0: 2
- ISC: 5
- MIT: 172
- MIT / Apache-2.0: 1
- MIT OR Apache-2.0: 369
- MIT OR Apache-2.0 OR LGPL-2.1-or-later: 2
- MIT OR Apache-2.0 OR Zlib: 4
- MIT OR Zlib OR Apache-2.0: 2
- MIT/Apache-2.0: 26
- MPL-2.0: 5
- MPL-2.0+: 2
- Unicode-3.0: 18
- Unlicense OR MIT: 11
- Unlicense/MIT: 2
- Zlib: 4
- Zlib OR Apache-2.0 OR MIT: 26

All:

- ab_glyph 0.2.32: Apache-2.0
- ab_glyph_rasterizer 0.1.10: Apache-2.0
- adler2 2.0.1: 0BSD OR MIT OR Apache-2.0
- adobe-cmap-parser 0.4.1: MIT
- aead 0.6.1: MIT OR Apache-2.0
- aes 0.8.4: MIT OR Apache-2.0
- aes 0.9.3: MIT OR Apache-2.0
- ahash 0.8.12: MIT OR Apache-2.0
- aho-corasick 1.1.5: Unlicense OR MIT
- alloc-no-stdlib 3.0.0: BSD-3-Clause
- alloc-stdlib 0.3.0: BSD-3-Clause
- allocator-api2 0.2.21: MIT OR Apache-2.0
- alsa 0.11.0: Apache-2.0/MIT
- alsa-sys 0.4.0: MIT
- android_system_properties 0.1.6: MIT OR Apache-2.0
- anyhow 1.0.104: MIT OR Apache-2.0
- apple-native-keyring-store 1.0.2: MIT OR Apache-2.0
- approx 0.5.1: Apache-2.0
- arbitrary 1.5.0: MIT OR Apache-2.0
- arboard 3.6.1: MIT OR Apache-2.0
- archery 1.2.3: MIT
- argon2 0.6.0: MIT OR Apache-2.0
- arrayref 0.3.9: BSD-2-Clause
- arrayvec 0.7.8: MIT OR Apache-2.0
- arrow-array 60.0.0: Apache-2.0 AND MIT
- arrow-buffer 60.0.0: Apache-2.0
- arrow-cmp 60.0.0: Apache-2.0
- arrow-data 60.0.0: Apache-2.0
- arrow-ipc 60.0.0: Apache-2.0
- arrow-schema 60.0.0: Apache-2.0
- arrow-select 60.0.0: Apache-2.0
- ash 0.38.0+1.3.281: MIT OR Apache-2.0
- asn1-rs 0.7.2: MIT OR Apache-2.0
- asn1-rs-derive 0.6.0: MIT OR Apache-2.0
- asn1-rs-impl 0.2.0: MIT/Apache-2.0
- async-broadcast 0.7.2: MIT OR Apache-2.0
- async-channel 2.5.0: Apache-2.0 OR MIT
- async-executor 1.14.0: Apache-2.0 OR MIT
- async-io 2.6.0: Apache-2.0 OR MIT
- async-lock 3.4.2: Apache-2.0 OR MIT
- async-process 2.5.0: Apache-2.0 OR MIT
- async-recursion 1.2.0: MIT OR Apache-2.0
- async-signal 0.2.14: Apache-2.0 OR MIT
- async-task 4.7.1: Apache-2.0 OR MIT
- async-trait 0.1.92: MIT OR Apache-2.0
- atk 0.18.2: MIT
- atk-sys 0.18.2: MIT
- atoi_simd 0.18.1: MIT OR Apache-2.0
- atomic-waker 1.1.2: Apache-2.0 OR MIT
- autocfg 1.5.1: Apache-2.0 OR MIT
- base64 0.21.7: MIT OR Apache-2.0
- base64 0.22.1: MIT OR Apache-2.0
- base64 0.23.1: MIT OR Apache-2.0
- base64ct 1.8.3: Apache-2.0 OR MIT
- basic-udev 0.1.3: MIT OR Apache-2.0
- bit-set 0.10.0: Apache-2.0 OR MIT
- bit-set 0.8.0: Apache-2.0 OR MIT
- bit-vec 0.8.0: Apache-2.0 OR MIT
- bit-vec 0.9.1: Apache-2.0 OR MIT
- bitflags 1.3.2: MIT/Apache-2.0
- bitflags 2.13.2: MIT OR Apache-2.0
- blake2 0.11.0: MIT OR Apache-2.0
- block-buffer 0.10.4: MIT OR Apache-2.0
- block-buffer 0.12.1: MIT OR Apache-2.0
- block-padding 0.3.3: MIT OR Apache-2.0
- block-padding 0.4.2: MIT OR Apache-2.0
- block2 0.6.2: MIT
- blocking 1.7.0: Apache-2.0 OR MIT
- brotli 9.0.0: BSD-3-Clause AND MIT
- brotli-decompressor 6.0.1: BSD-3-Clause/MIT
- bs58 0.5.1: MIT/Apache-2.0
- bufrw 0.2.0: MIT
- bumpalo 3.20.3: MIT OR Apache-2.0
- bytemuck 1.25.2: Zlib OR Apache-2.0 OR MIT
- bytemuck_derive 1.12.1: Zlib OR Apache-2.0 OR MIT
- byteorder 1.5.0: Unlicense OR MIT
- byteorder-lite 0.1.0: Unlicense OR MIT
- bytes 1.12.1: MIT
- cairo-rs 0.18.5: MIT
- cairo-sys-rs 0.18.2: MIT
- calamine 0.37.0: MIT
- camino 1.2.6: MIT OR Apache-2.0
- cargo-platform 0.1.9: MIT OR Apache-2.0
- cargo_metadata 0.19.2: MIT
- cargo_toml 1.0.1: Apache-2.0 OR MIT
- cbc 0.1.2: MIT OR Apache-2.0
- cbc 0.2.1: MIT OR Apache-2.0
- cc 1.6.0: MIT OR Apache-2.0
- cesu8 1.1.0: Apache-2.0/MIT
- cfb 0.14.0: MIT
- cff-parser 0.2.0: MIT OR Apache-2.0
- cfg-expr 0.15.8: MIT OR Apache-2.0
- cfg-if 1.0.5: MIT OR Apache-2.0
- cfg_aliases 0.2.2: MIT
- chacha20 0.10.2: MIT OR Apache-2.0
- chacha20poly1305 0.11.0: Apache-2.0 OR MIT
- chrono 0.4.45: MIT OR Apache-2.0
- cipher 0.4.4: MIT OR Apache-2.0
- cipher 0.5.2: MIT OR Apache-2.0
- clipboard-win 5.4.1: BSL-1.0
- cmov 0.5.4: Apache-2.0 OR MIT
- codepage 0.1.3: Apache-2.0 OR MIT
- codespan-reporting 0.13.1: Apache-2.0
- color_quant 1.1.0: MIT
- combine 4.6.8: MIT
- concurrent-queue 2.5.0: Apache-2.0 OR MIT
- console_log 1.1.0: MIT/Apache-2.0
- const-oid 0.10.2: Apache-2.0 OR MIT
- const-random 0.1.18: MIT OR Apache-2.0
- const-random-macro 0.1.16: MIT OR Apache-2.0
- cookie 0.18.2: MIT OR Apache-2.0
- core-foundation 0.10.1: MIT OR Apache-2.0
- core-foundation-sys 0.8.7: MIT OR Apache-2.0
- core-graphics 0.25.0: MIT OR Apache-2.0
- core-graphics-types 0.2.0: MIT OR Apache-2.0
- core_detect 1.0.0: MIT/Apache-2.0
- core_maths 0.1.1: MIT
- coreaudio-rs 0.14.2: MIT/Apache-2.0
- countme 3.0.1: MIT OR Apache-2.0
- cpal 0.18.2: Apache-2.0
- cpubits 0.1.1: MIT OR Apache-2.0
- cpufeatures 0.2.17: MIT OR Apache-2.0
- cpufeatures 0.3.1: MIT OR Apache-2.0
- cranelift-assembler-x64 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-assembler-x64-meta 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-bforest 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-bitset 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-codegen 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-codegen-meta 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-codegen-shared 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-control 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-entity 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-frontend 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-isle 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-jit 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-module 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-native 0.137.0: Apache-2.0 WITH LLVM-exception
- cranelift-srcgen 0.137.0: Apache-2.0 WITH LLVM-exception
- crc32fast 1.5.2: MIT OR Apache-2.0
- crossbeam-channel 0.5.17: MIT OR Apache-2.0
- crossbeam-deque 0.8.8: MIT OR Apache-2.0
- crossbeam-epoch 0.9.21: MIT OR Apache-2.0
- crossbeam-utils 0.8.23: MIT OR Apache-2.0
- crunchy 0.2.4: MIT
- crypto-common 0.1.7: MIT OR Apache-2.0
- crypto-common 0.2.2: MIT OR Apache-2.0
- cssparser 0.37.0: MPL-2.0
- cssparser-macros 0.7.1: MPL-2.0
- ctor 1.0.13: Apache-2.0 OR MIT
- ctrlc 3.5.2: MIT/Apache-2.0
- ctutils 0.4.3: Apache-2.0 OR MIT
- darling 0.24.1: MIT
- darling_core 0.24.1: MIT
- darling_macro 0.24.1: MIT
- dasp_sample 0.11.0: MIT OR Apache-2.0
- data-encoding 2.11.1: MIT
- dbase 0.8.0: MIT
- dbus 0.9.12: Apache-2.0/MIT
- debug_unsafe 0.1.4: MIT OR Apache-2.0
- defmt 1.1.1: MIT OR Apache-2.0
- defmt-macros 1.1.1: MIT OR Apache-2.0
- defmt-parser 1.0.0: MIT OR Apache-2.0
- der-parser 10.0.0: MIT OR Apache-2.0
- deranged 0.5.8: MIT OR Apache-2.0
- derive_more 2.1.1: MIT
- derive_more-impl 2.1.1: MIT
- digest 0.10.7: MIT OR Apache-2.0
- digest 0.11.3: MIT OR Apache-2.0
- dirs 7.0.0: MIT OR Apache-2.0
- dirs-sys 0.5.0: MIT OR Apache-2.0
- dispatch2 0.3.1: Zlib OR Apache-2.0 OR MIT
- displaydoc 0.2.7: MIT OR Apache-2.0
- dlib 0.5.3: MIT
- dlopen2 0.8.2: MIT
- dlopen2_derive 0.4.3: MIT
- document-features 0.2.12: MIT OR Apache-2.0
- dom_query 0.28.0: MIT
- downcast-rs 1.2.1: MIT/Apache-2.0
- dpi 0.1.2: Apache-2.0 AND MIT
- dtoa 1.0.11: MIT OR Apache-2.0
- dtoa-short 0.3.5: MPL-2.0
- dunce 1.0.5: CC0-1.0 OR MIT-0 OR Apache-2.0
- dyn-clone 1.0.20: MIT OR Apache-2.0
- earcut 0.4.5: ISC
- ecb 0.1.2: MIT
- either 1.19.0: MIT OR Apache-2.0
- embed-resource 3.0.12: MIT
- embed_plist 1.2.2: MIT OR Apache-2.0
- encoding_rs 0.8.42: (Apache-2.0 OR MIT) AND BSD-3-Clause
- endi 1.1.1: MIT
- enumflags2 0.7.12: MIT OR Apache-2.0
- enumflags2_derive 0.7.12: MIT OR Apache-2.0
- equivalent 1.0.2: Apache-2.0 OR MIT
- erased-serde 0.4.10: MIT OR Apache-2.0
- errno 0.3.14: MIT OR Apache-2.0
- error-code 3.4.0: BSL-1.0
- euclid 0.20.14: MIT / Apache-2.0
- event-listener 5.4.2: Apache-2.0 OR MIT
- event-listener-strategy 0.5.4: Apache-2.0 OR MIT
- fast-float2 0.2.4: MIT OR Apache-2.0
- fastrand 2.5.0: Apache-2.0 OR MIT
- fax 0.2.7: MIT
- fdeflate 0.3.7: MIT OR Apache-2.0
- field-offset 0.3.6: MIT OR Apache-2.0
- filetime 0.2.30: MIT/Apache-2.0
- find-msvc-tools 0.1.14: MIT OR Apache-2.0
- fixedbitset 0.5.7: MIT OR Apache-2.0
- flatbuffers 25.12.19: Apache-2.0
- flate2 1.1.10: MIT OR Apache-2.0
- float_next_after 2.0.0: MIT
- fluent-uri 0.1.4: MIT
- fnv 1.0.7: Apache-2.0 / MIT
- foldhash 0.1.5: Zlib
- foldhash 0.2.0: Zlib
- fontconfig-parser 0.5.8: MIT
- fontdb 0.23.0: MIT
- foreign-types 0.5.0: MIT/Apache-2.0
- foreign-types-macros 0.2.4: MIT/Apache-2.0
- foreign-types-shared 0.3.1: MIT/Apache-2.0
- form_urlencoded 1.2.2: MIT OR Apache-2.0
- futures-channel 0.3.34: MIT OR Apache-2.0
- futures-core 0.3.34: MIT OR Apache-2.0
- futures-executor 0.3.34: MIT OR Apache-2.0
- futures-io 0.3.34: MIT OR Apache-2.0
- futures-lite 2.6.1: Apache-2.0 OR MIT
- futures-macro 0.3.34: MIT OR Apache-2.0
- futures-sink 0.3.34: MIT OR Apache-2.0
- futures-task 0.3.34: MIT OR Apache-2.0
- futures-util 0.3.34: MIT OR Apache-2.0
- gdk 0.18.2: MIT
- gdk-pixbuf 0.18.5: MIT
- gdk-pixbuf-sys 0.18.0: MIT
- gdk-sys 0.18.2: MIT
- gdkwayland-sys 0.18.2: MIT
- gdkx11 0.18.2: MIT
- gdkx11-sys 0.18.2: MIT
- generic-array 0.14.7: MIT
- geo 0.33.1: MIT OR Apache-2.0
- geo-types 0.7.20: MIT OR Apache-2.0
- geographiclib-rs 0.2.7: MIT
- gethostname 1.1.0: Apache-2.0
- getrandom 0.2.17: MIT OR Apache-2.0
- getrandom 0.3.4: MIT OR Apache-2.0
- getrandom 0.4.3: MIT OR Apache-2.0
- gif 0.14.2: MIT OR Apache-2.0
- gimli 0.33.0: MIT OR Apache-2.0
- gio 0.18.4: MIT
- gio-sys 0.18.1: MIT
- gl_generator 0.14.0: Apache-2.0
- glib 0.18.5: MIT
- glib-macros 0.18.5: MIT
- glib-sys 0.18.1: MIT
- glob 0.3.4: MIT OR Apache-2.0
- glow 0.17.0: MIT OR Apache-2.0 OR Zlib
- glutin_wgl_sys 0.6.1: Apache-2.0
- gobject-sys 0.18.0: MIT
- gpu-allocator 0.28.0: MIT OR Apache-2.0
- gtk 0.18.2: MIT
- gtk-sys 0.18.2: MIT
- gtk3-macros 0.18.2: MIT
- half 2.7.1: MIT OR Apache-2.0
- hash32 0.3.1: MIT OR Apache-2.0
- hashbrown 0.12.3: MIT OR Apache-2.0
- hashbrown 0.14.5: MIT OR Apache-2.0
- hashbrown 0.15.5: MIT OR Apache-2.0
- hashbrown 0.16.1: MIT OR Apache-2.0
- hashbrown 0.17.1: MIT OR Apache-2.0
- heapless 0.8.0: MIT OR Apache-2.0
- heck 0.4.1: MIT OR Apache-2.0
- heck 0.5.0: MIT OR Apache-2.0
- hermit-abi 0.5.3: MIT OR Apache-2.0
- hex 0.4.3: MIT OR Apache-2.0
- hidapi 2.6.7: MIT
- hkdf 0.13.0: MIT OR Apache-2.0
- hmac 0.13.0: MIT OR Apache-2.0
- html5ever 0.39.0: MIT OR Apache-2.0
- http 1.5.0: MIT OR Apache-2.0
- http-body 1.1.0: MIT
- http-body-util 0.1.5: MIT
- httparse 1.10.1: MIT OR Apache-2.0
- hybrid-array 0.4.15: MIT OR Apache-2.0
- hyper 1.12.0: MIT
- hyper-rustls 0.27.11: Apache-2.0 OR ISC OR MIT
- hyper-util 0.1.21: MIT
- i_float 1.16.0: MIT
- i_key_sort 0.10.3: MIT
- i_overlay 4.5.2: MIT OR Apache-2.0
- i_shape 1.18.0: MIT
- i_tree 0.18.0: MIT
- iana-time-zone 0.1.65: MIT OR Apache-2.0
- iana-time-zone-haiku 0.1.2: MIT OR Apache-2.0
- ico 0.5.0: MIT
- icu_collections 2.3.0: Unicode-3.0
- icu_locale_core 2.3.0: Unicode-3.0
- icu_normalizer 2.3.0: Unicode-3.0
- icu_normalizer_data 2.3.0: Unicode-3.0
- icu_properties 2.3.0: Unicode-3.0
- icu_properties_data 2.3.0: Unicode-3.0
- icu_provider 2.3.1: Unicode-3.0
- ident_case 1.0.1: MIT/Apache-2.0
- idna 1.1.0: MIT OR Apache-2.0
- idna_adapter 1.2.2: Apache-2.0 OR MIT
- image 0.25.10: MIT OR Apache-2.0
- image-webp 0.2.4: MIT OR Apache-2.0
- imbl 7.0.2: MPL-2.0+
- imbl-sized-chunks 0.2.0: MPL-2.0+
- indexmap 1.9.3: Apache-2.0 OR MIT
- indexmap 2.14.2: Apache-2.0 OR MIT
- infer 0.22.0: MIT
- inout 0.1.4: MIT OR Apache-2.0
- inout 0.2.2: MIT OR Apache-2.0
- ipnet 2.12.2: MIT OR Apache-2.0
- is-docker 0.2.0: MIT
- is-wsl 0.4.0: MIT
- itoa 1.0.18: MIT OR Apache-2.0
- javascriptcore-rs 1.1.2: MIT
- javascriptcore-rs-sys 1.1.1: MIT
- jiff 0.2.38: Unlicense OR MIT
- jiff-core 0.1.1: Unlicense OR MIT
- jiff-static 0.2.38: Unlicense OR MIT
- jiff-tzdb 0.1.9: Unlicense OR MIT
- jiff-tzdb-platform 0.1.3: Unlicense OR MIT
- jni 0.21.1: MIT/Apache-2.0
- jni 0.22.4: MIT OR Apache-2.0
- jni-macros 0.22.4: MIT OR Apache-2.0
- jni-sys 0.3.1: MIT OR Apache-2.0
- jni-sys 0.4.1: MIT OR Apache-2.0
- jni-sys-macros 0.4.1: MIT OR Apache-2.0
- js-sys 0.3.106: MIT OR Apache-2.0
- json-patch 4.2.0: MIT/Apache-2.0
- jsonptr 0.7.1: MIT OR Apache-2.0
- keyboard-types 0.8.3: MIT OR Apache-2.0
- keyring 4.2.0: MIT OR Apache-2.0
- keyring-core 1.0.0: MIT OR Apache-2.0
- khronos-egl 6.0.0: MIT/Apache-2.0
- khronos_api 3.1.0: Apache-2.0
- lazy_static 1.5.1: MIT OR Apache-2.0
- libappindicator 0.9.0: Apache-2.0 OR MIT
- libappindicator-sys 0.9.0: Apache-2.0 OR MIT
- libc 0.2.190: MIT OR Apache-2.0
- libdbus-sys 0.2.7: Apache-2.0/MIT
- libloading 0.7.4: ISC
- libloading 0.8.9: ISC
- libm 0.2.16: MIT
- libmimalloc-sys 0.1.49: MIT
- libredox 0.1.25: MIT
- linux-raw-sys 0.12.1: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- litemap 0.8.3: Unicode-3.0
- litrs 1.0.1: MIT OR Apache-2.0
- lock_api 0.4.14: MIT OR Apache-2.0
- log 0.4.34: MIT OR Apache-2.0
- lopdf 0.42.0: MIT
- lsp-server 0.7.9: MIT OR Apache-2.0
- lsp-types 0.97.0: MIT
- mach2 0.4.3: BSD-2-Clause OR MIT OR Apache-2.0
- mach2 0.6.0: BSD-2-Clause OR MIT OR Apache-2.0
- markup5ever 0.39.0: MIT OR Apache-2.0
- md-5 0.10.6: MIT OR Apache-2.0
- memchr 2.8.3: Unlicense OR MIT
- memmap2 0.9.12: MIT OR Apache-2.0
- memoffset 0.9.1: MIT
- mimalloc 0.1.52: MIT
- mime 0.3.17: MIT OR Apache-2.0
- minimal-lexical 0.2.1: MIT/Apache-2.0
- minisign-verify 0.3.2: MIT
- miniz_oxide 0.8.9: MIT OR Zlib OR Apache-2.0
- miniz_oxide 0.9.1: MIT OR Zlib OR Apache-2.0
- mio 1.2.4: MIT
- moxcms 0.8.1: BSD-3-Clause OR Apache-2.0
- muda 0.20.0: Apache-2.0 OR MIT
- multiversion_no_op 1.0.0: Apache-2.0 OR MIT
- naga 30.0.1: MIT OR Apache-2.0
- naga-types 30.0.1: MIT OR Apache-2.0
- ndk 0.9.0: MIT OR Apache-2.0
- ndk-context 0.1.1: MIT OR Apache-2.0
- ndk-sys 0.6.0+11769913: MIT OR Apache-2.0
- new_debug_unreachable 1.0.6: MIT
- nix 0.30.1: MIT
- nix 0.31.3: MIT
- nom 7.1.3: MIT
- nom 8.0.0: MIT
- num 0.4.3: MIT OR Apache-2.0
- num-bigint 0.4.8: MIT OR Apache-2.0
- num-bigint 0.5.1: MIT OR Apache-2.0
- num-complex 0.4.6: MIT OR Apache-2.0
- num-conv 0.2.2: MIT OR Apache-2.0
- num-derive 0.4.2: MIT OR Apache-2.0
- num-integer 0.1.47: MIT OR Apache-2.0
- num-iter 0.1.46: MIT OR Apache-2.0
- num-rational 0.4.2: MIT OR Apache-2.0
- num-traits 0.2.19: MIT OR Apache-2.0
- num_enum 0.7.6: BSD-3-Clause OR MIT OR Apache-2.0
- num_enum_derive 0.7.6: BSD-3-Clause OR MIT OR Apache-2.0
- objc2 0.6.5: MIT
- objc2-app-kit 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-audio-toolbox 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-avf-audio 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-cloud-kit 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-audio 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-audio-types 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-data 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-foundation 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-graphics 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-image 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-location 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-core-text 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-encode 4.1.0: MIT
- objc2-exception-helper 0.1.1: Zlib OR Apache-2.0 OR MIT
- objc2-foundation 0.3.2: MIT
- objc2-io-surface 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-metal 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-osa-kit 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-quartz-core 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-ui-kit 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-user-notifications 0.3.2: Zlib OR Apache-2.0 OR MIT
- objc2-web-kit 0.3.2: Zlib OR Apache-2.0 OR MIT
- oid-registry 0.8.1: MIT OR Apache-2.0
- once_cell 1.21.4: MIT OR Apache-2.0
- open 5.4.4: MIT
- openssl-probe 0.2.2: MIT OR Apache-2.0
- option-ext 0.2.0: MPL-2.0
- ordered-float 5.5.1: MIT
- ordered-stream 0.2.0: MIT OR Apache-2.0
- os_pipe 1.2.3: MIT
- osakit 0.3.1: MIT OR Apache-2.0
- owned_ttf_parser 0.25.1: Apache-2.0
- pango 0.18.3: MIT
- pango-sys 0.18.0: MIT
- parking 2.2.1: Apache-2.0 OR MIT
- parking_lot 0.12.5: MIT OR Apache-2.0
- parking_lot_core 0.9.12: MIT OR Apache-2.0
- parquet 60.0.0: Apache-2.0
- password-hash 0.6.1: MIT OR Apache-2.0
- pdf-extract 0.12.1: MIT
- pem 4.0.0: MIT
- percent-encoding 2.3.2: MIT OR Apache-2.0
- petgraph 0.8.3: MIT OR Apache-2.0
- phc 0.6.1: Apache-2.0 OR MIT
- phf 0.13.1: MIT
- phf_codegen 0.13.1: MIT
- phf_generator 0.13.1: MIT
- phf_macros 0.13.1: MIT
- phf_shared 0.13.1: MIT
- pin-project-lite 0.2.17: Apache-2.0 OR MIT
- piper 0.2.5: MIT OR Apache-2.0
- pkg-config 0.3.34: MIT OR Apache-2.0
- plist 1.10.1: MIT
- png 0.17.16: MIT OR Apache-2.0
- png 0.18.1: MIT OR Apache-2.0
- polling 3.11.0: Apache-2.0 OR MIT
- pollster 1.0.1: Apache-2.0/MIT
- poly1305 0.9.1: Apache-2.0 OR MIT
- pom 1.1.0: MIT
- portable-atomic 1.15.0: Apache-2.0 OR MIT
- portable-atomic-util 0.2.8: Apache-2.0 OR MIT
- postscript 0.14.1: Apache-2.0/MIT
- potential_utf 0.1.6: Unicode-3.0
- powerfmt 0.2.1: MIT OR Apache-2.0
- precomputed-hash 0.1.1: MIT
- presser 0.3.1: MIT OR Apache-2.0
- proc-macro-crate 1.3.1: MIT OR Apache-2.0
- proc-macro-crate 2.0.0: MIT OR Apache-2.0
- proc-macro-crate 3.5.0: MIT OR Apache-2.0
- proc-macro-error 1.0.4: MIT OR Apache-2.0
- proc-macro-error-attr 1.0.4: MIT OR Apache-2.0
- proc-macro2 1.0.107: MIT OR Apache-2.0
- profiling 1.0.18: MIT OR Apache-2.0
- proj4rs 0.2.1: MIT OR Apache-2.0
- proj4rs-geodesic 0.1.1: MIT OR Apache-2.0
- pxfm 0.1.30: BSD-3-Clause OR Apache-2.0
- qrcode 0.14.1: MIT OR Apache-2.0
- quick-error 2.0.1: MIT/Apache-2.0
- quick-xml 0.38.4: MIT
- quick-xml 0.41.0: MIT
- quick-xml 0.42.0: MIT
- quote 1.0.47: MIT OR Apache-2.0
- r-efi 5.3.0: MIT OR Apache-2.0 OR LGPL-2.1-or-later
- r-efi 6.0.0: MIT OR Apache-2.0 OR LGPL-2.1-or-later
- rand 0.10.3: MIT OR Apache-2.0
- rand_core 0.10.1: MIT OR Apache-2.0
- rand_core 0.9.5: MIT OR Apache-2.0
- rand_pcg 0.10.2: MIT OR Apache-2.0
- rand_xoshiro 0.7.0: MIT OR Apache-2.0
- range-alloc 0.1.5: MIT OR Apache-2.0
- rangemap 1.8.0: MIT/Apache-2.0
- raw-window-handle 0.6.2: MIT OR Apache-2.0 OR Zlib
- raw-window-metal 1.1.0: MIT OR Apache-2.0
- rayon 1.12.0: MIT OR Apache-2.0
- rayon-core 1.13.0: MIT OR Apache-2.0
- rcgen 0.14.10: MIT OR Apache-2.0
- redox_syscall 0.5.18: MIT
- redox_users 0.5.3: MIT
- ref-cast 1.0.27: MIT OR Apache-2.0
- ref-cast-impl 1.0.27: MIT OR Apache-2.0
- regalloc2 0.15.2: Apache-2.0 WITH LLVM-exception
- regex 1.13.1: MIT OR Apache-2.0
- regex-automata 0.4.18: MIT OR Apache-2.0
- regex-syntax 0.8.11: MIT OR Apache-2.0
- region 3.0.2: MIT
- renderdoc-sys 1.1.0: MIT OR Apache-2.0
- reqwest 0.13.5: MIT OR Apache-2.0
- rfd 0.16.0: MIT
- ring 0.17.14: Apache-2.0 AND ISC
- robust 1.2.0: MIT OR Apache-2.0
- rowan 0.17.0: MIT OR Apache-2.0
- roxmltree 0.20.0: MIT OR Apache-2.0
- rpassword 7.5.4: Apache-2.0
- rstar 0.12.2: MIT OR Apache-2.0
- rtoolbox 0.0.6: Apache-2.0
- rustc-hash 1.1.0: Apache-2.0/MIT
- rustc-hash 2.1.3: Apache-2.0 OR MIT
- rustc_version 0.4.1: MIT OR Apache-2.0
- rusticata-macros 4.1.0: MIT/Apache-2.0
- rustix 1.1.5: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- rustls 0.23.45: Apache-2.0 OR ISC OR MIT
- rustls-native-certs 0.8.5: Apache-2.0 OR ISC OR MIT
- rustls-pki-types 1.15.1: MIT OR Apache-2.0
- rustls-platform-verifier 0.7.1: MIT OR Apache-2.0
- rustls-platform-verifier-android 0.2.0: MIT OR Apache-2.0
- rustls-webpki 0.103.15: ISC
- rustversion 1.0.23: MIT OR Apache-2.0
- safe_arch 0.7.4: Zlib OR Apache-2.0 OR MIT
- same-file 1.0.6: Unlicense/MIT
- schannel 0.1.31: MIT
- schemars 0.8.22: MIT
- schemars 0.9.0: MIT
- schemars 1.2.2: MIT
- schemars_derive 0.8.22: MIT
- schemars_derive 1.2.2: MIT
- scopeguard 1.2.0: MIT OR Apache-2.0
- secret-service 5.2.0: MIT OR Apache-2.0
- security-framework 3.7.0: MIT OR Apache-2.0
- security-framework-sys 2.17.0: MIT OR Apache-2.0
- selectors 0.38.0: MPL-2.0
- semver 1.0.28: MIT OR Apache-2.0
- seq-macro 0.3.6: MIT OR Apache-2.0
- serde 1.0.229: MIT OR Apache-2.0
- serde-untagged 0.1.9: MIT OR Apache-2.0
- serde_core 1.0.229: MIT OR Apache-2.0
- serde_derive 1.0.229: MIT OR Apache-2.0
- serde_derive_internals 0.29.1: MIT OR Apache-2.0
- serde_derive_internals 0.30.0: MIT OR Apache-2.0
- serde_json 1.0.154: MIT OR Apache-2.0
- serde_repr 0.1.21: MIT OR Apache-2.0
- serde_spanned 0.6.9: MIT OR Apache-2.0
- serde_spanned 1.1.2: MIT OR Apache-2.0
- serde_with 3.24.0: MIT OR Apache-2.0
- serde_with_macros 3.24.0: MIT OR Apache-2.0
- serial2 0.2.39: BSD-2-Clause OR Apache-2.0
- serialize-to-javascript 0.1.2: MIT OR Apache-2.0
- serialize-to-javascript-impl 0.1.2: MIT OR Apache-2.0
- servo_arc 0.4.3: MIT OR Apache-2.0
- sha1 0.11.0: MIT OR Apache-2.0
- sha2 0.10.9: MIT OR Apache-2.0
- sha2 0.11.0: MIT OR Apache-2.0
- shapefile 0.9.0: MIT
- shlex 2.0.1: MIT OR Apache-2.0
- sif-itree 0.4.1: MIT OR Apache-2.0
- signal-hook-registry 1.4.8: MIT OR Apache-2.0
- simd-adler32 0.3.10: MIT
- simd_cesu8 1.2.0: Apache-2.0 OR MIT
- simdutf8 0.1.5: MIT OR Apache-2.0
- siphasher 1.0.4: MIT OR Apache-2.0
- slab 0.4.12: MIT
- slotmap 1.1.1: Zlib
- smallvec 1.16.3: MIT OR Apache-2.0
- snap 1.1.2: BSD-3-Clause
- socket2 0.6.5: MIT OR Apache-2.0
- softbuffer 0.4.8: MIT OR Apache-2.0
- soup3 0.5.0: MIT
- soup3-sys 0.5.0: MIT
- spade 2.15.1: MIT OR Apache-2.0
- spirv 0.4.0+sdk-1.4.341.0: Apache-2.0
- stable_deref_trait 1.2.1: MIT OR Apache-2.0
- static_assertions 1.1.0: MIT OR Apache-2.0
- strict-num 0.1.1: MIT
- string_cache 0.9.0: MIT OR Apache-2.0
- string_cache_codegen 0.6.1: MIT OR Apache-2.0
- stringprep 0.1.5: MIT/Apache-2.0
- strsim 0.11.1: MIT
- subtle 2.6.1: BSD-3-Clause
- swift-rs 1.0.9: MIT OR Apache-2.0
- syn 1.0.109: MIT OR Apache-2.0
- syn 2.0.119: MIT OR Apache-2.0
- syn 3.0.6: MIT OR Apache-2.0
- sync_wrapper 1.0.2: Apache-2.0
- synstructure 0.13.2: MIT
- synstructure 0.14.0: MIT
- system-deps 6.2.2: MIT OR Apache-2.0
- tao 0.37.1: Apache-2.0
- tao-macros 0.1.4: MIT OR Apache-2.0
- tar 0.4.47: MIT OR Apache-2.0
- target-lexicon 0.12.16: Apache-2.0 WITH LLVM-exception
- target-lexicon 0.13.5: Apache-2.0 WITH LLVM-exception
- tauri 2.12.3: Apache-2.0 OR MIT
- tauri-build 2.7.2: Apache-2.0 OR MIT
- tauri-codegen 2.7.2: Apache-2.0 OR MIT
- tauri-macros 2.7.2: Apache-2.0 OR MIT
- tauri-plugin 2.7.1: Apache-2.0 OR MIT
- tauri-plugin-clipboard-manager 2.4.2: Apache-2.0 OR MIT
- tauri-plugin-dialog 2.8.2: Apache-2.0 OR MIT
- tauri-plugin-fs 2.7.0: Apache-2.0 OR MIT
- tauri-plugin-opener 2.7.1: Apache-2.0 OR MIT
- tauri-plugin-updater 2.14.1: Apache-2.0 OR MIT
- tauri-runtime 2.12.1: Apache-2.0 OR MIT
- tauri-runtime-wry 2.12.1: Apache-2.0 OR MIT
- tauri-utils 2.10.1: Apache-2.0 OR MIT
- tauri-winres 0.3.6: MIT
- tempfile 3.27.0: MIT OR Apache-2.0
- tendril 0.5.1: MIT OR Apache-2.0
- termcolor 1.4.1: Unlicense OR MIT
- text-size 1.1.1: MIT OR Apache-2.0
- thiserror 1.0.69: MIT OR Apache-2.0
- thiserror 2.0.21: MIT OR Apache-2.0
- thiserror-impl 1.0.69: MIT OR Apache-2.0
- thiserror-impl 2.0.21: MIT OR Apache-2.0
- tiff 0.11.3: MIT
- time 0.3.55: MIT OR Apache-2.0
- time-core 0.1.9: MIT OR Apache-2.0
- time-macros 0.2.32: MIT OR Apache-2.0
- tiny-keccak 2.0.2: CC0-1.0
- tiny-skia 0.12.0: BSD-3-Clause
- tiny-skia-path 0.12.0: BSD-3-Clause
- tinystr 0.8.4: Unicode-3.0
- tinyvec 1.13.3: Zlib OR Apache-2.0 OR MIT
- tokio 1.53.2: MIT
- tokio-rustls 0.26.6: MIT OR Apache-2.0
- tokio-util 0.7.20: MIT
- toml 0.8.23: MIT OR Apache-2.0
- toml 1.1.8+spec-1.1.0: MIT OR Apache-2.0
- toml_datetime 0.6.11: MIT OR Apache-2.0
- toml_datetime 1.1.2+spec-1.1.0: MIT OR Apache-2.0
- toml_edit 0.19.15: MIT OR Apache-2.0
- toml_edit 0.20.7: MIT OR Apache-2.0
- toml_edit 0.22.27: MIT OR Apache-2.0
- toml_edit 0.25.17+spec-1.1.0: MIT OR Apache-2.0
- toml_parser 1.1.5+spec-1.1.0: MIT OR Apache-2.0
- toml_write 0.1.2: MIT OR Apache-2.0
- toml_writer 1.1.3+spec-1.1.0: MIT OR Apache-2.0
- tower 0.5.3: MIT
- tower-http 0.6.11: MIT
- tower-layer 0.3.3: MIT
- tower-service 0.3.3: MIT
- tracing 0.1.44: MIT
- tracing-attributes 0.1.31: MIT
- tracing-core 0.1.36: MIT
- tray-icon 0.25.1: MIT OR Apache-2.0
- tree_magic_mini 3.2.2: MIT
- try-lock 0.2.5: MIT
- ttf-parser 0.25.1: MIT OR Apache-2.0
- tungstenite 0.30.0: MIT OR Apache-2.0
- twox-hash 2.1.5: MIT
- type1-encoding-parser 0.1.1: MIT
- typed-path 0.12.3: MIT OR Apache-2.0
- typeid 1.0.3: MIT OR Apache-2.0
- typenum 1.20.1: MIT OR Apache-2.0
- uds_windows 1.2.1: MIT
- unicode-bidi 0.3.18: MIT OR Apache-2.0
- unicode-ident 1.0.26: (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-normalization 0.1.26: (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-properties 0.1.4: MIT/Apache-2.0
- unicode-segmentation 1.13.3: MIT OR Apache-2.0
- unicode-width 0.2.2: MIT OR Apache-2.0
- universal-hash 0.6.1: MIT OR Apache-2.0
- untrusted 0.9.0: ISC
- ureq 3.4.2: MIT OR Apache-2.0
- ureq-proto 0.6.4: MIT OR Apache-2.0
- url 2.5.8: MIT OR Apache-2.0
- urlpattern 0.6.0: MIT
- utf8-zero 0.8.1: MIT OR Apache-2.0
- utf8_iter 1.0.4: Apache-2.0 OR MIT
- uuid 1.28.0: Apache-2.0 OR MIT
- version-compare 0.2.1: MIT
- version_check 0.9.5: MIT/Apache-2.0
- vswhom 0.1.0: MIT
- vswhom-sys 0.1.3: MIT
- walkdir 2.5.0: Unlicense/MIT
- want 0.3.2: MIT
- wasi 0.11.1+wasi-snapshot-preview1: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wasip2 1.0.4+wasi-0.2.12: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wasm-bindgen 0.2.129: MIT OR Apache-2.0
- wasm-bindgen-futures 0.4.79: MIT OR Apache-2.0
- wasm-bindgen-macro 0.2.129: MIT OR Apache-2.0
- wasm-bindgen-macro-support 0.2.129: MIT OR Apache-2.0
- wasm-bindgen-shared 0.2.129: MIT OR Apache-2.0
- wasm-streams 0.5.0: MIT OR Apache-2.0
- wasmtime-internal-core 50.0.0: Apache-2.0 WITH LLVM-exception
- wasmtime-internal-jit-icache-coherence 50.0.0: Apache-2.0 WITH LLVM-exception
- wayland-backend 0.3.17: MIT
- wayland-client 0.31.15: MIT
- wayland-protocols 0.32.13: MIT
- wayland-protocols-wlr 0.3.12: MIT
- wayland-scanner 0.31.11: MIT
- wayland-sys 0.31.11: MIT
- web-sys 0.3.106: MIT OR Apache-2.0
- web-time 1.1.0: MIT OR Apache-2.0
- web_atoms 0.2.6: MIT OR Apache-2.0
- webkit2gtk 2.0.2: MIT
- webkit2gtk-sys 2.0.2: MIT
- webpki-root-certs 1.0.12: CDLA-Permissive-2.0
- webpki-roots 1.0.9: CDLA-Permissive-2.0
- webview2-com 0.39.1: MIT
- webview2-com-macros 0.8.1: MIT
- webview2-com-sys 0.39.1: MIT
- weezl 0.1.12: MIT OR Apache-2.0
- wgpu 30.0.1: MIT OR Apache-2.0
- wgpu-core 30.0.1: MIT OR Apache-2.0
- wgpu-core-deps-apple 30.0.1: MIT OR Apache-2.0
- wgpu-core-deps-emscripten 30.0.1: MIT OR Apache-2.0
- wgpu-core-deps-windows-linux-android 30.0.1: MIT OR Apache-2.0
- wgpu-hal 30.0.1: MIT OR Apache-2.0
- wgpu-naga-bridge 30.0.1: MIT OR Apache-2.0
- wgpu-types 30.0.1: MIT OR Apache-2.0
- wide 0.7.33: Zlib OR Apache-2.0 OR MIT
- winapi 0.3.9: MIT/Apache-2.0
- winapi-i686-pc-windows-gnu 0.4.0: MIT/Apache-2.0
- winapi-util 0.1.11: Unlicense OR MIT
- winapi-x86_64-pc-windows-gnu 0.4.0: MIT/Apache-2.0
- window-vibrancy 0.8.1: Apache-2.0 OR MIT
- windows 0.62.2: MIT OR Apache-2.0
- windows-collections 0.3.2: MIT OR Apache-2.0
- windows-core 0.62.2: MIT OR Apache-2.0
- windows-future 0.3.2: MIT OR Apache-2.0
- windows-implement 0.60.2: MIT OR Apache-2.0
- windows-interface 0.59.3: MIT OR Apache-2.0
- windows-link 0.2.1: MIT OR Apache-2.0
- windows-native-keyring-store 1.1.0: MIT OR Apache-2.0
- windows-numerics 0.3.1: MIT OR Apache-2.0
- windows-result 0.4.1: MIT OR Apache-2.0
- windows-strings 0.5.1: MIT OR Apache-2.0
- windows-sys 0.45.0: MIT OR Apache-2.0
- windows-sys 0.52.0: MIT OR Apache-2.0
- windows-sys 0.60.2: MIT OR Apache-2.0
- windows-sys 0.61.2: MIT OR Apache-2.0
- windows-targets 0.42.2: MIT OR Apache-2.0
- windows-targets 0.52.6: MIT OR Apache-2.0
- windows-targets 0.53.5: MIT OR Apache-2.0
- windows-threading 0.2.1: MIT OR Apache-2.0
- windows-version 0.1.7: MIT OR Apache-2.0
- windows_aarch64_gnullvm 0.42.2: MIT OR Apache-2.0
- windows_aarch64_gnullvm 0.52.6: MIT OR Apache-2.0
- windows_aarch64_gnullvm 0.53.1: MIT OR Apache-2.0
- windows_aarch64_msvc 0.42.2: MIT OR Apache-2.0
- windows_aarch64_msvc 0.52.6: MIT OR Apache-2.0
- windows_aarch64_msvc 0.53.1: MIT OR Apache-2.0
- windows_i686_gnu 0.42.2: MIT OR Apache-2.0
- windows_i686_gnu 0.52.6: MIT OR Apache-2.0
- windows_i686_gnu 0.53.1: MIT OR Apache-2.0
- windows_i686_gnullvm 0.52.6: MIT OR Apache-2.0
- windows_i686_gnullvm 0.53.1: MIT OR Apache-2.0
- windows_i686_msvc 0.42.2: MIT OR Apache-2.0
- windows_i686_msvc 0.52.6: MIT OR Apache-2.0
- windows_i686_msvc 0.53.1: MIT OR Apache-2.0
- windows_x86_64_gnu 0.42.2: MIT OR Apache-2.0
- windows_x86_64_gnu 0.52.6: MIT OR Apache-2.0
- windows_x86_64_gnu 0.53.1: MIT OR Apache-2.0
- windows_x86_64_gnullvm 0.42.2: MIT OR Apache-2.0
- windows_x86_64_gnullvm 0.52.6: MIT OR Apache-2.0
- windows_x86_64_gnullvm 0.53.1: MIT OR Apache-2.0
- windows_x86_64_msvc 0.42.2: MIT OR Apache-2.0
- windows_x86_64_msvc 0.52.6: MIT OR Apache-2.0
- windows_x86_64_msvc 0.53.1: MIT OR Apache-2.0
- winnow 0.5.40: MIT
- winnow 0.7.15: MIT
- winnow 1.0.4: MIT
- winreg 0.56.0: MIT
- wit-bindgen 0.57.1: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wl-clipboard-rs 0.9.4: MIT OR Apache-2.0
- writeable 0.6.4: Unicode-3.0
- wry 0.57.0: Apache-2.0 OR MIT
- x11 2.21.0: MIT
- x11-dl 2.21.0: MIT
- x11rb 0.13.2: MIT OR Apache-2.0
- x11rb-protocol 0.13.2: MIT OR Apache-2.0
- x509-parser 0.18.1: MIT OR Apache-2.0
- xattr 1.6.1: MIT OR Apache-2.0
- xml-rs 0.8.29: MIT
- yasna 0.6.0: MIT OR Apache-2.0
- yoke 0.8.3: Unicode-3.0
- yoke-derive 0.8.4: Unicode-3.0
- zbus 5.19.0: MIT
- zbus-secret-service-keyring-store 1.0.1: MIT OR Apache-2.0
- zbus_macros 5.19.0: MIT
- zbus_names 4.3.4: MIT
- zcheapstr 1.1.0: MIT
- zerocopy 0.8.62: BSD-2-Clause OR Apache-2.0 OR MIT
- zerocopy-derive 0.8.62: BSD-2-Clause OR Apache-2.0 OR MIT
- zerofrom 0.1.8: Unicode-3.0
- zerofrom-derive 0.1.8: Unicode-3.0
- zeroize 1.9.1: Apache-2.0 OR MIT
- zerotrie 0.2.5: Unicode-3.0
- zerovec 0.11.8: Unicode-3.0
- zerovec-derive 0.11.6: Unicode-3.0
- zip 9.0.5: MIT
- zlib-rs 0.6.8: Zlib
- zmij 1.0.23: MIT
- zopfli 0.8.4: Apache-2.0
- zune-core 0.5.3: MIT OR Apache-2.0 OR Zlib
- zune-jpeg 0.5.15: MIT OR Apache-2.0 OR Zlib
- zvariant 5.15.0: MIT
- zvariant_derive 5.15.0: MIT
- zvariant_utils 4.2.0: MIT

#### npm packages (34)

- @codemirror/autocomplete 6.20.3: MIT
- @codemirror/commands 6.11.1: MIT
- @codemirror/language 6.13.1: MIT
- @codemirror/legacy-modes 6.5.4: MIT
- @codemirror/lint 6.9.7: MIT
- @codemirror/lsp-client 6.3.0: MIT
- @codemirror/merge 6.12.2: MIT
- @codemirror/search 6.7.2: MIT
- @codemirror/state 6.7.6: MIT
- @codemirror/streamparser 6.0.0: MIT
- @codemirror/view 6.43.14: MIT
- @fontsource/ibm-plex-mono 5.3.0: OFL-1.1
- @fontsource/ibm-plex-sans 5.3.0: OFL-1.1
- @lezer/common 1.5.3: MIT
- @lezer/highlight 1.2.5: MIT
- @lezer/lr 1.4.11: MIT
- @marijn/find-cluster-break 1.0.4: MIT
- @preact/signals 2.11.3: MIT
- @preact/signals-core 1.14.4: MIT
- @tauri-apps/api 2.12.3: Apache-2.0 OR MIT
- @tauri-apps/plugin-dialog 2.8.2: MIT OR Apache-2.0
- @tauri-apps/plugin-opener 2.7.1: MIT OR Apache-2.0
- commander 8.3.0: MIT
- crelt 1.0.7: MIT
- katex 0.16.22: MIT
- marked 15.0.12: MIT
- marked 18.1.0: MIT
- preact 11.0.1: MIT
- style-mod 4.1.4: MIT
- three 0.187.0: MIT
- vscode-jsonrpc 9.0.3: MIT
- vscode-languageserver-protocol 3.18.4: MIT
- vscode-languageserver-types 3.18.4: MIT
- w3c-keyname 2.2.8: MIT
