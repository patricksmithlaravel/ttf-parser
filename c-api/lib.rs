//! C bindings to the `ttf-parser` library.
//!
//! See `ttfparser.h` for the C declarations.
//!
//! # Safety
//!
//! All functions that accept pointers share the same requirements:
//!
//! - `face` must be NULL or a pointer to a face that was successfully initialized by
//!   [`ttfp_face_init`]. The font data it was created from must still be alive and unchanged.
//!   No other thread may be calling [`ttfp_set_variation`] with the same face.
//! - A pointer to an output value must be NULL or valid for writes of that type and aligned.
//!   It must not point inside of the face or the font data.
//! - Requirements for all other arguments are documented by the functions that have them.
//!
//! A function that is called with a NULL face or a NULL output pointer does nothing and returns
//! the same value as it does for a font without the requested data.
//!
//! No Rust panic crosses the FFI boundary: every function that does any work catches it
//! and returns that value as well.

#![allow(non_camel_case_types)]

use std::convert::TryFrom;
use std::os::raw::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use ttf_parser::GlyphId;
#[cfg(feature = "variable-fonts")]
use ttf_parser::Tag;

/// @brief An opaque pointer to the font face structure.
pub struct ttfp_face {
    _unused: [u8; 0],
}

/// @brief An outline building interface.
#[repr(C)]
pub struct ttfp_outline_builder {
    pub move_to: unsafe extern "C" fn(x: f32, y: f32, data: *mut c_void),
    pub line_to: unsafe extern "C" fn(x: f32, y: f32, data: *mut c_void),
    pub quad_to: unsafe extern "C" fn(x1: f32, y1: f32, x: f32, y: f32, data: *mut c_void),
    pub curve_to:
        unsafe extern "C" fn(x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32, data: *mut c_void),
    pub close_path: unsafe extern "C" fn(data: *mut c_void),
}

struct Builder(ttfp_outline_builder, *mut c_void);

impl ttf_parser::OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        unsafe { (self.0.move_to)(x, y, self.1) }
    }

    fn line_to(&mut self, x: f32, y: f32) {
        unsafe { (self.0.line_to)(x, y, self.1) }
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        unsafe { (self.0.quad_to)(x1, y1, x, y, self.1) }
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        unsafe { (self.0.curve_to)(x1, y1, x2, y2, x, y, self.1) }
    }

    fn close(&mut self) {
        unsafe { (self.0.close_path)(self.1) }
    }
}

/// @brief A name record.
///
/// https://docs.microsoft.com/en-us/typography/opentype/spec/name#name-records
#[repr(C)]
pub struct ttfp_name_record {
    pub platform_id: u16,
    pub encoding_id: u16,
    pub language_id: u16,
    pub name_id: u16,
    pub name_size: u16,
}

/// @brief A glyph image format.
#[repr(C)]
pub enum ttfp_raster_image_format {
    /// @brief A PNG.
    PNG = 0,

    /// @brief A monochrome bitmap.
    ///
    /// The most significant bit of the first byte corresponds to the top-left pixel, proceeding
    /// through succeeding bits moving left to right. The data for each row is padded to a byte
    /// boundary, so the next row begins with the most significant bit of a new byte. 1 corresponds
    /// to black, and 0 to white.
    BITMAP_MONO = 1,

    /// @brief A packed monochrome bitmap.
    ///
    /// The most significant bit of the first byte corresponds to the top-left pixel, proceeding
    /// through succeeding bits moving left to right. Data is tightly packed with no padding. 1
    /// corresponds to black, and 0 to white.
    BITMAP_MONO_PACKED = 2,

    /// @brief A grayscale bitmap with 2 bits per pixel.
    ///
    /// The most significant bits of the first byte corresponds to the top-left pixel, proceeding
    /// through succeeding bits moving left to right. The data for each row is padded to a byte
    /// boundary, so the next row begins with the most significant bit of a new byte.
    BITMAP_GRAY_2 = 3,

    /// @brief A packed grayscale bitmap with 2 bits per pixel.
    ///
    /// The most significant bits of the first byte corresponds to the top-left pixel, proceeding
    /// through succeeding bits moving left to right. Data is tightly packed with no padding.
    BITMAP_GRAY_2_PACKED = 4,

    /// @brief A grayscale bitmap with 4 bits per pixel.
    ///
    /// The most significant bits of the first byte corresponds to the top-left pixel, proceeding
    /// through succeeding bits moving left to right. The data for each row is padded to a byte
    /// boundary, so the next row begins with the most significant bit of a new byte.
    BITMAP_GRAY_4 = 5,

    /// @brief A packed grayscale bitmap with 4 bits per pixel.
    ///
    /// The most significant bits of the first byte corresponds to the top-left pixel, proceeding
    /// through succeeding bits moving left to right. Data is tightly packed with no padding.
    BITMAP_GRAY_4_PACKED = 6,

    /// @brief A grayscale bitmap with 8 bits per pixel.
    ///
    /// The first byte corresponds to the top-left pixel, proceeding through succeeding bytes
    /// moving left to right.
    BITMAP_GRAY_8 = 7,

    /// @brief A color bitmap with 32 bits per pixel.
    ///
    /// The first group of four bytes corresponds to the top-left pixel, proceeding through
    /// succeeding pixels moving left to right. Each byte corresponds to a color channel and the
    /// channels within a pixel are in blue, green, red, alpha order. Color values are
    /// pre-multiplied by the alpha. For example, the color "full-green with half translucency"
    /// is encoded as `\x00\x80\x00\x80`, and not `\x00\xFF\x00\x80`.
    BITMAP_PREMUL_BGRA_32 = 8,
}

/// @brief A glyph image.
///
/// An image offset and size isn't defined in all tables, so `x`, `y`, `width` and `height`
/// can be set to 0.
#[repr(C)]
pub struct ttfp_glyph_raster_image {
    /// Horizontal offset.
    pub x: i16,

