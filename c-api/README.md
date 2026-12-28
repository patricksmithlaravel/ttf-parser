C bindings to the Rust's `ttf-parser` library.

Provides access only to most common methods.

## Build

```sh
cargo build --release
```

This will produce a dynamic library that can be located at `target/release`.
Be sure to strip it.

## Run tests

```sh
cargo build
gcc test.c -g -o test -L./target/debug/ -lttfparser
env LD_LIBRARY_PATH=./target/debug/ ./test
```

## Using cargo-c

This crate can be built and installed using [cargo-c](https://crates.io/crates/cargo-c).

### Build and test

To build and used it uninstalled

```sh
cargo cbuild -v --library-type staticlib
export PKG_CONFIG_PATH=<the path cbuild shows at the end>
gcc test.c -g -o test `pkg-config --libs --cflags ttfparser`
./test
```

### Install

To install it system-wide

```sh
cargo cinstall --destdir /tmp/ttf-parser
sudo cp -a /tmp/ttf-parser/* /
```

## Safety

- The library doesn't use `unsafe` (except the bindings itself).
- All data access is bound checked.
- No heap allocations, so crash due to OOM is not possible.
- 200KiB of stack is enough, including a debug build.
  See [the main README](../README.md#safety) for measured values.
- All methods are thread-safe, with a single exception: `ttfp_set_variation` modifies the face,
  so no other thread may be using the same face at that time.
- All recursive methods have a depth limit and the total work per call is bounded.
- Most of arithmetic operations are checked.
- Most of numeric casts are checked.
- Rust panics do not cross the FFI boundary. Every function that does any work catches them and
  returns the same value as for a font without the requested data. This requires a build with
  `panic = "unwind"`, which is the default one. A panic is still a bug, please report it.
- NULL is accepted as a face, as font data and as any output pointer, and is never dereferenced.

What the caller is responsible for:

- The memory for a face has to be aligned for the largest scalar type. `malloc` does this.
  `ttfp_face_init` fails if the memory isn't aligned as required.
- The font data must outlive the face and must not be modified.
- `ttfp_get_variation_coordinates` returns an array of `ttfp_get_variation_coordinates_count`
  elements. Which can be less than `ttfp_get_variation_axes_count`.
- The outline builder functions must return normally: no C++ exceptions and no `longjmp`.

## Header generation

The `ttfparser.h` is generated via [cbindgen](https://github.com/eqrion/cbindgen)
and then manually edited a bit.
