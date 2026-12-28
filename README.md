## ttf-parser

[![Build Status](https://github.com/patricksmithlaravel/ttf-parser/actions/workflows/main.yml/badge.svg)](https://github.com/patricksmithlaravel/ttf-parser/actions/workflows/main.yml)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88+-orange.svg)](https://www.rust-lang.org)
![Unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-brightgreen.svg)

> **This is a maintained fork of [harfbuzz/ttf-parser](https://github.com/harfbuzz/ttf-parser),
> which is not maintained anymore. Bug fixes only — no new features.**
>
> Correctness, panics, excessive use of resources and security issues are in scope. New table
> support, new API surface and performance work are not.
>
> **For new projects, we recommend [fontations](https://github.com/googlefonts/fontations)**
> (`read-fonts` and `skrifa`), which is actively developed by Google Fonts, has broader table
> support, and is the direction the Rust font ecosystem is moving.

A high-level, safe, zero-allocation font parser for
[TrueType](https://docs.microsoft.com/en-us/typography/truetype/),
[OpenType](https://docs.microsoft.com/en-us/typography/opentype/spec/), and
[AAT](https://developer.apple.com/fonts/TrueType-Reference-Manual/RM06/Chap6AATIntro.html).

Can be used as a Rust or C library.

### Using this fork

The fork is not published to crates.io. Its version stays in the 0.25 line, so that it can replace
`ttf-parser` in the whole dependency tree, including crates like `fontdb` and `owned_ttf_parser`,
which depend on `ttf-parser = "0.25"`. Add this to the `Cargo.toml` of your workspace:

```toml
[patch.crates-io]
ttf-parser = { git = "https://github.com/patricksmithlaravel/ttf-parser", rev = "<commit hash>" }
```

and run `cargo update -p ttf-parser`. Use a full commit hash and not a branch.
`cargo tree -i ttf-parser` shows where the crate comes from.

- Requires Rust 1.88 (MSRV) and uses edition 2024.
- [CHANGELOG.md](./CHANGELOG.md) lists all differences from 0.25.1, some of which are breaking.
  `fontdb` 0.23, `owned_ttf_parser` 0.25 and `ab_glyph` 0.2 build with it unchanged.
- `ttf-parser` is marked as unmaintained in the RustSec advisory database (RUSTSEC-2026-0192).
  An advisory is about the name of a crate on crates.io, so `cargo audit` and `cargo deny` can
  still report it with this fork. Whether to ignore the advisory is up to you.
- To build the documentation, run `cargo doc --open`.

### Features

- A high-level API for most common properties, hiding all parsing and data resolving logic.
- A low-level, but safe API to access TrueType tables data.
- Highly configurable. You can disable most of the features, reducing binary size.
  You can also parse TrueType tables separately, without loading the whole font/face.
- Zero heap allocations.
- Zero unsafe.
- Zero dependencies.
- `no_std`/WASM compatible.
- A basic [C API](./c-api).
- Fast.
- Stateless. All parsing methods are immutable.
- Simple and maintainable code (no magic numbers).

### Safety

- The library must not panic. Any panic considered as a critical bug and should be reported,
  see [SECURITY.md](./SECURITY.md).
- The library forbids unsafe code.
- No heap allocations, so crash due to OOM is not possible.
- All recursive methods have a depth limit, and the ones whose input forms a graph
  (composite glyphs, the COLRv1 paint graph, CFF subroutines) additionally bound the
  *total* work per call. A depth limit alone does not: with fan-out `b` and depth `d`,
  a small font can force `b^d` visits without ever exceeding the depth. When a limit is hit,
  the method fails as if the glyph was malformed. No real font we know of comes close.
- Stack usage is bounded. The worst cases, measured on aarch64 in release and debug builds:
  - 95KiB and 121KiB for a variable composite glyph, which nests up to 32 frames,
    each of which holds a buffer for variation tuples.
  - 44KiB and 91KiB for a COLRv1 paint graph with 64 levels.
  - 14KiB and 58KiB for a non-variable composite glyph.

  Tests make sure that all of them fit into a 256KiB stack in a debug build. Your implementations
  of `OutlineBuilder` and `Painter` are called at the deepest level and come on top of that.
- Most of arithmetic operations are checked.
- Most of numeric casts are checked.

### License

Licensed under either of

- Apache License, Version 2.0
  ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license
  ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

See [CONTRIBUTING.md](./CONTRIBUTING.md) for how to build and test the library, the C API
and the benchmarks, the lint and formatting workflow, and what is expected of a change to a
parser of untrusted input.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