    /// Vertical offset.
    pub y: i16,

    /// Image width.
    ///
    /// It doesn't guarantee that this value is the same as set in the `data`.
    pub width: u16,

    /// Image height.
    ///
    /// It doesn't guarantee that this value is the same as set in the `data`.
    pub height: u16,

    /// A pixels per em of the selected strike.
    pub pixels_per_em: u16,

    /// An image format.
    pub format: ttfp_raster_image_format,

    /// A raw image data as is. It's up to the caller to decode PNG, JPEG, etc.
    pub data: *const c_char,

    /// A raw image data size.
    pub len: u32,
}

type Face = ttf_parser::Face<'static>;

/// Calls `f` and returns `default` if it panics.
///
/// `ttf-parser` must not panic, and any panic is a bug in it. But unwinding out of
/// an `extern "C"` function aborts the process, which is worse than a missing glyph.
fn catch<T>(default: T, f: impl FnOnce() -> T) -> T {
    // The parser has no state that can be left inconsistent. The only mutable value is an array
    // of variation coordinates, for which any content is valid.
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

/// Calls `f` with a face. Returns `default` if `face` is NULL or if `f` panics.
///
/// # Safety
///
/// See the module documentation.
unsafe fn with_face<T>(face: *const ttfp_face, default: T, f: impl FnOnce(&Face) -> T) -> T {
    // SAFETY: guaranteed by the caller.
    match unsafe { face.cast::<Face>().as_ref() } {
        Some(face) => catch(default, || f(face)),
        None => default,
    }
}

/// Stores a value, if there is any, and returns `true` on success.
///
/// # Safety
///
/// `dst` must be NULL or valid for writes and aligned.
unsafe fn store<T>(value: Option<T>, dst: *mut T) -> bool {
    match value {
        Some(value) if !dst.is_null() => {
            // SAFETY: guaranteed by the caller.
            unsafe { dst.write(value) };
            true
        }
        _ => false,
    }
}

/// Creates a slice from a pointer that comes from C.
///
/// Unlike `std::slice::from_raw_parts`, allows NULL, which produces an empty slice.
/// This is how an empty buffer usually looks like in C.
///
/// # Safety
///
/// `data` must be NULL or valid for reads of `len` bytes for as long as the slice is used.
unsafe fn bytes<'a>(data: *const c_char, len: usize) -> &'a [u8] {
    // No object can be larger than `isize::MAX`.
    if data.is_null() || len == 0 || isize::try_from(len).is_err() {
        return &[];
    }

    // SAFETY: the pointer isn't NULL, the length is in range and the rest is guaranteed
    // by the caller. `u8` has no alignment requirements.
    unsafe { std::slice::from_raw_parts(data.cast(), len) }
}

/// @brief Returns the number of fonts stored in a TrueType font collection.
///
/// @param data The font data.
/// @param len The size of the font data.
/// @return Number of fonts or -1 when provided data is not a TrueType font collection
///         or when number of fonts is larger than INT_MAX.
///
/// # Safety
///
/// `data` must be NULL or valid for reads of `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_fonts_in_collection(data: *const c_char, len: usize) -> i32 {
    // SAFETY: guaranteed by the caller.
    let data = unsafe { bytes(data, len) };
    catch(-1, || match ttf_parser::fonts_in_collection(data) {
        Some(n) => i32::try_from(n).unwrap_or(-1),
        None => -1,
    })
}

/// @brief Creates a new font face parser.
///
/// Since #ttfp_face is an opaque pointer, a caller should allocate it manually
/// using #ttfp_face_size_of.
/// Deallocation is also handled by a caller.
/// #ttfp_face doesn't use heap internally, so we can simply `free()` it without
/// a dedicated `ttfp_face_deinit` function.
///
/// The memory must be aligned for the largest scalar type, just like the one
/// returned by `malloc`. A plain `char` array on the stack is not.
///
/// @param data A font binary data. Must outlive the #ttfp_face.
/// @param len Size of the font data.
/// @param index The font face index in a collection (typically *.ttc). 0 should be used for basic fonts.
/// @param face A pointer to a #ttfp_face object.
/// @return `true` on success. `false` when the font is malformed or `face` is not aligned.
///
/// # Safety
///
/// `data` must be NULL or valid for reads of `len` bytes and must not be changed or freed
/// for as long as the face is used. `face` must be NULL or valid for writes
/// of [`ttfp_face_size_of`] bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_face_init(
    data: *const c_char,
    len: usize,
    index: u32,
    face: *mut c_void,
) -> bool {
    let face = face.cast::<Face>();
    if !face.is_aligned() {
        return false;
    }

    // SAFETY: guaranteed by the caller.
    let data = unsafe { bytes(data, len) };
    let value = catch(None, || Face::parse(data, index).ok());
    // SAFETY: guaranteed by the caller. The alignment is checked above.
    unsafe { store(value, face) }
}

/// @brief Returns the size of `ttfp_face`.
#[unsafe(no_mangle)]
pub extern "C" fn ttfp_face_size_of() -> usize {
    std::mem::size_of::<Face>()
}

/// @brief Returns the number of name records in the face.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_name_records_count(face: *const ttfp_face) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.names().len()) }
}

/// @brief Returns a name record.
///
/// @param Record's index. The total amount can be obtained via #ttfp_get_name_records_count.
/// @return `false` when `index` is out of range or `platform_id` is invalid.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_name_record(
    face: *const ttfp_face,
    index: u16,
    record: *mut ttfp_name_record,
) -> bool {
    let get = |face: &Face| {
        let rec = face.names().get(index)?;
        Some(ttfp_name_record {
            platform_id: match rec.platform_id {
                ttf_parser::PlatformId::Unicode => 0,
                ttf_parser::PlatformId::Macintosh => 1,
                ttf_parser::PlatformId::Iso => 2,
                ttf_parser::PlatformId::Windows => 3,
                ttf_parser::PlatformId::Custom => 4,
            },
            encoding_id: rec.encoding_id,
            language_id: rec.language_id,
            name_id: rec.name_id,
            name_size: rec.name.len() as u16,
        })
    };

    // SAFETY: guaranteed by the caller.
    unsafe { store(with_face(face, None, get), record) }
}

