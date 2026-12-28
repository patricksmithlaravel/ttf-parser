//! Regression tests for defects in the handling of malformed fonts.
//!
//! Every test here failed (panicked, returned a wrong value or ran for an unreasonable time)
//! before the fix it belongs to.

use std::num::NonZeroU16;
use std::time::{Duration, Instant};

use ttf_parser::colr::{ClipBox, CompositeMode, Paint, Painter};
use ttf_parser::gpos::{Device, PairAdjustment, PositioningSubtable, SingleAdjustment};
use ttf_parser::opentype_layout::LookupSubtable;
use ttf_parser::{
    CFFError, Face, GlyphId, LazyArray16, LazyArray32, NormalizedCoordinate, OutlineBuilder,
    RgbaColor, Tag, Transform, fonts_in_collection,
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
    assert!(elapsed < Duration::from_secs(20), "took {elapsed:?}");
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

#[test]
fn kerx_format6_class_sum_does_not_overflow() {
    let mut d = Vec::new();
    d.extend([0, 2, 0, 0]); // version, padding
    d.extend(be32(1)); // number of subtables
    d.extend(be32(12 + 42 + 0x10001 * 2)); // subtable length
    d.extend([0, 0, 0, 6]); // coverage, unused, format
    d.extend(be32(0)); // tuple count
    // Offsets below are from the subtable start, which is 12 bytes earlier.
    d.extend(be32(0)); // flags: short values
    d.extend(be16(1)); // rows
    d.extend(be16(1)); // columns
    d.extend(be32(12 + 24)); // row index table
    d.extend(be32(12 + 32)); // column index table
    d.extend(be32(12 + 42)); // kerning array
    d.extend(be32(12 + 40)); // kerning vector
    d.extend([0, 8, 0, 0, 0, 1, 0xFF, 0xFF]); // lookup format 8: glyph 0 -> 0xFFFF
    d.extend([0, 8, 0, 0, 0, 1, 0x00, 0x01]); // lookup format 8: glyph 0 -> 1
    d.extend((-50i16).to_be_bytes()); // kerning vector, value at offset 0
    // Entry 0xFFFF + 1 is the one that holds the offset 0. Entry 0, which is where the wrapped
    // sum pointed to, holds an invalid offset.
    d.extend([0xFF; 0x10000 * 2]);
    d.extend(be16(0));

    let table = ttf_parser::kerx::Table::parse(nz(1), &d).unwrap();
    let subtable = table.subtables.into_iter().next().unwrap();
    assert_eq!(subtable.glyphs_kerning(GlyphId(0), GlyphId(0)), Some(-50));
}

#[test]
fn face_height_saturates() {
    let height = |ascender, descender| {
        let font = sfnt(&[
            (b"head", head(1000)),
            (b"hhea", hhea(ascender, descender)),
            (b"vhea", hhea(ascender, descender)),
            (b"maxp", maxp(1)),
        ]);
        let face = Face::parse(&font, 0).unwrap();
        (face.height(), face.vertical_height())
    };

    assert_eq!(height(800, -200), (1000, Some(1000)));
    assert_eq!(height(i16::MAX, -1), (i16::MAX, Some(i16::MAX)));
    assert_eq!(height(i16::MIN, 1), (i16::MIN, Some(i16::MIN)));
}

#[test]
fn fonts_in_collection_is_bounded_by_the_data() {
    let collection = |count: u32, offsets: usize| {
        let mut d = b"ttcf\x00\x01\x00\x00".to_vec();
        d.extend(be32(count));
        d.extend(vec![0; offsets * 4]);
        d
    };

    // `for i in 0..n` is what callers do with this number.
    assert_eq!(fonts_in_collection(&collection(u32::MAX, 0)), None);
    assert_eq!(fonts_in_collection(&collection(3, 2)), None);
    assert_eq!(fonts_in_collection(&collection(2, 2)), Some(2));
    assert_eq!(fonts_in_collection(&collection(0, 0)), Some(0));
}

#[test]
fn non_finite_variation_values_select_the_default() {
    for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(NormalizedCoordinate::from(v).get(), 0);
    }
    assert_eq!(NormalizedCoordinate::from(f32::MAX).get(), 16384);

    let mut fvar = Vec::new();
    fvar.extend(be32(0x00010000));
    fvar.extend(be16(16)); // axes offset
    fvar.extend(be16(2)); // reserved
    fvar.extend(be16(1)); // number of axes
    fvar.extend(be16(20)); // axis size
    fvar.extend(be32(0)); // number of instances, instance size
    fvar.extend(b"wght");
    fvar.extend(be32(100 << 16)); // min
    fvar.extend(be32(400 << 16)); // default
    fvar.extend(be32(900 << 16)); // max
    fvar.extend(be32(0)); // flags, name ID
    let font = sfnt(&[
        (b"head", head(1000)),
        (b"hhea", hhea(0, 0)),
        (b"maxp", maxp(1)),
        (b"fvar", fvar),
    ]);

    let mut face = Face::parse(&font, 0).unwrap();
    let wght = Tag::from_bytes(b"wght");
    for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(face.set_variation(wght, 900.0), Some(()));
        assert_eq!(face.variation_coordinates()[0].get(), 16384);
        assert_eq!(face.set_variation(wght, v), Some(()));
        assert_eq!(face.variation_coordinates()[0].get(), 0);
    }
}

