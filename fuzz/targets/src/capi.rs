//! Calls every function of the C API on a font.

use std::ffi::{c_char, c_void};
use std::hint::black_box;

use ttf_parser::{GlyphId, Rect, Tag};

#[path = "../../../c-api/lib.rs"]
#[allow(clippy::upper_case_acronyms)]
mod ttfparser;
use ttfparser::*;

unsafe extern "C" fn move_to(_: f32, _: f32, data: *mut c_void) {
    unsafe { *data.cast::<u32>() += 1 }
}

unsafe extern "C" fn quad_to(_: f32, _: f32, _: f32, _: f32, data: *mut c_void) {
    unsafe { *data.cast::<u32>() += 1 }
}

unsafe extern "C" fn curve_to(_: f32, _: f32, _: f32, _: f32, _: f32, _: f32, data: *mut c_void) {
    unsafe { *data.cast::<u32>() += 1 }
}

unsafe extern "C" fn close_path(data: *mut c_void) {
    unsafe { *data.cast::<u32>() += 1 }
}

/// Reads every byte that the caller was told to be there.
unsafe fn read(data: *const c_char, len: usize) {
    if len != 0 {
        let data = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) };
        black_box(data.iter().fold(0u8, |a, b| a ^ b));
    }
}

/// The C API.
pub fn capi(data: &[u8]) {
    unsafe {
        let len = data.len();
        let data = data.as_ptr().cast();
        let last = ttfp_fonts_in_collection(data, len).max(1) as u32 - 1;
        // `u64` provides the required alignment.
        let mut storage = vec![0u64; ttfp_face_size_of().div_ceil(8)];
        for index in [0, last] {
            if ttfp_face_init(data, len, index, storage.as_mut_ptr().cast()) {
                exercise(storage.as_mut_ptr().cast());
            }
        }
    }
}

unsafe fn exercise(face: *mut ttfp_face) {
    unsafe {
        properties(face);
        glyphs(face);

        let axes = ttfp_get_variation_axes_count(face);
        for i in (0..axes.min(100)).chain([axes]) {
            let mut axis = std::mem::zeroed();
            if ttfp_get_variation_axis(face, i, &mut axis) {
                black_box(ttfp_set_variation(face, axis.tag, axis.max_value));
                black_box(ttfp_get_variation_axis_by_tag(face, axis.tag, &mut axis));
            }
        }
        black_box(ttfp_set_variation(face, Tag::from_bytes(b"zzzz"), f32::NAN));
        black_box(ttfp_has_non_default_variation_coordinates(face));

        let count = usize::from(ttfp_get_variation_coordinates_count(face));
        let coordinates = ttfp_get_variation_coordinates(face);
        black_box(std::slice::from_raw_parts(coordinates, count).to_vec());

        if axes != 0 {
            properties(face);
            glyphs(face);
        }
    }
}

unsafe fn properties(face: *const ttfp_face) {
    unsafe {
        let count = ttfp_get_name_records_count(face);
        for i in (0..count.min(100)).chain([count, u16::MAX]) {
            let mut record = std::mem::zeroed();
            if ttfp_get_name_record(face, i, &mut record) {
                let mut name = vec![0; usize::from(record.name_size)];
                assert!(ttfp_get_name_record_string(
                    face,
                    i,
                    name.as_mut_ptr(),
                    name.len()
                ));
            }
        }

        for f in [
            ttfp_is_regular,
            ttfp_is_italic,
            ttfp_is_bold,
            ttfp_is_oblique,
            ttfp_is_monospaced,
            ttfp_is_variable,
        ] {
            black_box(f(face));
        }
        for f in [
            ttfp_get_ascender,
            ttfp_get_descender,
            ttfp_get_height,
            ttfp_get_line_gap,
            ttfp_get_typographic_ascender,
            ttfp_get_typographic_descender,
            ttfp_get_typographic_line_gap,
            ttfp_get_vertical_ascender,
            ttfp_get_vertical_descender,
            ttfp_get_vertical_height,
            ttfp_get_vertical_line_gap,
            ttfp_get_x_height,
            ttfp_get_capital_height,
        ] {
            black_box(f(face));
        }
        for f in [ttfp_get_weight, ttfp_get_width, ttfp_get_units_per_em] {
            black_box(f(face));
        }
        black_box(ttfp_get_italic_angle(face));
        black_box(ttfp_get_global_bounding_box(face));

        let mut line = std::mem::zeroed();
        black_box(ttfp_get_underline_metrics(face, &mut line));
        black_box(ttfp_get_strikeout_metrics(face, &mut line));
        let mut script = std::mem::zeroed();
        black_box(ttfp_get_subscript_metrics(face, &mut script));
        black_box(ttfp_get_superscript_metrics(face, &mut script));

        for c in [0, 32, 65, 0xFFFF, 0x4E00, 0x1F600, 0xD800, u32::MAX] {
            black_box(ttfp_get_glyph_index(face, c));
            black_box(ttfp_get_glyph_var_index(face, c, 0xFE0F));
        }
    }
}

unsafe fn glyphs(face: *const ttfp_face) {
    unsafe {
        let count = ttfp_get_number_of_glyphs(face);
        for id in (0..count.min(300)).chain([count, u16::MAX]).map(GlyphId) {
            black_box(ttfp_get_glyph_hor_advance(face, id));
            black_box(ttfp_get_glyph_ver_advance(face, id));
            black_box(ttfp_get_glyph_hor_side_bearing(face, id));
            black_box(ttfp_get_glyph_ver_side_bearing(face, id));
            black_box(ttfp_get_glyph_y_origin(face, id));

            let mut name = [1; 256];
            if ttfp_get_glyph_name(face, id, name.as_mut_ptr()) {
                assert!(name.contains(&0));
            }

            let mut rect: Rect = std::mem::zeroed();
            black_box(ttfp_get_glyph_bbox(face, id, &mut rect));
            let builder = ttfp_outline_builder {
                move_to,
                line_to: move_to,
                quad_to,
                curve_to,
                close_path,
            };
            let mut calls = 0u32;
            let user_data = (&raw mut calls).cast();
            black_box(ttfp_outline_glyph(face, builder, user_data, id, &mut rect));

            for ppem in [0, 32, u16::MAX] {
                let mut image = std::mem::zeroed();
                if ttfp_get_glyph_raster_image(face, id, ppem, &mut image) {
                    read(image.data, image.len as usize);
                }
            }
            let (mut svg, mut len) = (std::ptr::null(), 0);
            if ttfp_get_glyph_svg_image(face, id, &mut svg, &mut len) {
                read(svg, len as usize);
            }
        }
    }
}