/// @brief Returns a name record's string.
///
/// @param index Record's index.
/// @param name A string buffer that will be filled with the record's name.
///             Remember that a name will use encoding specified in `ttfp_name_record.encoding_id`
///             Because of that, the name will not be null-terminated.
/// @param len The size of a string buffer. Must be equal to `ttfp_name_record.name_size`.
/// @return `false` when `index` is out of range or string buffer is not equal
///         `ttfp_name_record.name_size`.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
/// `name` must be NULL or valid for writes of `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_name_record_string(
    face: *const ttfp_face,
    index: u16,
    name: *mut c_char,
    len: usize,
) -> bool {
    let get = |face: &Face| face.names().get(index).map(|record| record.name);
    // SAFETY: guaranteed by the caller.
    match unsafe { with_face(face, None, get) } {
        // An empty name needs no buffer.
        Some([]) => len == 0,
        Some(value) if value.len() == len && !name.is_null() => {
            // SAFETY: the caller guarantees that the buffer has `len` bytes
            // and isn't a part of the font.
            unsafe { std::ptr::copy_nonoverlapping(value.as_ptr(), name.cast(), len) };
            true
        }
        _ => false,
    }
}

/// @brief Checks that face is marked as *Regular*.
///
/// @return `false` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_is_regular(face: *const ttfp_face) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, false, |face| face.is_regular()) }
}

/// @brief Checks that face is marked as *Italic*.
///
/// Uses the flags of the OS/2 and `head` tables.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_is_italic(face: *const ttfp_face) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, false, |face| face.is_italic()) }
}

/// @brief Checks that face is marked as *Bold*.
///
/// @return `false` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_is_bold(face: *const ttfp_face) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, false, |face| face.is_bold()) }
}

/// @brief Checks that face is marked as *Oblique*.
///
/// @return `false` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_is_oblique(face: *const ttfp_face) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, false, |face| face.is_oblique()) }
}

/// @brief Checks that face is marked as *Monospaced*.
///
/// @return `false` when `post` table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_is_monospaced(face: *const ttfp_face) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, false, |face| face.is_monospaced()) }
}

/// @brief Checks that face is variable.
///
/// Simply checks the presence of a `fvar` table.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_is_variable(face: *const ttfp_face) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, false, |face| face.is_variable()) }
}

/// @brief Returns face's weight.
///
/// @return Face's weight or `400` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_weight(face: *const ttfp_face) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 400, |face| face.weight().to_number()) }
}

/// @brief Returns face's width.
///
/// @return Face's width in a 1..9 range or `5` when OS/2 table is not present
///         or when value is invalid.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_width(face: *const ttfp_face) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 5, |face| face.width().to_number()) }
}

/// @brief Returns face's italic angle.
///
/// @return Face's italic angle or `0.0` when `post` table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_italic_angle(face: *const ttfp_face) -> f32 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0.0, |face| face.italic_angle()) }
}

/// @brief Returns a horizontal face ascender.
///
/// This function is affected by variation axes.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_ascender(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.ascender()) }
}

/// @brief Returns a horizontal face descender.
///
/// This function is affected by variation axes.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_descender(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.descender()) }
}

/// @brief Returns a horizontal face height.
///
/// This function is affected by variation axes.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_height(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.height()) }
}

/// @brief Returns a horizontal face line gap.
///
/// This function is affected by variation axes.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_line_gap(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.line_gap()) }
}

/// @brief Returns a horizontal typographic face ascender.
///
/// Prefer `ttfp_get_ascender` unless you explicitly want this. This is a more
/// low-level alternative.
///
/// This function is affected by variation axes.
///
/// @return `0` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_typographic_ascender(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.typographic_ascender().unwrap_or(0)) }
}

/// @brief Returns a horizontal typographic face descender.
///
/// Prefer `ttfp_get_descender` unless you explicitly want this. This is a more
/// low-level alternative.
///
/// This function is affected by variation axes.
///
/// @return `0` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_typographic_descender(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.typographic_descender().unwrap_or(0)) }
}

/// @brief Returns a horizontal typographic face line gap.
///
/// Prefer `ttfp_get_line_gap` unless you explicitly want this. This is a more
/// low-level alternative.
///
/// This function is affected by variation axes.
///
/// @return `0` when OS/2 table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_typographic_line_gap(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.typographic_line_gap().unwrap_or(0)) }
}

/// @brief Returns a vertical face ascender.
///
/// This function is affected by variation axes.
///
/// @return `0` when `vhea` table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_vertical_ascender(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.vertical_ascender().unwrap_or(0)) }
}

/// @brief Returns a vertical face descender.
///
/// This function is affected by variation axes.
///
/// @return `0` when `vhea` table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_vertical_descender(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.vertical_descender().unwrap_or(0)) }
}

/// @brief Returns a vertical face height.
///
/// This function is affected by variation axes.
///
/// @return `0` when `vhea` table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_vertical_height(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.vertical_height().unwrap_or(0)) }
}

/// @brief Returns a vertical face line gap.
///
/// This function is affected by variation axes.
///
/// @return `0` when `vhea` table is not present.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_vertical_line_gap(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.vertical_line_gap().unwrap_or(0)) }
}

/// @brief Returns face's units per EM.
///
/// @return Units in a 16..16384 range or `0` otherwise.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_units_per_em(face: *const ttfp_face) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.units_per_em()) }
}

/// @brief Returns face's x height.
///
/// This function is affected by variation axes.
///
/// @return x height or 0 when OS/2 table is not present or when its version is < 2.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_x_height(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.x_height().unwrap_or(0)) }
}