#[test]
fn cmap_format4_maps_glyph_ids_above_i16() {
    let subtable = |glyph: u16, delta: u16| {
        let mut d = Vec::new();
        for v in [4, 34, 0, 4, 4, 1, 0] {
            d.extend(be16(v)); // format, length, language, 2 segments
        }
        d.extend([0xE1, 0x23, 0xFF, 0xFF]); // end codes
        d.extend(be16(0)); // reserved
        d.extend([0xE1, 0x23, 0xFF, 0xFF]); // start codes
        d.extend(be16(delta));
        d.extend(be16(1));
        d.extend(be16(4)); // the glyph is stored right after the range offsets
        d.extend(be16(0));
        d.extend(be16(glyph));
        d
    };

    let glyph_index = |glyph, delta| {
        let data = subtable(glyph, delta);
        ttf_parser::cmap::Subtable4::parse(&data)
            .unwrap()
            .glyph_index(0xE123)
    };

    assert_eq!(glyph_index(0x8001, 0), Some(GlyphId(0x8001)));
    assert_eq!(glyph_index(0x7FFF, 1), Some(GlyphId(0x8000)));
    assert_eq!(glyph_index(5, 0xFFFE), Some(GlyphId(3))); // delta is -2
    assert_eq!(glyph_index(0, 7), None); // a missing glyph
}

#[test]
fn cmap_codepoints_are_bounded() {
    use ttf_parser::cmap::{Subtable4, Subtable12, Subtable13};

    let groups = |format: u16, groups: &[(u32, u32)]| {
        let mut d = Vec::new();
        d.extend(be16(format));
        d.extend(be16(0)); // reserved
        d.extend(be32(0)); // length
        d.extend(be32(0)); // language
        d.extend(be32(groups.len() as u32));
        for &(start, end) in groups {
            d.extend(be32(start));
            d.extend(be32(end));
            d.extend(be32(1));
        }
        d
    };

    // Unclamped, this is more than 4 billion calls, and overlapping groups multiply it.
    let everything = vec![(0, u32::MAX); 50];
    bounded(|| {
        let mut n = 0u32;
        Subtable12::parse(&groups(12, &everything))
            .unwrap()
            .codepoints(|_| n += 1);
        assert_eq!(n, 0x110000);

        let mut n = 0u32;
        Subtable13::parse(&groups(13, &everything))
            .unwrap()
            .codepoints(|_| n += 1);
        assert_eq!(n, 0x110000);
    });

    // Reversed groups are empty and values that aren't code points are skipped.
    let mixed = [(5, 3), (0x10FFFE, 0x110005), (0x110000, u32::MAX), (65, 66)];
    let expected = [0x10FFFE, 0x10FFFF, 65, 66];
    let data = groups(12, &mixed);
    let subtable = Subtable12::parse(&data).unwrap();
    assert_eq!(subtable.codepoints_iter().collect::<Vec<_>>(), expected);
    let mut found = Vec::new();
    Subtable13::parse(&groups(13, &mixed))
        .unwrap()
        .codepoints(|c| found.push(c));
    assert_eq!(found, expected);

    // 2000 segments, each of which covers the whole range.
    const SEGMENTS: u16 = 2000;
    let mut d = Vec::new();
    for v in [4, 0, 0, SEGMENTS * 2, 0, 0, 0] {
        d.extend(be16(v));
    }
    d.extend([0xFF; SEGMENTS as usize * 2]); // end codes
    d.extend(be16(0)); // reserved
    d.extend([0; SEGMENTS as usize * 2 * 3]); // start codes, deltas, offsets
    bounded(|| {
        let mut n = 0u32;
        Subtable4::parse(&d).unwrap().codepoints(|_| n += 1);
        assert_eq!(n, 0x10000);
    });
}

/// Builds an `HVAR` table with one variation region, in which each axis has a peak at 1.0.
fn hvar(item_variation_data: &[u8], axis_count: u16) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend(be32(0x00010000)); // version
    d.extend(be32(20)); // variation store offset
    d.extend([0; 12]); // no mappings

    let region_list_len = 4 + 6 * u32::from(axis_count);
    d.extend(be16(1)); // format
    d.extend(be32(12)); // region list offset
    d.extend(be16(1)); // number of item variation data
    d.extend(be32(12 + region_list_len));
    d.extend(be16(axis_count));
    d.extend(be16(1)); // number of regions
    for _ in 0..axis_count {
        d.extend([0, 0, 0x40, 0, 0x40, 0]); // start, peak, end
    }
    d.extend(item_variation_data);
    d
}

#[test]
fn variation_region_index_does_not_wrap_around() {
    let advance_offset = |region_index: u16| {
        let mut item = Vec::new();
        item.extend(be16(1)); // number of items
        item.extend(be16(0)); // number of word deltas
        item.extend(be16(1)); // number of regions
        item.extend(be16(region_index));
        item.push(100); // delta
        let data = hvar(&item, 2);
        let coords = [NormalizedCoordinate::from(1.0f32); 2];
        ttf_parser::hvar::Table::parse(&data)
            .unwrap()
            .advance_offset(GlyphId(0), &coords)
    };

    assert_eq!(advance_offset(0), Some(100.0));
    assert_eq!(advance_offset(1), Some(0.0));
    // Multiplied by the number of axes, this is 0x10000.
    assert_eq!(advance_offset(0x8000), Some(0.0));
}

#[test]
fn variation_delta_set_length_does_not_overflow() {
    // The sum of both counts is 0x10000, so a wrapped row length is zero and the second glyph
    // would get the delta of the first one.
    const WORDS: u16 = 0x7FFF;
    const REGIONS: u16 = 0x8001;
    const ROW: usize = WORDS as usize * 2 + (REGIONS - WORDS) as usize;

    let mut item = Vec::new();
    item.extend(be16(2)); // number of items
    item.extend(be16(WORDS));
    item.extend(be16(REGIONS));
    item.extend(be16(0));
    // Only the first index refers to an existing region.
    item.extend(be16(1).repeat(usize::from(REGIONS) - 1));
    for delta in [100u16, 200] {
        item.extend(be16(delta));
        item.extend(vec![0; ROW - 2]);
    }

    let data = hvar(&item, 1);
    let table = ttf_parser::hvar::Table::parse(&data).unwrap();
    let coords = [NormalizedCoordinate::from(1.0f32)];
    assert_eq!(table.advance_offset(GlyphId(0), &coords), Some(100.0));
    assert_eq!(table.advance_offset(GlyphId(1), &coords), Some(200.0));
}

