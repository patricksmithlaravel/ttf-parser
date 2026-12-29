# Fuzzing

`tests/mutation.rs` in the root of the repository runs the same code on randomly damaged fonts. It
is a part of `cargo test`, needs no additional tools and can run for as long as you want. But it
knows nothing about the code coverage, which is what a fuzzer is for.

The targets use [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz), which requires a nightly
toolchain. Run it from the root of the repository:

```sh
mkdir -p fuzz/corpus/outline
cp tests/fonts/*.{ttf,otb} fuzz/corpus/outline
cargo +nightly fuzz run outline -- -timeout=10 -max_len=200000
```

| Target       | What it covers                                                          |
|--------------|-------------------------------------------------------------------------|
| `face`       | parsing, metrics, names, `cmap`, bitmaps, SVG and small tables          |
| `outline`    | `glyf`, `CFF` and `CFF2` outlines                                       |
| `color`      | `COLR` and `CPAL`, including variable color glyphs                      |
| `layout`     | `GDEF`, `GSUB`, `GPOS`, `MATH` and feature variations                   |
| `aat`        | `kern`, `kerx`, `morx`, `ankr`, `feat` and `trak`                       |
| `variations` | metrics and outlines at different locations of a variable font          |
| `capi`       | every function of the C API                                             |

All glyphs of a font are tested when it has at most 300 of them, and a sample of them otherwise.

Everything except the calls to `fuzz_target!` is in the `targets` crate, which doesn't depend on
libFuzzer. Therefore the CI checks and runs it with a stable toolchain:

```sh
cd targets
cargo test
```