/// @brief Returns face's capital height.
///
/// This function is affected by variation axes.
///
/// @return capital height or 0 when OS/2 table is not present or when its version is < 2.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_capital_height(face: *const ttfp_face) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.capital_height().unwrap_or(0)) }
}

/// @brief Returns face's underline metrics.
///
/// This function is affected by variation axes.
///
/// @return `false` when `post` table is not present.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_underline_metrics(
    face: *const ttfp_face,
    metrics: *mut ttf_parser::LineMetrics,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        store(
            with_face(face, None, |face| face.underline_metrics()),
            metrics,
        )
    }
}

/// @brief Returns face's strikeout metrics.
///
/// This function is affected by variation axes.
///
/// @return `false` when OS/2 table is not present.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_strikeout_metrics(
    face: *const ttfp_face,
    metrics: *mut ttf_parser::LineMetrics,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        store(
            with_face(face, None, |face| face.strikeout_metrics()),
            metrics,
        )
    }
}

/// @brief Returns font's subscript metrics.
///
/// This function is affected by variation axes.
///
/// @return `false` when OS/2 table is not present.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_subscript_metrics(
    face: *const ttfp_face,
    metrics: *mut ttf_parser::ScriptMetrics,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        store(
            with_face(face, None, |face| face.subscript_metrics()),
            metrics,
        )
    }
}

/// @brief Returns face's superscript metrics.
///
/// This function is affected by variation axes.
///
/// @return `false` when OS/2 table is not present.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_superscript_metrics(
    face: *const ttfp_face,
    metrics: *mut ttf_parser::ScriptMetrics,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        store(
            with_face(face, None, |face| face.superscript_metrics()),
            metrics,
        )
    }
}

/// @brief Returns a total number of glyphs in the face.
///
/// @return The number of glyphs which is never zero.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_number_of_glyphs(face: *const ttfp_face) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.number_of_glyphs()) }
}

/// @brief Resolves a Glyph ID for a code point.
///
/// All subtable formats except Mixed Coverage (8) are supported.
///
/// @param codepoint A valid Unicode codepoint. Otherwise 0 will be returned.
/// @return Returns 0 when glyph is not present or parsing is failed.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_index(face: *const ttfp_face, codepoint: u32) -> u16 {
    let get = |face: &Face| face.glyph_index(char::try_from(codepoint).ok()?);
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, None, get) }.map_or(0, |gid| gid.0)
}

/// @brief Resolves a variation of a Glyph ID from two code points.
///
/// @param codepoint A valid Unicode codepoint. Otherwise 0 will be returned.
/// @param variation A valid Unicode codepoint. Otherwise 0 will be returned.
/// @return Returns 0 when glyph is not present or parsing is failed.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_var_index(
    face: *const ttfp_face,
    codepoint: u32,
    variation: u32,
) -> u16 {
    let get = |face: &Face| {
        let c = char::try_from(codepoint).ok()?;
        let v = char::try_from(variation).ok()?;
        face.glyph_variation_index(c, v)
    };
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, None, get) }.map_or(0, |gid| gid.0)
}

/// @brief Returns glyph's horizontal advance.
///
/// @return Glyph's advance or 0 when not set.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_hor_advance(
    face: *const ttfp_face,
    glyph_id: GlyphId,
) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        with_face(face, 0, |face| {
            face.glyph_hor_advance(glyph_id).unwrap_or(0)
        })
    }
}

/// @brief Returns glyph's vertical advance.
///
/// This function is affected by variation axes.
///
/// @return Glyph's advance or 0 when not set.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_ver_advance(
    face: *const ttfp_face,
    glyph_id: GlyphId,
) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        with_face(face, 0, |face| {
            face.glyph_ver_advance(glyph_id).unwrap_or(0)
        })
    }
}

/// @brief Returns glyph's horizontal side bearing.
///
/// @return Glyph's side bearing or 0 when not set.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_hor_side_bearing(
    face: *const ttfp_face,
    glyph_id: GlyphId,
) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        with_face(face, 0, |face| {
            face.glyph_hor_side_bearing(glyph_id).unwrap_or(0)
        })
    }
}

/// @brief Returns glyph's vertical side bearing.
///
/// This function is affected by variation axes.
///
/// @return Glyph's side bearing or 0 when not set.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_ver_side_bearing(
    face: *const ttfp_face,
    glyph_id: GlyphId,
) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe {
        with_face(face, 0, |face| {
            face.glyph_ver_side_bearing(glyph_id).unwrap_or(0)
        })
    }
}

/// @brief Returns glyph's vertical origin.
///
/// @return Glyph's vertical origin or 0 when not set.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_y_origin(face: *const ttfp_face, glyph_id: GlyphId) -> i16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.glyph_y_origin(glyph_id).unwrap_or(0)) }
}

/// @brief Returns glyph's name.
///
/// Uses the `post` and `CFF` tables as sources.
///
/// A glyph name cannot be larger than 255 bytes + 1 byte for '\0'.
///
/// @param name A char buffer of at least 256 bytes.
/// @return `true` on success.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
/// `name` must be NULL or valid for writes of 256 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_name(
    face: *const ttfp_face,
    glyph_id: GlyphId,
    name: *mut c_char,
) -> bool {
    if name.is_null() {
        return false;
    }

    let get = |face: &Face| {
        // The output buffer is 256 bytes and must fit the name plus a
        // trailing '\0'. Unlike `post` names, a CFF glyph name has no
        // length cap (the String INDEX is uncapped), so a name that does
        // not leave room for the terminator must be rejected, returning
        // the documented failure value.
        let value = face.glyph_name(glyph_id).filter(|n| n.len() < 256)?;
        // SAFETY: the caller guarantees that the buffer has at least 256 bytes
        // and isn't a part of the font.
        unsafe {
            std::ptr::copy_nonoverlapping(value.as_ptr(), name.cast(), value.len());
            name.add(value.len()).write(0);
        }
        Some(())
    };
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, None, get) }.is_some()
}