/// Parses a device table through a single adjustment subtable and calls `f` with it.
fn with_device<T>(device: &[u8], f: impl FnOnce(Option<Device>) -> T) -> T {
    let mut d = Vec::new();
    d.extend(be16(1)); // format
    d.extend(be16(8)); // coverage offset
    d.extend(be16(0x0010)); // value format: X placement device
    d.extend(be16(12)); // device offset
    d.extend([0, 1, 0, 0]); // coverage: format 1, no glyphs
    d.extend(device);
    match PositioningSubtable::parse(&d, 1).unwrap() {
        PositioningSubtable::Single(SingleAdjustment::Format1 { value, .. }) => {
            f(value.x_placement_device)
        }
        _ => panic!("unexpected subtable"),
    }
}

#[test]
fn gpos_device_reads_the_last_incomplete_word() {
    // Sizes 12..=14 with 2-bit deltas: 1, -2, -1.
    let device = [0, 12, 0, 14, 0, 1, 0b01_10_11_00, 0];
    with_device(&device, |device| match device {
        Some(Device::Hinting(d)) => {
            let delta = |ppem| d.x_delta(ppem, Some((ppem, ppem)));
            assert_eq!(delta(11), None);
            assert_eq!(delta(12), Some(1));
            assert_eq!(delta(13), Some(-2));
            assert_eq!(delta(14), Some(-1));
            assert_eq!(delta(15), None);
        }
        _ => panic!("expected a hinting device"),
    });
}

#[test]
fn gpos_device_size_range_does_not_overflow() {
    // The end is before the start.
    with_device(&[0, 5, 0, 3, 0, 1, 0, 0], |device| {
        assert!(device.is_none())
    });

    // The whole range has 65536 sizes, which is one more than fits into u16.
    for format in 1..=3 {
        let mut device = vec![0, 0, 0xFF, 0xFF, 0, format];
        device.extend(vec![0xFF; (0x10000 / 8) << format]);
        with_device(&device, |device| match device {
            Some(Device::Hinting(d)) => {
                assert_eq!(d.x_delta(0xFFFF, Some((0xFFFF, 0))), Some(-1))
            }
            _ => panic!("expected a hinting device"),
        });
    }
}

#[test]
fn gpos_pair_set_device_offsets_are_from_the_pair_set() {
    let mut d = Vec::new();
    d.extend(be16(1)); // format
    d.extend(be16(12)); // coverage offset
    d.extend(be16(0x0040)); // first value format: X advance device
    d.extend(be16(0x0010)); // second value format: X placement device
    d.extend(be16(1)); // number of pair sets
    d.extend(be16(18)); // pair set offset
    d.extend([0, 1, 0, 1, 0, 1]); // coverage: format 1, glyph 1
    // The pair set. Offsets 8 and 14 are from here.
    d.extend(be16(1)); // number of pairs
    d.extend(be16(2)); // second glyph
    d.extend(be16(8)); // first device
    d.extend(be16(14)); // second device
    d.extend([0, 3, 0, 4, 0x80, 0]); // variation device: indices 3 and 4
    d.extend([0, 5, 0, 6, 0x80, 0]); // variation device: indices 5 and 6

    let sets = match PositioningSubtable::parse(&d, 2).unwrap() {
        PositioningSubtable::Pair(PairAdjustment::Format1 { sets, .. }) => sets,
        _ => panic!("unexpected subtable"),
    };
    let (first, second) = sets.get(0).unwrap().get(GlyphId(2)).unwrap();
    let indices = |device| match device {
        Some(Device::Variation(d)) => (d.outer_index, d.inner_index),
        _ => panic!("expected a variation device"),
    };
    assert_eq!(indices(first.x_advance_device), (3, 4));
    assert_eq!(indices(second.x_placement_device), (5, 6));
}

/// Records an outline as SVG path-like commands.
#[derive(Default)]
struct Path(Vec<String>);

impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(format!("M {x} {y}"));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(format!("L {x} {y}"));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.push(format!("Q {x1} {y1} {x} {y}"));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.push(format!("C {x1} {y1} {x2} {y2} {x} {y}"));
    }

    fn close(&mut self) {
        self.0.push("Z".into());
    }
}

/// Builds a CFF INDEX.
fn cff_index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut d = be16(items.len() as u16).to_vec();
    if items.is_empty() {
        return d;
    }
    d.push(4); // offset size
    let mut offset = 1;
    d.extend(be32(offset));
    for item in items {
        offset += item.len() as u32;
        d.extend(be32(offset));
    }
    d.extend(items.concat());
    d
}

/// Encodes an integer DICT operand in five bytes.
fn dict_int(n: usize) -> Vec<u8> {
    let mut d = vec![29];
    d.extend(be32(n as u32));
    d
}

/// Encodes a FontMatrix operator with its operands.
fn dict_matrix(matrix: [&str; 6]) -> Vec<u8> {
    let mut d = Vec::new();
    for number in matrix {
        let mut nibbles: Vec<u8> = number
            .chars()
            .map(|c| if c == '.' { 0xA } else { c as u8 - b'0' })
            .collect();
        nibbles.push(0xF);
        if !nibbles.len().is_multiple_of(2) {
            nibbles.push(0xF);
        }
        d.push(30);
        d.extend(nibbles.chunks(2).map(|n| n[0] << 4 | n[1]));
    }
    d.extend([12, 7]);
    d
}

