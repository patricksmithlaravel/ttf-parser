//! Regression tests for defects in the handling of malformed fonts.
//!
//! Every test here failed (panicked, returned a wrong value or ran for an unreasonable time)
//! before the fix it belongs to.

use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use ttf_parser::{
    Face, GlyphId, LazyArray16, LazyArray32, NormalizedCoordinate, Tag, fonts_in_collection,
};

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

/// Assembles an SFNT from tables.
fn sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut tables: Vec<_> = tables.iter().collect();
    tables.sort_by_key(|t| *t.0);

    let mut font = Vec::new();
    font.extend(be32(0x00010000));
    font.extend(be16(tables.len() as u16));
    font.extend([0; 6]); // searchRange, entrySelector, rangeShift

    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in tables {
        font.extend(&tag[..]);
        font.extend(be32(0)); // checksum
        font.extend(be32(offset as u32));
        font.extend(be32(data.len() as u32));
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
        offset += data.len().next_multiple_of(4);
    }
    font.extend(body);
    font
}

fn head(units_per_em: u16) -> Vec<u8> {
    let mut t = vec![0; 54];
    t[18..20].copy_from_slice(&be16(units_per_em));
    t[50..52].copy_from_slice(&be16(1)); // long loca
    t
}

/// `hhea` and `vhea` share the layout.
fn hhea(ascender: i16, descender: i16) -> Vec<u8> {
    let mut t = vec![0; 36];
    t[0..4].copy_from_slice(&be32(0x00010000));
    t[4..6].copy_from_slice(&ascender.to_be_bytes());
    t[6..8].copy_from_slice(&descender.to_be_bytes());
    t[34..36].copy_from_slice(&be16(1));
    t
}

fn maxp(number_of_glyphs: u16) -> Vec<u8> {
    let mut t = be32(0x00005000).to_vec();
    t.extend(be16(number_of_glyphs));
    t
}

#[test]
fn state_table_without_classes_is_rejected() {
    let kern = |number_of_classes: u16| {
        let mut d = Vec::new();
        d.extend(be32(0x00010000)); // AAT version
        d.extend(be32(1)); // number of subtables
        d.extend(be32(8 + 12)); // length
        d.extend([0, 1]); // coverage, format 1
        d.extend(be16(0)); // tuple index
        d.extend(be16(number_of_classes));
        d.extend(be16(8)); // class table offset
        d.extend(be16(8)); // state array offset
        d.extend(be16(8)); // entry table offset
        d.extend(be32(0)); // class table: first glyph, number of glyphs
        d
    };

    // `StateTable::new_state` divided by zero.
    let data = kern(0);
    let table = ttf_parser::kern::Table::parse(&data).unwrap();
    assert!(table.subtables.into_iter().next().is_none());

    let data = kern(4);
    let table = ttf_parser::kern::Table::parse(&data).unwrap();
    let subtable = table.subtables.into_iter().next().unwrap();
    match subtable.format {
        ttf_parser::kern::Format::Format1(state_table) => {
            assert_eq!(state_table.new_state(16), 2);
        }
        _ => panic!("expected a state table"),
    }
}