/// @brief Outlines a glyph and returns its tight bounding box.
///
/// **Warning**: since `ttf-parser` is a pull parser,
/// `OutlineBuilder` will emit segments even when outline is partially malformed.
/// You must check #ttfp_outline_glyph() result before using
/// #ttfp_outline_builder 's output.
///
/// The builder's functions must return normally: no C++ exceptions and no `longjmp`.
///
/// `glyf`, `gvar`, `CFF` and `CFF2` tables are supported.
///
/// This function is affected by variation axes.
///
/// @return `false` when glyph has no outline or on error.
///
/// # Safety
///
/// `face` and `bbox` must be valid, see the [module documentation](self#safety).
/// All members of `builder` must be valid functions, which accept `user_data`,
/// do not call [`ttfp_set_variation`] with the same face and do not unwind.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_outline_glyph(
    face: *const ttfp_face,
    builder: ttfp_outline_builder,
    user_data: *mut c_void,
    glyph_id: GlyphId,
    bbox: *mut ttf_parser::Rect,
) -> bool {
    let mut b = Builder(builder, user_data);
    // SAFETY: guaranteed by the caller.
    unsafe {
        let rect = with_face(face, None, |face| face.outline_glyph(glyph_id, &mut b));
        store(rect, bbox)
    }
}

/// @brief Returns a tight glyph bounding box.
///
/// Unless the current face has a `glyf` table, this is just a shorthand for `outline_glyph()`
/// since only the `glyf` table stores a bounding box. In case of CFF and variable fonts
/// we have to actually outline a glyph to find it's bounding box.
///
/// This function is affected by variation axes.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_bbox(
    face: *const ttfp_face,
    glyph_id: GlyphId,
    bbox: *mut ttf_parser::Rect,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let rect = with_face(face, None, |face| face.glyph_bounding_box(glyph_id));
        store(rect, bbox)
    }
}

/// @brief Returns a bounding box that large enough to enclose any glyph from the face.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_global_bounding_box(face: *const ttfp_face) -> ttf_parser::Rect {
    let default = ttf_parser::Rect {
        x_min: 0,
        y_min: 0,
        x_max: 0,
        y_max: 0,
    };
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, default, |face| face.global_bounding_box()) }
}

/// @brief Returns a reference to a glyph's raster image.
///
/// A font can define a glyph using a raster or a vector image instead of a simple outline.
/// Which is primarily used for emojis. This method should be used to access raster images.
///
/// `pixels_per_em` allows selecting a preferred image size. The chosen size will
/// be closer to an upper one. So when font has 64px and 96px images and `pixels_per_em`
/// is set to 72, 96px image will be returned.
/// To get the largest image simply use `SHRT_MAX`.
///
/// Note that this method will return an encoded image. It should be decoded
/// by the caller. We don't validate or preprocess it in any way.
///
/// Also, a font can contain both: images and outlines. So when this method returns `None`
/// you should also try `ttfp_outline_glyph()` afterwards.
///
/// There are multiple ways an image can be stored in a TrueType font
/// and this method supports most of them.
/// This includes `sbix`, `bloc` + `bdat`, `EBLC` + `EBDT`, `CBLC` + `CBDT`.
/// And font's tables will be accesses in this specific order.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_raster_image(
    face: *const ttfp_face,
    glyph_id: GlyphId,
    pixels_per_em: u16,
    glyph_image: *mut ttfp_glyph_raster_image,
) -> bool {
    let get = |face: &Face| {
        let image = face.glyph_raster_image(glyph_id, pixels_per_em)?;
        Some(ttfp_glyph_raster_image {
            x: image.x,
            y: image.y,
            width: image.width,
            height: image.height,
            pixels_per_em: image.pixels_per_em,
            format: match image.format {
                ttf_parser::RasterImageFormat::PNG => ttfp_raster_image_format::PNG,
                ttf_parser::RasterImageFormat::BitmapMono => ttfp_raster_image_format::BITMAP_MONO,
                ttf_parser::RasterImageFormat::BitmapMonoPacked => {
                    ttfp_raster_image_format::BITMAP_MONO_PACKED
                }
                ttf_parser::RasterImageFormat::BitmapGray2 => {
                    ttfp_raster_image_format::BITMAP_GRAY_2
                }
                ttf_parser::RasterImageFormat::BitmapGray2Packed => {
                    ttfp_raster_image_format::BITMAP_GRAY_2_PACKED
                }
                ttf_parser::RasterImageFormat::BitmapGray4 => {
                    ttfp_raster_image_format::BITMAP_GRAY_4
                }
                ttf_parser::RasterImageFormat::BitmapGray4Packed => {
                    ttfp_raster_image_format::BITMAP_GRAY_4_PACKED
                }
                ttf_parser::RasterImageFormat::BitmapGray8 => {
                    ttfp_raster_image_format::BITMAP_GRAY_8
                }
                ttf_parser::RasterImageFormat::BitmapPremulBgra32 => {
                    ttfp_raster_image_format::BITMAP_PREMUL_BGRA_32
                }
            },
            data: image.data.as_ptr().cast(),
            len: image.data.len() as u32,
        })
    };

    // SAFETY: guaranteed by the caller.
    unsafe { store(with_face(face, None, get), glyph_image) }
}