/// Outlines a glyph of a CFF font: `100 200 rmoveto 50 0 rlineto endchar`.
///
/// Produces a CID font when `font_dict_matrix` is set. The inner value is the matrix.
fn outline_cff(
    units_per_em: u16,
    top_dict_matrix: Option<[&str; 6]>,
    font_dict_matrix: Option<Option<[&str; 6]>>,
) -> Vec<String> {
    let char_strings = cff_index(&[vec![239, 247, 92, 21, 189, 139, 5, 14]]);
    let font_dicts = cff_index(&[font_dict_matrix
        .flatten()
        .map(dict_matrix)
        .unwrap_or_default()]);

    let build = |offsets: [usize; 4]| {
        let mut top_dict = Vec::new();
        if font_dict_matrix.is_some() {
            top_dict.extend([139, 139, 139, 12, 30]); // ROS
        }
        if let Some(matrix) = top_dict_matrix {
            top_dict.extend(dict_matrix(matrix));
        }
        top_dict.extend(dict_int(offsets[0]));
        top_dict.push(17); // CharStrings
        if font_dict_matrix.is_some() {
            top_dict.extend(dict_int(offsets[1]));
            top_dict.extend([12, 36]); // FDArray
            top_dict.extend(dict_int(offsets[2]));
            top_dict.extend([12, 37]); // FDSelect
            top_dict.extend(dict_int(offsets[3]));
            top_dict.push(15); // charset
        }

        let mut d = vec![1, 0, 4, 0]; // header
        d.extend(cff_index(&[])); // names
        d.extend(cff_index(&[top_dict]));
        d.extend(cff_index(&[])); // strings
        d.extend(cff_index(&[])); // global subroutines

        let mut offsets = [0; 4];
        let parts = [&char_strings, &font_dicts, &vec![0, 0], &vec![0]];
        for (offset, part) in offsets.iter_mut().zip(parts) {
            *offset = d.len();
            d.extend(part);
        }
        (d, offsets)
    };
    let (_, offsets) = build([0; 4]);
    let (cff, _) = build(offsets);

    let mut font = sfnt(&[
        (b"CFF ", cff),
        (b"head", head(units_per_em)),
        (b"hhea", hhea(0, 0)),
        (b"maxp", maxp(1)),
    ]);
    font[0..4].copy_from_slice(b"OTTO");
    let face = Face::parse(&font, 0).unwrap();
    let mut path = Path::default();
    face.outline_glyph(GlyphId(0), &mut path).unwrap();
    path.0
}

const EM_1000: [&str; 6] = ["0.001", "0", "0", "0.001", "0", "0"];
const IDENTITY: [&str; 6] = ["1", "0", "0", "1", "0", "0"];

#[test]
fn cff_font_matrix_is_an_affine_transform() {
    // The second element used to be multiplied by the already transformed X coordinate.
    let matrix = ["0.001", "0.0005", "0", "0.001", "0", "0"];
    let path = outline_cff(1000, Some(matrix), None);
    assert_eq!(path, ["M 100 250", "L 150 275", "Z"]);

    let matrix = ["0.0005", "0", "0", "0.0005", "0", "0"];
    let path = outline_cff(1000, Some(matrix), None);
    assert_eq!(path, ["M 50 100", "L 75 100", "Z"]);
}

#[test]
fn cff_outline_in_font_units_is_not_transformed() {
    let expected = ["M 100 200", "L 150 200", "Z"];

    // No matrix. `head` and `hmtx` define the units and the default matrix must be ignored.
    assert_eq!(outline_cff(1000, None, None), expected);
    assert_eq!(outline_cff(2048, None, None), expected);

    // Decimal approximations of 1/unitsPerEm.
    assert_eq!(outline_cff(1000, Some(EM_1000), None), expected);
    for approximation in ["0.000488281", "0.00048828", "0.00048828125"] {
        let matrix = [approximation, "0", "0", approximation, "0", "0"];
        assert_eq!(outline_cff(2048, Some(matrix), None), expected);
    }

    // Not invertible.
    assert_eq!(outline_cff(1000, Some(["0"; 6]), None), expected);
}

#[test]
fn cff_cid_font_dict_matrix() {
    let expected = ["M 100 200", "L 150 200", "Z"];

    // All of these are used by real fonts and mean the same.
    assert_eq!(outline_cff(1000, None, Some(None)), expected);
    assert_eq!(outline_cff(2048, None, Some(None)), expected);
    assert_eq!(outline_cff(1000, None, Some(Some(EM_1000))), expected);
    assert_eq!(outline_cff(1000, Some(EM_1000), Some(None)), expected);
    assert_eq!(
        outline_cff(1000, Some(EM_1000), Some(Some(IDENTITY))),
        expected
    );
    assert_eq!(
        outline_cff(1000, Some(IDENTITY), Some(Some(EM_1000))),
        expected
    );
    assert_eq!(
        outline_cff(1000, Some(EM_1000), Some(Some(EM_1000))),
        expected
    );

    let half = ["0.5", "0", "0", "0.5", "0", "0"];
    assert_eq!(
        outline_cff(1000, Some(EM_1000), Some(Some(half))),
        ["M 50 100", "L 75 100", "Z"]
    );
}

/// Counts drawing commands.
#[derive(Default)]
struct Count(u64);

impl OutlineBuilder for Count {
    fn move_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }

    fn line_to(&mut self, _: f32, _: f32) {
        self.0 += 1;
    }

    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }

    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1;
    }

    fn close(&mut self) {
        self.0 += 1;
    }
}

