//! Regression tests for defects in the handling of malformed fonts.
//!
//! Every test here failed (panicked, returned a wrong value or ran for an unreasonable time)
//! before the fix it belongs to.

use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use ttf_parser::{GlyphId, LazyArray16, LazyArray32};

fn be16(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

fn be32(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v).unwrap()
}

/// Runs `f` and asserts that it finishes in a time that no linear algorithm would need for
/// the tiny inputs used here, even in a debug build on a slow machine.
fn bounded<T>(f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let v = f();
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(5), "took {elapsed:?}");
    v
}

#[test]
fn lazy_array_iterators_stay_finished() {
    let data = vec![0u8; 65535];

    let mut iter = LazyArray16::<u8>::new(&data).into_iter();
    assert_eq!(iter.by_ref().take(65535).count(), 65535);
    // The index used to overflow here and the iterator started over.
    for _ in 0..3 {
        assert_eq!(iter.next(), None);
    }

    let mut iter = LazyArray32::<u8>::new(&data[..2]).into_iter();
    assert_eq!(iter.by_ref().take(2).count(), 2);
    for _ in 0..3 {
        assert_eq!(iter.next(), None);
    }
    assert_eq!(iter.count(), 0);
}