/// @brief Returns a reference to a glyph's SVG image.
///
/// A font can define a glyph using a raster or a vector image instead of a simple outline.
/// Which is primarily used for emojis. This method should be used to access SVG images.
///
/// Note that this method will return just an SVG data. It should be rendered
/// or even decompressed (in case of SVGZ) by the caller.
/// We don't validate or preprocess it in any way.
///
/// Also, a font can contain both: images and outlines. So when this method returns `false`
/// you should also try `ttfp_outline_glyph()` afterwards.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_glyph_svg_image(
    face: *const ttfp_face,
    glyph_id: GlyphId,
    svg: *mut *const c_char,
    len: *mut u32,
) -> bool {
    if svg.is_null() || len.is_null() {
        return false;
    }

    // SAFETY: guaranteed by the caller.
    unsafe {
        let image = with_face(face, None, |face| face.glyph_svg_image(glyph_id));
        let data = image.map(|image| image.data);
        store(data.map(|data| data.as_ptr().cast()), svg)
            && store(data.map(|data| data.len() as u32), len)
    }
}

/// @brief Returns the amount of variation axes.
///
/// This is not the size of the #ttfp_get_variation_coordinates array.
/// Use #ttfp_get_variation_coordinates_count for that.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_variation_axes_count(face: *const ttfp_face) -> u16 {
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, |face| face.variation_axes().len()) }
}

/// @brief Returns a variation axis by index.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_variation_axis(
    face: *const ttfp_face,
    index: u16,
    axis: *mut ttf_parser::VariationAxis,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let value = with_face(face, None, |face| face.variation_axes().get(index));
        store(value, axis)
    }
}

/// @brief Returns a variation axis by tag.
///
/// # Safety
///
/// All pointers must be valid, see the [module documentation](self#safety).
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_variation_axis_by_tag(
    face: *const ttfp_face,
    tag: ttf_parser::Tag,
    axis: *mut ttf_parser::VariationAxis,
) -> bool {
    let get = |face: &Face| {
        let mut axes = face.variation_axes().into_iter();
        axes.find(|axis| axis.tag == tag)
    };
    // SAFETY: guaranteed by the caller.
    unsafe { store(with_face(face, None, get), axis) }
}

/// @brief Sets a variation axis coordinate.
///
/// This is the only mutable function in the library.
/// We can simplify the API a lot by storing the variable coordinates
/// in the face object itself.
///
/// This function is reentrant.
///
/// Since coordinates are stored on the stack, we allow only 64 of them.
/// A face with more axes cannot be varied and this function always fails.
///
/// The value is clamped to the range of the axis. A NaN or an infinity selects the default one.
///
/// @return `false` when face is not variable, doesn't have such axis or has too many of them.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
/// No other function may be using this face at the same time.
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_set_variation(face: *mut ttfp_face, axis: Tag, value: f32) -> bool {
    // SAFETY: guaranteed by the caller.
    match unsafe { face.cast::<Face>().as_mut() } {
        Some(face) => catch(false, || face.set_variation(axis, value).is_some()),
        None => false,
    }
}

/// @brief Returns the current normalized variation coordinates.
///
/// Values are represented as f2.14, in the same order as the axes.
///
/// The array has #ttfp_get_variation_coordinates_count elements. Do not use
/// #ttfp_get_variation_axes_count for this: a face can have more axes than coordinates.
///
/// The pointer is valid for as long as the face is. The values are updated
/// by #ttfp_set_variation.
///
/// @return A pointer to the first coordinate. Must not be dereferenced when there are none.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_variation_coordinates(face: *const ttfp_face) -> *const i16 {
    let get = |face: &Face| face.variation_coordinates().as_ptr().cast();
    // SAFETY: guaranteed by the caller. `NormalizedCoordinate` is a transparent `i16`.
    unsafe { with_face(face, std::ptr::null(), get) }
}

/// @brief Returns the number of elements in the #ttfp_get_variation_coordinates array.
///
/// It isn't always the same as #ttfp_get_variation_axes_count: at most 64 coordinates are stored,
/// while a font can have any number of axes.
///
/// @return 0 when face is not variable.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_get_variation_coordinates_count(face: *const ttfp_face) -> u16 {
    let get = |face: &Face| face.variation_coordinates().len() as u16;
    // SAFETY: guaranteed by the caller.
    unsafe { with_face(face, 0, get) }
}