// The number of subroutine calls is limited, but a single subroutine can be megabytes long.
#[test]
fn cff_work_per_subroutine_is_bounded() {
    // `0 0 rlineto` over and over.
    let subroutine = [139, 139, 5].repeat(200_000);
    // `0 0 rmoveto`, then 4000 calls to the subroutine 0. The bias is 107.
    let mut char_string = vec![139, 139, 21];
    char_string.extend([139 - 107, 29].repeat(4000));

    let mut cff1_char_string = char_string.clone();
    cff1_char_string.push(14); // endchar
    let mut top_dict = Vec::new();
    let mut build = |char_strings_offset: usize| {
        top_dict.clear();
        top_dict.extend(dict_int(char_strings_offset));
        top_dict.push(17);
        let mut d = vec![1, 0, 4, 0];
        d.extend(cff_index(&[]));
        d.extend(cff_index(std::slice::from_ref(&top_dict)));
        d.extend(cff_index(&[]));
        d.extend(cff_index(std::slice::from_ref(&subroutine)));
        let offset = d.len();
        d.extend(cff_index(std::slice::from_ref(&cff1_char_string)));
        (d, offset)
    };
    let (_, offset) = build(0);
    let (data, _) = build(offset);
    let table = ttf_parser::cff::Table::parse(&data).unwrap();
    let result = bounded(|| table.outline(GlyphId(0), &mut Count::default()));
    assert_eq!(result.unwrap_err(), CFFError::SubroutineCallLimitReached);

    // An INDEX of CFF2 has a 32-bit count.
    let cff2_index = |item: &[u8]| {
        let mut d = cff_index(&[item.to_vec()]);
        d.splice(0..0, [0, 0]);
        d
    };
    let subroutines = cff2_index(&subroutine);
    let mut data = vec![2, 0, 5, 0, 6]; // header, the length of the Top DICT
    data.extend(dict_int(5 + 6 + subroutines.len()));
    data.push(17);
    data.extend(subroutines);
    data.extend(cff2_index(&char_string));
    let table = ttf_parser::cff2::Table::parse(&data).unwrap();
    let result = bounded(|| table.outline(&[], GlyphId(0), &mut Count::default()));
    assert_eq!(result.unwrap_err(), CFFError::SubroutineCallLimitReached);
}

#[test]
fn cff2_private_dicts_are_parsed_in_linear_time() {
    // Lots of Font DICTs with the same large Private DICT, which has no operators.
    const ITEMS: usize = 20_000;
    const PRIVATE_DICT_LEN: usize = 200_000;
    const HEADER: usize = 5 + 13;
    const FONT_DICTS: usize = HEADER + 4;
    const PRIVATE_DICT: usize = FONT_DICTS + 4 + 1 + (ITEMS + 1) * 4 + ITEMS * 11;

    let mut font_dict = dict_int(PRIVATE_DICT_LEN);
    font_dict.extend(dict_int(PRIVATE_DICT));
    font_dict.push(18); // Private
    assert_eq!(font_dict.len(), 11);

    let mut data = vec![2, 0, 5, 0, 13]; // header
    data.extend(dict_int(HEADER)); // the empty INDEX of global subroutines will do
    data.push(17); // CharStrings
    data.extend(dict_int(FONT_DICTS));
    data.extend([12, 36]); // FDArray
    data.extend(be32(0)); // global subroutines
    data.extend([0, 0]); // the upper half of the number of Font DICTs
    data.extend(cff_index(&vec![font_dict; ITEMS]));
    assert_eq!(data.len(), PRIVATE_DICT);
    data.extend(vec![139; PRIVATE_DICT_LEN]);
    bounded(|| assert!(ttf_parser::cff2::Table::parse(&data).is_some()));
}

/// A simple glyph with a single contour of `n` points, all at (0, 0). Takes `n / 128` bytes.
fn simple_glyph(n: u16) -> Vec<u8> {
    let mut d = be16(1).to_vec(); // number of contours
    d.extend([0; 8]); // bbox
    d.extend(be16(n - 1)); // the last point of the contour
    d.extend(be16(0)); // instructions length
    for run in vec![0; usize::from(n)].chunks(256) {
        // On curve, repeated, same X, same Y.
        d.extend([0x01 | 0x08 | 0x10 | 0x20, (run.len() - 1) as u8]);
    }
    d.resize(d.len().next_multiple_of(4), 0);
    d
}

/// A composite glyph with `n` copies of `child`.
fn composite_glyph(child: u16, n: usize) -> Vec<u8> {
    let mut d = (-1i16).to_be_bytes().to_vec();
    d.extend([0; 8]); // bbox
    for i in 0..n {
        let more_components = if i + 1 < n { 0x20 } else { 0 };
        d.extend(be16(0x02 | more_components)); // arguments are XY values
        d.extend(be16(child));
        d.extend([0, 0]); // X, Y
    }
    d.resize(d.len().next_multiple_of(4), 0);
    d
}

/// Calls `f` with a `glyf` table that has the specified glyphs.
fn with_glyf<T>(glyphs: &[Vec<u8>], f: impl FnOnce(ttf_parser::glyf::Table) -> T) -> T {
    let mut loca = be32(0).to_vec();
    let mut end = 0;
    for glyph in glyphs {
        end += glyph.len() as u32;
        loca.extend(be32(end));
    }
    let glyf = glyphs.concat();
    let format = ttf_parser::head::IndexToLocationFormat::Long;
    let loca = ttf_parser::loca::Table::parse(nz(glyphs.len() as u16), format, &loca).unwrap();
    f(ttf_parser::glyf::Table::parse(loca, &glyf).unwrap())
}

/// A `gvar` table with one axis and variation data for the glyph 0.
fn gvar(number_of_glyphs: u16, variation_data: &[u8]) -> Vec<u8> {
    let header_len = 20 + 4 * (u32::from(number_of_glyphs) + 1);
    let mut d = Vec::new();
    d.extend(be32(0x00010000));
    d.extend(be16(1)); // number of axes
    d.extend(be16(0)); // number of shared tuples
    d.extend(be32(header_len)); // shared tuples offset
    d.extend(be16(number_of_glyphs));
    d.extend(be16(1)); // long offsets
    d.extend(be32(header_len)); // glyph variation data offset
    d.extend(be32(0));
    d.extend(be32(variation_data.len() as u32).repeat(usize::from(number_of_glyphs)));
    d.extend(variation_data);
    d
}

/// Glyph variation data. Each tuple is applied in full at 1.0 and has its own point numbers.
fn variation_data(tuples: &[Vec<u8>]) -> Vec<u8> {
    let mut d = be16(tuples.len() as u16).to_vec();
    d.extend(be16(4 + 6 * tuples.len() as u16)); // data offset
    for tuple in tuples {
        d.extend(be16(tuple.len() as u16));
        d.extend(be16(0x8000 | 0x2000)); // embedded peak, private points
        d.extend(be16(0x4000)); // peak
    }
    d.extend(tuples.concat());
    d
}

#[test]
fn gvar_inferring_deltas_takes_linear_time() {
    const POINTS: u16 = 60_000;
    // Only the last but one point has a delta. All the others have to look for it.
    let mut tuple = vec![1, 0x80]; // one point number, a run of one word
    tuple.extend(be16(POINTS - 2));
    tuple.extend([0, 1, 0, 1]); // a run of one byte for X and Y each
    let gvar = gvar(1, &variation_data(&vec![tuple; 32]));
    let gvar = ttf_parser::gvar::Table::parse(&gvar).unwrap();

    with_glyf(&[simple_glyph(POINTS)], |glyf| {
        let coords = [NormalizedCoordinate::from(1.0f32)];
        let mut count = Count::default();
        let bbox = bounded(|| gvar.outline(glyf, &coords, GlyphId(0), &mut count));
        // Each of 32 tuples moves the whole contour by one.
        assert_eq!(bbox.map(|r| (r.x_min, r.y_max)), Some((32, 32)));
        assert_eq!(count.0, u64::from(POINTS) + 2);
    });
}

#[test]
fn gvar_inferred_deltas() {
    // Two contours: points 0..=4 and 5..=7. X is 10 * n, Y is always 0.
    let mut glyph = be16(2).to_vec();
    glyph.extend([0; 8]);
    glyph.extend(be16(4));
    glyph.extend(be16(7));
    glyph.extend(be16(0));
    glyph.extend([0x01 | 0x02 | 0x10 | 0x20; 8]); // on curve, X is a positive byte
    glyph.extend([0, 10, 10, 10, 10, 10, 10, 10]);
    assert_eq!(glyph.len(), 32);

    let outline = |points: &[u8], x_deltas: &[i8]| {
        let n = points.len() as u8;
        let mut tuple = vec![n];
        if n != 0 {
            tuple.push(n - 1);
            let mut prev = 0;
            for p in points {
                tuple.push(p - prev);
                prev = *p;
            }
            tuple.push(n - 1);
            tuple.extend(x_deltas.iter().map(|d| *d as u8));
            tuple.push(0x80 | (n - 1)); // no Y deltas
        }
        let gvar = gvar(1, &variation_data(&[tuple]));
        let gvar = ttf_parser::gvar::Table::parse(&gvar).unwrap();
        with_glyf(std::slice::from_ref(&glyph), |glyf| {
            let coords = [NormalizedCoordinate::from(1.0f32)];
            let mut path = Path::default();
            gvar.outline(glyf, &coords, GlyphId(0), &mut path).unwrap();
            // X of each point, without the implicit line to the start of a contour.
            let x = |c: &String| c.split(' ').nth(1).map(|x| x.parse::<f32>().unwrap());
            let x: Vec<f32> = path.0.iter().filter_map(x).collect();
            [&x[0..5], &x[6..9]].concat()
        })
    };

    // Interpolated between points 1 and 3, and clamped to the closest one outside of them.
    // The second contour has no deltas.
    assert_eq!(
        outline(&[1, 3], &[10, 20]),
        [10.0, 20.0, 35.0, 50.0, 60.0, 50.0, 60.0, 70.0]
    );
    // The first and the last points of a contour.
    assert_eq!(
        outline(&[0, 4], &[0, 40]),
        [0.0, 20.0, 40.0, 60.0, 80.0, 50.0, 60.0, 70.0]
    );
    // A single point moves its whole contour. Each contour is on its own.
    assert_eq!(
        outline(&[2, 7], &[5, -5]),
        [5.0, 15.0, 25.0, 35.0, 45.0, 45.0, 55.0, 65.0]
    );
    assert_eq!(
        outline(&[0, 5], &[10, 20]),
        [10.0, 20.0, 30.0, 40.0, 50.0, 70.0, 80.0, 90.0]
    );
    // No points with deltas are left after the first point of a contour.
    assert_eq!(
        outline(&[0], &[10]),
        [10.0, 20.0, 30.0, 40.0, 50.0, 50.0, 60.0, 70.0]
    );
    // Adjacent points.
    assert_eq!(
        outline(&[1, 2, 3, 5, 6], &[1, 2, 3, 4, 5]),
        [1.0, 11.0, 22.0, 33.0, 43.0, 54.0, 65.0, 75.0]
    );
}

#[test]
fn glyph_points_are_bounded() {
    // 27000 copies of a glyph with 65535 points, in about a kilobyte.
    let glyphs = [
        simple_glyph(65535),
        composite_glyph(0, 30),
        composite_glyph(1, 30),
        composite_glyph(2, 30),
    ];
    // Components that refer to missing glyphs. Never visited, but have to be parsed.
    let missing = [
        composite_glyph(100, 10_000),
        composite_glyph(0, 1000),
        composite_glyph(1, 90),
    ];
    // Does nothing, but selects the variable code path.
    let gvar = gvar(4, &variation_data(&[vec![0]]));
    let gvar = ttf_parser::gvar::Table::parse(&gvar).unwrap();
    let coords = [NormalizedCoordinate::from(1.0f32)];

    for (glyphs, id) in [(&glyphs[..], GlyphId(3)), (&missing[..], GlyphId(2))] {
        with_glyf(glyphs, |glyf| {
            let mut count = Count::default();
            assert!(bounded(|| glyf.outline(id, &mut count)).is_none());
            assert!(count.0 < 4_100_000);

            let mut count = Count::default();
            assert!(bounded(|| gvar.outline(glyf, &coords, id, &mut count)).is_none());
            assert!(count.0 < 4_100_000);
        });
    }
}