/// @brief Checks that face has non-default variation coordinates.
///
/// # Safety
///
/// `face` must be valid, see the [module documentation](self#safety).
#[cfg(feature = "variable-fonts")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ttfp_has_non_default_variation_coordinates(
    face: *const ttfp_face,
) -> bool {
    // SAFETY: guaranteed by the caller.
    unsafe {
        with_face(face, false, |face| {
            face.has_non_default_variation_coordinates()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};

    #[test]
    fn sizes() {
        assert_eq!(std::mem::size_of::<ttf_parser::Rect>(), 8);
        assert_eq!(std::mem::size_of::<ttf_parser::LineMetrics>(), 4);
        assert_eq!(std::mem::size_of::<ttf_parser::ScriptMetrics>(), 8);
    }

    /// Face storage and the font data the face refers to.
    struct TestFace {
        // `u64` provides the required alignment. A `Vec<u8>` does not.
        face: Vec<u64>,
        _data: Vec<u8>,
    }

    impl TestFace {
        fn new(data: Vec<u8>) -> Self {
            assert!(align_of::<Face>() <= align_of::<u64>());
            let mut face = vec![0u64; ttfp_face_size_of().div_ceil(8)];
            let ptr = face.as_mut_ptr().cast();
            assert!(unsafe { ttfp_face_init(data.as_ptr().cast(), data.len(), 0, ptr) });
            TestFace { face, _data: data }
        }

        fn ptr(&mut self) -> *mut ttfp_face {
            self.face.as_mut_ptr().cast()
        }
    }

    // A glyph name longer than the 256-byte output buffer must return `false`
    // instead of indexing out of bounds (which aborts across `extern "C"`).
    // CFF String INDEX entries are uncapped, so this is reachable from a font.
    #[test]
    fn glyph_name_too_long_returns_false() {
        let get = |name_len: usize, glyph_id: u16| {
            let mut face = TestFace::new(build_cff_font_with_glyph_name(name_len));
            // The documented output buffer size.
            let mut name = [0xFFu8; 256];
            let ptr = name.as_mut_ptr().cast();
            unsafe { ttfp_get_glyph_name(face.ptr(), GlyphId(glyph_id), ptr) }
                .then(|| name.split(|b| *b == 0).next().unwrap().to_vec())
        };

        // Glyph 1 has a custom CFF name.
        assert_eq!(get(300, 1), None);
        assert_eq!(get(256, 1), None);
        assert_eq!(get(255, 1), Some(vec![b'A'; 255]));

        // Regression guard: a normal short name still works.
        assert_eq!(get(300, 0), Some(b".notdef".to_vec()));
    }

    #[test]
    fn panics_are_caught() {
        assert!(!catch(false, || panic!("this panic is expected")));
        assert!(catch(false, || true));
    }

    #[test]
    fn null_data_is_an_empty_font() {
        let mut face = vec![0u64; ttfp_face_size_of().div_ceil(8)];
        let face = face.as_mut_ptr().cast();
        for len in [0, 1, 100, usize::MAX] {
            unsafe {
                assert_eq!(ttfp_fonts_in_collection(null(), len), -1);
                assert!(!ttfp_face_init(null(), len, 0, face));
            }
        }
        // Not NULL, but there is nothing to read.
        let dangling = std::ptr::dangling();
        unsafe {
            assert_eq!(ttfp_fonts_in_collection(dangling, 0), -1);
            assert!(!ttfp_face_init(dangling, 0, 0, face));
        }
    }

    #[test]
    fn face_storage_is_validated() {
        let data = std::fs::read("../tests/fonts/demo.ttf").unwrap();
        let mut buf = vec![0u64; ttfp_face_size_of().div_ceil(8) + 1];
        let face = buf.as_mut_ptr().cast::<c_void>();
        let init = |face| unsafe { ttfp_face_init(data.as_ptr().cast(), data.len(), 0, face) };

        assert!(init(face));
        assert!(!init(null_mut()));
        // Not aligned.
        assert!(!init(face.wrapping_byte_add(1)));
        assert!(!init(face.wrapping_byte_add(4)));
    }

    #[test]
    fn null_arguments() {
        let data = std::fs::read("../benches/fonts/SourceSansPro-Regular.ttf").unwrap();
        let mut face = TestFace::new(data);
        let face = face.ptr();
        unsafe {
            assert_eq!(ttfp_get_number_of_glyphs(null()), 0);
            assert_eq!(ttfp_get_weight(null()), 400);
            assert_eq!(ttfp_get_width(null()), 5);
            assert_eq!(ttfp_get_glyph_index(null(), 65), 0);
            assert_eq!(ttfp_get_global_bounding_box(null()).x_max, 0);

            assert_ne!(ttfp_get_number_of_glyphs(face), 0);
            assert!(ttfp_get_name_records_count(face) > 0);
            assert!(!ttfp_get_name_record(face, 0, null_mut()));
            assert!(!ttfp_get_name_record_string(face, 0, null_mut(), 0));
            let mut record = std::mem::zeroed::<ttfp_name_record>();
            assert!(ttfp_get_name_record(face, 0, &mut record));
            let len = usize::from(record.name_size);
            assert!(!ttfp_get_name_record_string(face, 0, null_mut(), len));
            let mut name = vec![0; len];
            assert!(ttfp_get_name_record_string(face, 0, name.as_mut_ptr(), len));

            assert!(!ttfp_get_glyph_name(face, GlyphId(0), null_mut()));
            assert!(!ttfp_get_glyph_bbox(face, GlyphId(1), null_mut()));
            assert!(!ttfp_get_underline_metrics(face, null_mut()));
            assert!(!ttfp_get_glyph_svg_image(
                face,
                GlyphId(1),
                null_mut(),
                null_mut()
            ));
        }
    }

    #[cfg(feature = "variable-fonts")]
    #[test]
    fn number_of_variation_coordinates() {
        let axis = Tag::from_bytes(b"ax00");
        for (axes, coordinates) in [(0, 0), (1, 1), (64, 64), (65, 64), (1000, 64)] {
            let mut face = TestFace::new(build_variable_font(axes));
            let face = face.ptr();
            unsafe {
                assert_eq!(ttfp_get_variation_axes_count(face), axes);
                assert_eq!(ttfp_get_variation_coordinates_count(face), coordinates);
                assert_eq!(ttfp_set_variation(face, axis, 1.0), axes > 0 && axes <= 64);

                let ptr = ttfp_get_variation_coordinates(face);
                assert!(!ptr.is_null());
                let values = std::slice::from_raw_parts(ptr, usize::from(coordinates));
                if axes > 0 && axes <= 64 {
                    assert_eq!(values[0], 16384);
                }
                assert!(values.iter().skip(1).all(|v| *v == 0));
            }
        }

        unsafe {
            assert_eq!(ttfp_get_variation_coordinates_count(null()), 0);
            assert!(ttfp_get_variation_coordinates(null()).is_null());
            assert!(!ttfp_set_variation(null_mut(), axis, 1.0));
        }
    }

    #[cfg(feature = "variable-fonts")]
    fn build_variable_font(axes: u16) -> Vec<u8> {
        let mut fvar = Vec::new();
        for v in [1, 0, 16, 2, axes, 20, 0, 0] {
            fvar.extend_from_slice(&u16::to_be_bytes(v));
        }
        for i in 0..axes {
            let digit = |n: u16| b'0' + (n % 10) as u8;
            fvar.extend_from_slice(&[b'a', b'x', digit(i / 10), digit(i)]);
            // Collisions don't matter: only the first axis is varied, and just in small fonts.
            fvar.extend_from_slice(&[0; 8]); // min, default
            fvar.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // max
            fvar.extend_from_slice(&[0; 4]); // flags, name ID
        }

        let mut head = vec![0; 54];
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = vec![0; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let maxp = vec![0, 0, 0x50, 0, 0, 1];

        let mut font = vec![0, 1, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0];
        let mut body = Vec::new();
        for (tag, data) in [
            (b"fvar", fvar),
            (b"head", head),
            (b"hhea", hhea),
            (b"maxp", maxp),
        ] {
            font.extend_from_slice(tag);
            font.extend_from_slice(&[0; 4]); // checksum
            font.extend_from_slice(&(12 + 4 * 16 + body.len() as u32).to_be_bytes());
            font.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend(data);
            body.resize(body.len().next_multiple_of(4), 0);
        }
        font.extend(body);
        font
    }

    /// Builds a minimal, valid OTF (SFNT/OTTO) with `head`, `hhea`, `maxp` and a
    /// CFF table whose glyph 1 is mapped (charset format 0) to a String INDEX
    /// entry of `name_len` ASCII bytes. Used to reach a CFF glyph name longer
    /// than 255 bytes, which no `post`-table font can produce.
    fn build_cff_font_with_glyph_name(name_len: usize) -> Vec<u8> {
        // CFF DICT integer operand encoding (only the cases we need).
        fn cff_int(val: i32) -> Vec<u8> {
            if (-107..=107).contains(&val) {
                vec![(val + 139) as u8]
            } else if (108..=1131).contains(&val) {
                let n = val - 108;
                vec![((n >> 8) + 247) as u8, (n & 0xFF) as u8]
            } else {
                let mut v = vec![28];
                v.extend_from_slice(&(val as i16).to_be_bytes());
                v
            }
        }

        // --- CFF table ---
        let charset_off = (26 + name_len) as i32;
        let charstr_off = (29 + name_len) as i32;
        let mut charset_enc = cff_int(charset_off);
        charset_enc.push(15); // charset operator
        let mut charstr_enc = cff_int(charstr_off);
        charstr_enc.push(17); // CharStrings operator
        let dict_len = charset_enc.len() + charstr_enc.len();

        let mut cff = Vec::new();
        cff.extend_from_slice(&[1, 0, 4, 0]); // header
        cff.extend_from_slice(&[0, 0]); // Name INDEX (empty)
        // Top DICT INDEX (1 entry)
        cff.extend_from_slice(&1u16.to_be_bytes());
        cff.push(1); // offSize
        cff.push(1); // offset[0]
        cff.push((1 + dict_len) as u8); // offset[1]
        cff.extend_from_slice(&charset_enc);
        cff.extend_from_slice(&charstr_enc);
        // String INDEX: 1 entry of `name_len` 'A' bytes
        cff.extend_from_slice(&1u16.to_be_bytes());
        cff.push(2); // offSize = 2
        cff.extend_from_slice(&1u16.to_be_bytes()); // offset[0]
        cff.extend_from_slice(&((1 + name_len) as u16).to_be_bytes()); // offset[1]
        cff.extend(vec![b'A'; name_len]);
        // Global Subrs INDEX (empty)
        cff.extend_from_slice(&[0, 0]);
        // Charset: format 0, glyph 1 -> SID 391 (first custom string)
        assert_eq!(cff.len(), charset_off as usize);
        cff.push(0);
        cff.extend_from_slice(&391u16.to_be_bytes());
        // CharStrings INDEX: 2 glyphs, each a single `endchar`
        assert_eq!(cff.len(), charstr_off as usize);
        cff.extend_from_slice(&2u16.to_be_bytes());
        cff.push(1); // offSize
        cff.extend_from_slice(&[1, 2, 3]); // offsets
        cff.extend_from_slice(&[14, 14]); // endchar, endchar

        // --- head / hhea / maxp ---
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes()); // version
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes()); // magic
        head[18..20].copy_from_slice(&1000u16.to_be_bytes()); // unitsPerEm
        // indexToLocFormat / glyphDataFormat left 0.

        let mut hhea = vec![0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes()); // version
        hhea[34..36].copy_from_slice(&2u16.to_be_bytes()); // numberOfHMetrics

        let mut maxp = Vec::new();
        maxp.extend_from_slice(&0x0000_5000u32.to_be_bytes()); // version 0.5 (CFF)
        maxp.extend_from_slice(&2u16.to_be_bytes()); // numGlyphs

        // --- assemble SFNT ---
        let header_size = 12 + 4 * 16;
        let pad = |len: usize| (4 - (len % 4)) % 4;
        let head_off = header_size;
        let hhea_off = head_off + head.len() + pad(head.len());
        let maxp_off = hhea_off + hhea.len() + pad(hhea.len());
        let cff_off = maxp_off + maxp.len() + pad(maxp.len());

        let mut font = Vec::new();
        font.extend_from_slice(&0x4F54_544Fu32.to_be_bytes()); // 'OTTO'
        font.extend_from_slice(&4u16.to_be_bytes()); // numTables
        font.extend_from_slice(&64u16.to_be_bytes()); // searchRange
        font.extend_from_slice(&2u16.to_be_bytes()); // entrySelector
        font.extend_from_slice(&0u16.to_be_bytes()); // rangeShift
        let record = |tag: &[u8; 4], off: usize, len: usize, f: &mut Vec<u8>| {
            f.extend_from_slice(tag);
            f.extend_from_slice(&0u32.to_be_bytes()); // checksum (unchecked)
            f.extend_from_slice(&(off as u32).to_be_bytes());
            f.extend_from_slice(&(len as u32).to_be_bytes());
        };
        record(b"CFF ", cff_off, cff.len(), &mut font);
        record(b"head", head_off, head.len(), &mut font);
        record(b"hhea", hhea_off, hhea.len(), &mut font);
        record(b"maxp", maxp_off, maxp.len(), &mut font);
        for (data, len) in [
            (&head, head.len()),
            (&hhea, hhea.len()),
            (&maxp, maxp.len()),
        ] {
            font.extend_from_slice(data);
            font.extend(vec![0; pad(len)]);
        }
        font.extend_from_slice(&cff);
        font
    }
}