#[test]
fn gvar_variation_data_is_bounded() {
    // A glyph without points, but with a megabyte of variation data, repeated 90000 times.
    let mut no_points = be16(1).to_vec();
    no_points.extend([0; 14]);
    let mut tuple = vec![0xFF, 0xFF]; // 32767 point numbers
    for run in vec![0; 32767].chunks(128) {
        tuple.push((run.len() - 1) as u8);
        tuple.extend(run);
    }
    let gvar = gvar(3, &variation_data(&vec![tuple; 32]));
    let gvar = ttf_parser::gvar::Table::parse(&gvar).unwrap();
    let glyphs = [no_points, composite_glyph(0, 300), composite_glyph(1, 300)];

    with_glyf(&glyphs, |glyf| {
        let coords = [NormalizedCoordinate::from(1.0f32)];
        bounded(|| gvar.outline(glyf, &coords, GlyphId(2), &mut Count::default()));
    });
}

/// Records the names of the called methods.
struct PaintLog(Vec<&'static str>);

impl<'a> Painter<'a> for PaintLog {
    fn outline_glyph(&mut self, _: GlyphId) {
        self.0.push("outline");
    }

    fn paint(&mut self, _: Paint<'a>) {
        self.0.push("paint");
    }

    fn push_clip(&mut self) {
        self.0.push("push_clip");
    }

    fn push_clip_box(&mut self, _: ClipBox) {
        self.0.push("push_clip");
    }

    fn pop_clip(&mut self) {
        self.0.push("pop_clip");
    }

    fn push_layer(&mut self, _: CompositeMode) {
        self.0.push("push_layer");
    }

    fn pop_layer(&mut self) {
        self.0.push("pop_layer");
    }

    fn push_transform(&mut self, _: Transform) {
        self.0.push("push_transform");
    }

    fn pop_transform(&mut self) {
        self.0.push("pop_transform");
    }
}

/// Paints a color glyph and returns the called painter's methods.
fn paint(colr: &[u8], glyph_id: u16) -> (Option<()>, Vec<&'static str>) {
    // One palette with one color.
    let mut cpal = Vec::new();
    for v in [0, 1, 1, 1, 0, 14, 0, 0, 0xFF] {
        cpal.extend(be16(v));
    }
    let cpal = ttf_parser::cpal::Table::parse(&cpal).unwrap();
    let colr = ttf_parser::colr::Table::parse(cpal, colr).unwrap();
    let mut log = PaintLog(Vec::new());
    let coords = [NormalizedCoordinate::from(1.0f32); 1];
    let black = RgbaColor::new(0, 0, 0, 255);
    let result = colr.paint(GlyphId(glyph_id), 0, &mut log, &coords, black);
    (result, log.0)
}

const COLR_HEADER_LEN: u32 = 34;

/// Builds a `COLR` v1 table without v0 data.
///
/// `glyphs` are offsets in `paints`. The rest is optional and is empty when missing.
fn colr_v1(
    glyphs: &[u32],
    paints: &[u8],
    layers: &[u32],
    clip_list: &[u8],
    var_index_map: &[u8],
    variation_store: &[u8],
) -> Vec<u8> {
    // Layer offsets are from the start of the layer list, so it must be before the paints.
    let layers_len = 4 + 4 * layers.len() as u32;
    let glyphs_len = 4 + 6 * glyphs.len() as u32;
    let mut body = be32(layers.len() as u32).to_vec();
    for offset in layers {
        body.extend(be32(layers_len + glyphs_len + offset));
    }
    body.extend(be32(glyphs.len() as u32));
    for (i, offset) in glyphs.iter().enumerate() {
        body.extend(be16(i as u16));
        body.extend(be32(glyphs_len + offset));
    }
    body.extend(paints);

    let mut d = be16(1).to_vec(); // version
    d.extend([0; 12]); // no v0 data
    d.extend(be32(COLR_HEADER_LEN + layers_len)); // base glyph list offset
    d.extend(be32(COLR_HEADER_LEN)); // layer list offset
    for part in [clip_list, var_index_map, variation_store] {
        let offset = COLR_HEADER_LEN + body.len() as u32;
        d.extend(be32(if part.is_empty() { 0 } else { offset }));
        body.extend(part);
    }
    assert_eq!(d.len(), COLR_HEADER_LEN as usize);
    d.extend(body);
    d
}

const PAINT_SOLID: [u8; 5] = [2, 0xFF, 0xFF, 0x40, 0]; // foreground, opaque

#[test]
fn colr_v0_clips_are_balanced() {
    let mut d = Vec::new();
    d.extend(be16(0)); // version
    d.extend(be16(1)); // number of glyphs
    d.extend(be32(14));
    d.extend(be32(20));
    d.extend(be16(2)); // number of layers
    d.extend([0, 0, 0, 0, 0, 2]); // glyph 0: layers 0 and 1
    d.extend([0, 1, 0, 0]); // glyph 1, color 0
    d.extend([0, 2, 0, 9]); // glyph 2 and a color that doesn't exist

    let (result, log) = paint(&d, 0);
    assert!(result.is_none());
    assert_eq!(log, ["outline", "push_clip", "paint", "pop_clip"]);
}

/// Calls `f` in a thread with a small stack.
fn with_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

// `README.md` promises that this is enough, including a debug build. Exceeding it aborts the
// process.
const STACK_SIZE: usize = 256 * 1024;

#[test]
fn colr_paint_graph_does_not_need_a_large_stack() {
    with_small_stack(|| {
        // The next paint is right after the current one. The last one is at the maximum depth.
        let mut translates = [14, 0, 0, 8, 0, 1, 0, 1].repeat(63);
        translates.extend(PAINT_SOLID);
        let (result, log) = paint(&colr_v1(&[0], &translates, &[], &[], &[], &[]), 0);
        assert!(result.is_some());
        assert_eq!(log.iter().filter(|c| **c == "paint").count(), 1);
        assert_eq!(log.len(), 1 + 63 * 2);

        // PaintColrGlyph involves more functions. Each glyph refers to the next one.
        let mut paints = Vec::new();
        for i in 1..64 {
            paints.extend([11, 0, i]);
        }
        let glyphs: Vec<u32> = (0..64).map(|i| i * 3).collect();
        paints.extend(PAINT_SOLID);
        let (result, log) = paint(&colr_v1(&glyphs, &paints, &[], &[], &[], &[]), 0);
        assert!(result.is_some());
        assert_eq!(log, ["paint"]);
    });
}

#[test]
fn composite_glyphs_do_not_need_a_large_stack() {
    with_small_stack(|| {
        let mut glyphs = vec![simple_glyph(4)];
        glyphs.extend((0..31).map(|child| composite_glyph(child, 1)));
        let gvar = gvar(32, &variation_data(&[vec![0]]));
        let gvar = ttf_parser::gvar::Table::parse(&gvar).unwrap();
        with_glyf(&glyphs, |glyf| {
            let coords = [NormalizedCoordinate::from(1.0f32)];
            let mut count = Count::default();
            assert!(glyf.outline(GlyphId(31), &mut count).is_some());
            assert_eq!(count.0, 6);

            let mut count = Count::default();
            assert!(
                gvar.outline(glyf, &coords, GlyphId(31), &mut count)
                    .is_some()
            );
            assert_eq!(count.0, 6);
        });
    });
}

/// An item variation store with a single delta set, which has `regions` regions.
fn variation_store(regions: u16) -> Vec<u8> {
    let mut d = be16(1).to_vec(); // format
    d.extend(be32(12)); // region list offset
    d.extend(be16(1)); // number of variation data
    d.extend(be32(22));
    d.extend(be16(1)); // number of axes
    d.extend(be16(1)); // number of regions
    d.extend([0, 0, 0x40, 0, 0x40, 0]); // start, peak, end
    d.extend(be16(1)); // number of items
    d.extend(be16(0)); // number of word deltas
    d.extend(be16(regions));
    d.extend(vec![0; usize::from(regions) * 3]); // region indices and deltas
    d
}

/// PaintColrLayers with 255 copies of a paint, each of which has 255 copies of the next one.
fn fan_out(paint: &[u8]) -> (Vec<u8>, Vec<u32>) {
    let mut paints = vec![1, 255, 0, 0, 0, 0];
    paints.extend([1, 255, 0, 0, 0, 255]);
    paints.extend(paint);
    let mut layers = vec![6; 255];
    layers.extend([12; 255]);
    (paints, layers)
}

#[test]
fn colr_work_is_bounded() {
    // Maps all indices to the first delta set.
    let map = [0, 0, 0, 1, 0];

    // 65025 transforms with 6 deltas, each of which has 65535 regions.
    let mut paint_var_transform = vec![13, 0, 0, 12, 0, 0, 7];
    paint_var_transform.extend([0; 28]);
    // 65025 gradients with 60000 color stops.
    let mut paint_linear_gradient = vec![4, 0, 0, 16];
    paint_linear_gradient.extend([0; 12]);
    paint_linear_gradient.extend([0, 0xEA, 0x60]);
    paint_linear_gradient.extend(vec![0; 6 * 60_000]);

    for paint_table in [paint_var_transform, paint_linear_gradient] {
        let (paints, layers) = fan_out(&paint_table);
        let data = colr_v1(&[0], &paints, &layers, &[], &map, &variation_store(65535));
        let (result, _) = bounded(|| paint(&data, 0));
        assert!(result.is_none());
    }

    // 65025 color glyphs. Each of them requires a search in 100000 clip boxes.
    let (mut paints, layers) = fan_out(&[11, 0, 1]);
    let glyphs = [0, paints.len() as u32];
    paints.extend(PAINT_SOLID);
    let mut clip_list = vec![1]; // format
    clip_list.extend(be32(100_000));
    clip_list.extend([0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0].repeat(100_000));
    let data = colr_v1(&glyphs, &paints, &layers, &clip_list, &[], &[]);
    let (result, _) = bounded(|| paint(&data, 0));
    assert!(result.is_none());

    let (result, log) = paint(&data, 1);
    assert!(result.is_some());
    assert_eq!(log, ["paint"]);
}

#[test]
fn colr_v0_layers_in_a_paint_graph_are_bounded() {
    let (paints, layers) = fan_out(&[11, 0, 1]);
    let mut data = colr_v1(&[0], &paints, &layers, &[], &[], &[]);
    let len = data.len() as u32;
    // The glyph 1 has 60000 v0 layers.
    data[2..4].copy_from_slice(&be16(1));
    data[4..8].copy_from_slice(&be32(len));
    data[8..12].copy_from_slice(&be32(len + 6));
    data[12..14].copy_from_slice(&be16(60_000));
    data.extend(be16(1));
    data.extend(be16(0));
    data.extend(be16(60_000));
    data.extend([0, 0, 0xFF, 0xFF].repeat(60_000));

    // Four method calls per layer.
    let (result, log) = bounded(|| paint(&data, 1));
    assert!(result.is_some());
    assert_eq!(log.len(), 60_000 * 4);

    let (result, log) = bounded(|| paint(&data, 0));
    assert!(result.is_none());
    assert!(log.len() < 100_000 * 4);
}
