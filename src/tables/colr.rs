//! A [Color Table](
//! https://docs.microsoft.com/en-us/typography/opentype/spec/colr) implementation.

// NOTE: Parts of the implementation have been inspired by
// [skrifa](https://github.com/googlefonts/fontations/tree/main/skrifa).

#[cfg(feature = "variable-fonts")]
use crate::NormalizedCoordinate;
#[cfg(feature = "variable-fonts")]
use crate::delta_set::DeltaSetIndexMap;
use crate::parser::{F2DOT14, FromData, LazyArray16, Offset, Offset24, Offset32, Stream};
#[cfg(feature = "variable-fonts")]
use crate::var_store::ItemVariationStore;
use crate::{Fixed, LazyArray32, RectF, Transform, cpal};
use crate::{GlyphId, RgbaColor};

/// A [base glyph](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyph-and-layer-records).
#[derive(Clone, Copy, Debug)]
struct BaseGlyphRecord {
    glyph_id: GlyphId,
    first_layer_index: u16,
    num_layers: u16,
}

/// A [ClipBox](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyphlist-layerlist-and-cliplist).
pub type ClipBox = RectF;

/// A paint.
#[derive(Clone, Debug)]
pub enum Paint<'a> {
    /// A paint with a solid color.
    Solid(RgbaColor),
    /// A paint with a linear gradient.
    LinearGradient(LinearGradient<'a>),
    /// A paint with a radial gradient.
    RadialGradient(RadialGradient<'a>),
    /// A paint with a sweep gradient.
    SweepGradient(SweepGradient<'a>),
}

/// A [clip record](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyphlist-layerlist-and-cliplist).
#[derive(Clone, Copy, Debug)]
struct ClipRecord {
    /// The first glyph ID for the range covered by this record.
    pub start_glyph_id: GlyphId,
    /// The last glyph ID, *inclusive*, for the range covered by this record.
    pub end_glyph_id: GlyphId,
    /// The offset to the clip box.
    pub clip_box_offset: Offset24,
}

impl FromData for ClipRecord {
    const SIZE: usize = 7;

    fn parse(data: &[u8]) -> Option<Self> {
        let mut s = Stream::new(data);
        Some(ClipRecord {
            start_glyph_id: s.read::<GlyphId>()?,
            end_glyph_id: s.read::<GlyphId>()?,
            clip_box_offset: s.read::<Offset24>()?,
        })
    }
}

impl ClipRecord {
    /// Returns the glyphs range.
    pub fn glyphs_range(&self) -> core::ops::RangeInclusive<GlyphId> {
        self.start_glyph_id..=self.end_glyph_id
    }
}

/// A [clip list](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyphlist-layerlist-and-cliplist).
#[derive(Clone, Copy, Debug, Default)]
struct ClipList<'a> {
    data: &'a [u8],
    records: LazyArray32<'a, ClipRecord>,
}

impl<'a> ClipList<'a> {
    pub fn get(
        &self,
        index: u32,
        #[cfg(feature = "variable-fonts")] variation_data: &VariationData,
        #[cfg(feature = "variable-fonts")] coords: &[NormalizedCoordinate],
    ) -> Option<ClipBox> {
        let record = self.records.get(index)?;
        let offset = record.clip_box_offset.to_usize();
        self.data.get(offset..).and_then(|data| {
            let mut s = Stream::new(data);
            let format = s.read::<u8>()?;

            #[cfg(not(feature = "variable-fonts"))]
            let _ = format;
            #[cfg(not(feature = "variable-fonts"))]
            let deltas = [0.0, 0.0, 0.0, 0.0];
            #[cfg(feature = "variable-fonts")]
            let deltas = if format == 2 {
                let mut var_s = s.clone();
                var_s.advance(8);
                let var_index_base = var_s.read::<u32>()?;

                variation_data.read_deltas::<4>(var_index_base, coords)
            } else {
                [0.0, 0.0, 0.0, 0.0]
            };

            Some(ClipBox {
                x_min: s.read::<i16>()? as f32 + deltas[0],
                y_min: s.read::<i16>()? as f32 + deltas[1],
                x_max: s.read::<i16>()? as f32 + deltas[2],
                y_max: s.read::<i16>()? as f32 + deltas[3],
            })
        })
    }

    /// Returns a ClipBox by glyph ID.
    #[inline]
    pub fn find(
        &self,
        glyph_id: GlyphId,
        #[cfg(feature = "variable-fonts")] variation_data: &VariationData,
        #[cfg(feature = "variable-fonts")] coords: &[NormalizedCoordinate],
    ) -> Option<ClipBox> {
        let index = self
            .records
            .into_iter()
            .position(|v| v.glyphs_range().contains(&glyph_id))?;
        self.get(
            index as u32,
            #[cfg(feature = "variable-fonts")]
            variation_data,
            #[cfg(feature = "variable-fonts")]
            coords,
        )
    }
}

impl FromData for BaseGlyphRecord {
    const SIZE: usize = 6;

    fn parse(data: &[u8]) -> Option<Self> {
        let mut s = Stream::new(data);
        Some(Self {
            glyph_id: s.read::<GlyphId>()?,
            first_layer_index: s.read::<u16>()?,
            num_layers: s.read::<u16>()?,
        })
    }
}

/// A [layer](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyph-and-layer-records).
#[derive(Clone, Copy, Debug)]
struct LayerRecord {
    glyph_id: GlyphId,
    palette_index: u16,
}

impl FromData for LayerRecord {
    const SIZE: usize = 4;

    fn parse(data: &[u8]) -> Option<Self> {
        let mut s = Stream::new(data);
        Some(Self {
            glyph_id: s.read::<GlyphId>()?,
            palette_index: s.read::<u16>()?,
        })
    }
}

/// A [BaseGlyphPaintRecord](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyphlist-layerlist-and-cliplist).
#[derive(Clone, Copy, Debug)]
struct BaseGlyphPaintRecord {
    glyph_id: GlyphId,
    paint_table_offset: Offset32,
}

impl FromData for BaseGlyphPaintRecord {
    const SIZE: usize = 6;

    fn parse(data: &[u8]) -> Option<Self> {
        let mut s = Stream::new(data);
        Some(Self {
            glyph_id: s.read::<GlyphId>()?,
            paint_table_offset: s.read::<Offset32>()?,
        })
    }
}

/// A [gradient extend](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyphlist-layerlist-and-cliplist).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientExtend {
    /// The `Pad` gradient extend mode.
    Pad,
    /// The `Repeat` gradient extend mode.
    Repeat,
    /// The `Reflect` gradient extend mode.
    Reflect,
}

impl FromData for GradientExtend {
    const SIZE: usize = 1;

    fn parse(data: &[u8]) -> Option<Self> {
        match data[0] {
            0 => Some(Self::Pad),
            1 => Some(Self::Repeat),
            2 => Some(Self::Reflect),
            _ => None,
        }
    }
}

/// A [color stop](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#color-references-colorstop-and-colorline).
#[derive(Clone, Copy, Debug)]
struct ColorStopRaw {
    stop_offset: F2DOT14,
    palette_index: u16,
    alpha: F2DOT14,
}

impl FromData for ColorStopRaw {
    const SIZE: usize = 6;

    fn parse(data: &[u8]) -> Option<Self> {
        let mut s = Stream::new(data);
        Some(Self {
            stop_offset: s.read::<F2DOT14>()?,
            palette_index: s.read::<u16>()?,
            alpha: s.read::<F2DOT14>()?,
        })
    }
}

/// A [var color stop](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#color-references-colorstop-and-colorline).
#[cfg(feature = "variable-fonts")]
#[derive(Clone, Copy, Debug)]
struct VarColorStopRaw {
    stop_offset: F2DOT14,
    palette_index: u16,
    alpha: F2DOT14,
    var_index_base: u32,
}

#[cfg(feature = "variable-fonts")]
impl FromData for VarColorStopRaw {
    const SIZE: usize = 10;

    fn parse(data: &[u8]) -> Option<Self> {
        let mut s = Stream::new(data);
        Some(Self {
            stop_offset: s.read::<F2DOT14>()?,
            palette_index: s.read::<u16>()?,
            alpha: s.read::<F2DOT14>()?,
            var_index_base: s.read::<u32>()?,
        })
    }
}

#[derive(Clone)]
struct NonVarColorLine<'a> {
    extend: GradientExtend,
    colors: LazyArray16<'a, ColorStopRaw>,
    palettes: cpal::Table<'a>,
    foreground_color: RgbaColor,
}

impl NonVarColorLine<'_> {
    // TODO: Color stops should be sorted, but hard to do without allocations
    fn get(&self, palette: u16, index: u16) -> Option<ColorStop> {
        let info = self.colors.get(index)?;

        let mut color = if info.palette_index == u16::MAX {
            self.foreground_color
        } else {
            self.palettes.get(palette, info.palette_index)?
        };

        color.apply_alpha(info.alpha.to_f32());
        Some(ColorStop {
            stop_offset: info.stop_offset.to_f32(),
            color,
        })
    }
}

#[cfg(feature = "variable-fonts")]
impl VarColorLine<'_> {
    // TODO: Color stops should be sorted, but hard to do without allocations
    fn get(
        &self,
        palette: u16,
        index: u16,
        #[cfg(feature = "variable-fonts")] variation_data: VariationData,
        #[cfg(feature = "variable-fonts")] coordinates: &[NormalizedCoordinate],
    ) -> Option<ColorStop> {
        let info = self.colors.get(index)?;

        let mut color = if info.palette_index == u16::MAX {
            self.foreground_color
        } else {
            self.palettes.get(palette, info.palette_index)?
        };

        let deltas = variation_data.read_deltas::<2>(info.var_index_base, coordinates);
        let stop_offset = info.stop_offset.apply_float_delta(deltas[0]);
        color.apply_alpha(info.alpha.apply_float_delta(deltas[1]));

        Some(ColorStop { stop_offset, color })
    }
}

#[cfg(feature = "variable-fonts")]
#[derive(Clone)]
struct VarColorLine<'a> {
    extend: GradientExtend,
    colors: LazyArray16<'a, VarColorStopRaw>,
    palettes: cpal::Table<'a>,
    foreground_color: RgbaColor,
}

#[derive(Clone)]
enum ColorLine<'a> {
    #[cfg(feature = "variable-fonts")]
    VarColorLine(VarColorLine<'a>),
    NonVarColorLine(NonVarColorLine<'a>),
}

/// A [gradient extend](
/// https://learn.microsoft.com/en-us/typography/opentype/spec/colr#baseglyphlist-layerlist-and-cliplist).
#[derive(Clone, Copy, Debug)]
pub struct ColorStop {
    /// The offset of the color stop.
    pub stop_offset: f32,
    /// The color of the color stop.
    pub color: RgbaColor,
}

/// A [linear gradient](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#formats-4-and-5-paintlineargradient-paintvarlineargradient)
#[derive(Clone)]
pub struct LinearGradient<'a> {
    /// The `x0` value.
    pub x0: f32,
    /// The `y0` value.
    pub y0: f32,
    /// The `x1` value.
    pub x1: f32,
    /// The `y1` value.
    pub y1: f32,
    /// The `x2` value.
    pub x2: f32,
    /// The `y2` value.
    pub y2: f32,
    /// The extend.
    pub extend: GradientExtend,
    #[cfg(feature = "variable-fonts")]
    variation_data: VariationData<'a>,
    color_line: ColorLine<'a>,
}

impl<'a> core::fmt::Debug for LinearGradient<'a> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LinearGradient")
            .field("x0", &self.x0)
            .field("y0", &self.y0)
            .field("x1", &self.x1)
            .field("y1", &self.y1)
            .field("x2", &self.x2)
            .field("y2", &self.y2)
            .field("extend", &self.extend)
            .field(
                "stops",
                &self.stops(
                    0,
                    #[cfg(feature = "variable-fonts")]
                    &[],
                ),
            )
            .finish()
    }
}

impl<'a> LinearGradient<'a> {
    /// Returns an iterator over the stops of the linear gradient. Stops need to be sorted
    /// manually by the caller.
    pub fn stops<'b>(
        &'b self,
        palette: u16,
        #[cfg(feature = "variable-fonts")] coords: &'b [NormalizedCoordinate],
    ) -> GradientStopsIter<'a, 'b> {
        GradientStopsIter {
            color_line: &self.color_line,
            palette,
            index: 0,
            #[cfg(feature = "variable-fonts")]
            variation_data: self.variation_data,
            #[cfg(feature = "variable-fonts")]
            coords,
        }
    }
}

/// A [radial gradient](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#formats-6-and-7-paintradialgradient-paintvarradialgradient)
#[derive(Clone)]
pub struct RadialGradient<'a> {
    /// The `x0` value.
    pub x0: f32,
    /// The `y0` value.
    pub y0: f32,
    /// The `r0` value.
    pub r0: f32,
    /// The `r1` value.
    pub r1: f32,
    /// The `x1` value.
    pub x1: f32,
    /// The `y1` value.
    pub y1: f32,
    /// The extend.
    pub extend: GradientExtend,
    #[cfg(feature = "variable-fonts")]
    variation_data: VariationData<'a>,
    color_line: ColorLine<'a>,
}

impl<'a> core::fmt::Debug for RadialGradient<'a> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RadialGradient")
            .field("x0", &self.x0)
            .field("y0", &self.y0)
            .field("r0", &self.r0)
            .field("r1", &self.r1)
            .field("x1", &self.x1)
            .field("y1", &self.y1)
            .field("extend", &self.extend)
            .field(
                "stops",
                &self.stops(
                    0,
                    #[cfg(feature = "variable-fonts")]
                    &[],
                ),
            )
            .finish()
    }
}

impl<'a> RadialGradient<'a> {
    /// Returns an iterator over the stops of the radial gradient. Stops need to be sorted
    /// manually by the caller.
    pub fn stops<'b>(
        &'b self,
        palette: u16,
        #[cfg(feature = "variable-fonts")] coords: &'a [NormalizedCoordinate],
    ) -> GradientStopsIter<'a, 'b> {
        GradientStopsIter {
            color_line: &self.color_line,
            palette,
            index: 0,
            #[cfg(feature = "variable-fonts")]
            variation_data: self.variation_data,
            #[cfg(feature = "variable-fonts")]
            coords,
        }
    }
}

/// A [sweep gradient](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#formats-8-and-9-paintsweepgradient-paintvarsweepgradient)
#[derive(Clone)]
pub struct SweepGradient<'a> {
    /// The x of the center.
    pub center_x: f32,
    /// The y of the center.
    pub center_y: f32,
    /// The start angle.
    pub start_angle: f32,
    /// The end angle.
    pub end_angle: f32,
    /// The extend.
    pub extend: GradientExtend,
    #[cfg(feature = "variable-fonts")]
    variation_data: VariationData<'a>,
    color_line: ColorLine<'a>,
}

impl<'a> core::fmt::Debug for SweepGradient<'a> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SweepGradient")
            .field("center_x", &self.center_x)
            .field("center_y", &self.center_y)
            .field("start_angle", &self.start_angle)
            .field("end_angle", &self.end_angle)
            .field("extend", &self.extend)
            .field(
                "stops",
                &self.stops(
                    0,
                    #[cfg(feature = "variable-fonts")]
                    &[],
                ),
            )
            .finish()
    }
}

impl<'a> SweepGradient<'a> {
    // TODO: Make API nicer so that variable coordinates don't
    // need to be passed by the caller (same for radial and linear gradient)
    /// Returns an iterator over the stops of the sweep gradient. Stops need to be sorted
    /// manually by the caller.
    pub fn stops<'b>(
        &'b self,
        palette: u16,
        #[cfg(feature = "variable-fonts")] coords: &'a [NormalizedCoordinate],
    ) -> GradientStopsIter<'a, 'b> {
        GradientStopsIter {
            color_line: &self.color_line,
            palette,
            index: 0,
            #[cfg(feature = "variable-fonts")]
            variation_data: self.variation_data,
            #[cfg(feature = "variable-fonts")]
            coords,
        }
    }
}

/// An iterator over stops of a gradient.
#[derive(Clone, Copy)]
pub struct GradientStopsIter<'a, 'b> {
    color_line: &'b ColorLine<'a>,
    palette: u16,
    index: u16,
    #[cfg(feature = "variable-fonts")]
    variation_data: VariationData<'a>,
    #[cfg(feature = "variable-fonts")]
    coords: &'b [NormalizedCoordinate],
}

impl Iterator for GradientStopsIter<'_, '_> {
    type Item = ColorStop;

    fn next(&mut self) -> Option<Self::Item> {
        let len = match self.color_line {
            #[cfg(feature = "variable-fonts")]
            ColorLine::VarColorLine(vcl) => vcl.colors.len(),
            ColorLine::NonVarColorLine(nvcl) => nvcl.colors.len(),
        };

        if self.index == len {
            return None;
        }

        let index = self.index;
        self.index = self.index.checked_add(1)?;

        match self.color_line {
            #[cfg(feature = "variable-fonts")]
            ColorLine::VarColorLine(vcl) => {
                vcl.get(self.palette, index, self.variation_data, self.coords)
            }
            ColorLine::NonVarColorLine(nvcl) => nvcl.get(self.palette, index),
        }
    }
}

impl core::fmt::Debug for GradientStopsIter<'_, '_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(*self).finish()
    }
}

/// A [composite mode](https://learn.microsoft.com/en-us/typography/opentype/spec/colr#format-32-paintcomposite)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CompositeMode {
    /// The composite mode 'Clear'.
    Clear,
    /// The composite mode 'Source'.
    Source,
    /// The composite mode 'Destination'.
    Destination,
    /// The composite mode 'SourceOver'.
    SourceOver,
    /// The composite mode 'DestinationOver'.
    DestinationOver,
    /// The composite mode 'SourceIn'.
    SourceIn,
    /// The composite mode 'DestinationIn'.
    DestinationIn,
    /// The composite mode 'SourceOut'.
    SourceOut,
    /// The composite mode 'DestinationOut'.
    DestinationOut,
    /// The composite mode 'SourceAtop'.
    SourceAtop,
    /// The composite mode 'DestinationAtop'.
    DestinationAtop,
    /// The composite mode 'Xor'.
    Xor,
    /// The composite mode 'Plus'.
    Plus,
    /// The composite mode 'Screen'.
    Screen,
    /// The composite mode 'Overlay'.
    Overlay,
    /// The composite mode 'Darken'.
    Darken,
    /// The composite mode 'Lighten'.
    Lighten,
    /// The composite mode 'ColorDodge'.
    ColorDodge,
    /// The composite mode 'ColorBurn'.
    ColorBurn,
    /// The composite mode 'HardLight'.
    HardLight,
    /// The composite mode 'SoftLight'.
    SoftLight,
    /// The composite mode 'Difference'.
    Difference,
    /// The composite mode 'Exclusion'.
    Exclusion,
    /// The composite mode 'Multiply'.
    Multiply,
    /// The composite mode 'Hue'.
    Hue,
    /// The composite mode 'Saturation'.
    Saturation,
    /// The composite mode 'Color'.
    Color,
    /// The composite mode 'Luminosity'.
    Luminosity,
}

impl FromData for CompositeMode {
    const SIZE: usize = 1;

    fn parse(data: &[u8]) -> Option<Self> {
        match data[0] {
            0 => Some(Self::Clear),
            1 => Some(Self::Source),
            2 => Some(Self::Destination),
            3 => Some(Self::SourceOver),
            4 => Some(Self::DestinationOver),
            5 => Some(Self::SourceIn),
            6 => Some(Self::DestinationIn),
            7 => Some(Self::SourceOut),
            8 => Some(Self::DestinationOut),
            9 => Some(Self::SourceAtop),
            10 => Some(Self::DestinationAtop),
            11 => Some(Self::Xor),
            12 => Some(Self::Plus),
            13 => Some(Self::Screen),
            14 => Some(Self::Overlay),
            15 => Some(Self::Darken),
            16 => Some(Self::Lighten),
            17 => Some(Self::ColorDodge),
            18 => Some(Self::ColorBurn),
            19 => Some(Self::HardLight),
            20 => Some(Self::SoftLight),
            21 => Some(Self::Difference),
            22 => Some(Self::Exclusion),
            23 => Some(Self::Multiply),
            24 => Some(Self::Hue),
            25 => Some(Self::Saturation),
            26 => Some(Self::Color),
            27 => Some(Self::Luminosity),
            _ => None,
        }
    }
}

/// A trait for color glyph painting.
///
/// See [COLR](https://learn.microsoft.com/en-us/typography/opentype/spec/colr) for details.
pub trait Painter<'a> {
    /// Outline a glyph and store it.
    fn outline_glyph(&mut self, glyph_id: GlyphId);
    /// Paint the stored outline using the provided color.
    fn paint(&mut self, paint: Paint<'a>);

    /// Push a new clip path using the currently stored outline.
    fn push_clip(&mut self);

    /// Push a new clip path using the clip box.
    fn push_clip_box(&mut self, clipbox: ClipBox);
    /// Pop the last clip path.
    fn pop_clip(&mut self);

    /// Push a new layer with the given composite mode.
    fn push_layer(&mut self, mode: CompositeMode);
    /// Pop the last layer.
    fn pop_layer(&mut self);
    /// Push a transform.
    fn push_transform(&mut self, transform: Transform);
    /// Pop the last transform.
    fn pop_transform(&mut self);
}

/// A [Color Table](
/// https://docs.microsoft.com/en-us/typography/opentype/spec/colr).
///
/// Currently, only version 0 is supported.
#[derive(Clone, Copy, Debug)]
pub struct Table<'a> {
    pub(crate) palettes: cpal::Table<'a>,
    data: &'a [u8],
    version: u8,
    // v0
    base_glyphs: LazyArray16<'a, BaseGlyphRecord>,
    layers: LazyArray16<'a, LayerRecord>,
    // v1
    base_glyph_paints_offset: Offset32,
    base_glyph_paints: LazyArray32<'a, BaseGlyphPaintRecord>,
    layer_paint_offsets_offset: Offset32,
    layer_paint_offsets: LazyArray32<'a, Offset32>,
    clip_list_offsets_offset: Offset32,
    clip_list: ClipList<'a>,
    #[cfg(feature = "variable-fonts")]
    var_index_map: Option<DeltaSetIndexMap<'a>>,
    #[cfg(feature = "variable-fonts")]
    item_variation_store: Option<ItemVariationStore<'a>>,
}

impl<'a> Table<'a> {
    /// Parses a table from raw data.
    pub fn parse(palettes: cpal::Table<'a>, data: &'a [u8]) -> Option<Self> {
        let mut s = Stream::new(data);

        let version = s.read::<u16>()?;
        if version > 1 {
            return None;
        }

        let num_base_glyphs = s.read::<u16>()?;
        let base_glyphs_offset = s.read::<Offset32>()?;
        let layers_offset = s.read::<Offset32>()?;
        let num_layers = s.read::<u16>()?;

        let base_glyphs = Stream::new_at(data, base_glyphs_offset.to_usize())?
            .read_array16::<BaseGlyphRecord>(num_base_glyphs)?;

        let layers = Stream::new_at(data, layers_offset.to_usize())?
            .read_array16::<LayerRecord>(num_layers)?;

        let mut table = Self {
            version: version as u8,
            data,
            palettes,
            base_glyphs,
            layers,
            base_glyph_paints_offset: Offset32(0), // the actual value doesn't matter
            base_glyph_paints: LazyArray32::default(),
            layer_paint_offsets_offset: Offset32(0),
            layer_paint_offsets: LazyArray32::default(),
            clip_list_offsets_offset: Offset32(0),
            clip_list: ClipList::default(),
            #[cfg(feature = "variable-fonts")]
            item_variation_store: None,
            #[cfg(feature = "variable-fonts")]
            var_index_map: None,
        };

        if version == 0 {
            return Some(table);
        }

        table.base_glyph_paints_offset = s.read::<Offset32>()?;
        let layer_list_offset = s.read::<Option<Offset32>>()?;
        let clip_list_offset = s.read::<Option<Offset32>>()?;
        #[cfg(feature = "variable-fonts")]
        let var_index_map_offset = s.read::<Option<Offset32>>()?;
        #[cfg(feature = "variable-fonts")]
        let item_variation_offset = s.read::<Option<Offset32>>()?;

        {
            let mut s = Stream::new_at(data, table.base_glyph_paints_offset.to_usize())?;
            let count = s.read::<u32>()?;
            table.base_glyph_paints = s.read_array32::<BaseGlyphPaintRecord>(count)?;
        }

        if let Some(offset) = layer_list_offset {
            table.layer_paint_offsets_offset = offset;
            let mut s = Stream::new_at(data, offset.to_usize())?;
            let count = s.read::<u32>()?;
            table.layer_paint_offsets = s.read_array32::<Offset32>(count)?;
        }

        if let Some(offset) = clip_list_offset {
            table.clip_list_offsets_offset = offset;
            let clip_data = data.get(offset.to_usize()..)?;
            let mut s = Stream::new(clip_data);
            s.skip::<u8>(); // Format
            let count = s.read::<u32>()?;
            table.clip_list = ClipList {
                data: clip_data,
                records: s.read_array32::<ClipRecord>(count)?,
            };
        }

        #[cfg(feature = "variable-fonts")]
        {
            if let Some(offset) = item_variation_offset {
                let item_var_data = data.get(offset.to_usize()..)?;
                let s = Stream::new(item_var_data);
                let var_store = ItemVariationStore::parse(s)?;
                table.item_variation_store = Some(var_store);
            }
        }

        #[cfg(feature = "variable-fonts")]
        {
            if let Some(offset) = var_index_map_offset {
                let var_index_map_data = data.get(offset.to_usize()..)?;
                let var_index_map = DeltaSetIndexMap::new(var_index_map_data);
                table.var_index_map = Some(var_index_map);
            }
        }

        Some(table)
    }

    /// Returns `true` if the current table has version 0.
    ///
    /// A simple table can only emit `outline_glyph`, `paint`, `push_clip`, and
    /// `pop_clip` [`Painter`] methods.
    pub fn is_simple(&self) -> bool {
        self.version == 0
    }

    fn get_v0(&self, glyph_id: GlyphId) -> Option<BaseGlyphRecord> {
        self.base_glyphs
            .binary_search_by(|base| base.glyph_id.cmp(&glyph_id))
            .map(|v| v.1)
    }

    fn get_v1(&self, glyph_id: GlyphId) -> Option<BaseGlyphPaintRecord> {
        self.base_glyph_paints
            .binary_search_by(|base| base.glyph_id.cmp(&glyph_id))
            .map(|v| v.1)
    }

    #[cfg(feature = "variable-fonts")]
    fn variation_data(&self) -> VariationData<'a> {
        VariationData {
            variation_store: self.item_variation_store,
            delta_map: self.var_index_map,
        }
    }

    /// Whether the table contains a definition for the given glyph.
    pub fn contains(&self, glyph_id: GlyphId) -> bool {
        self.get_v1(glyph_id).is_some() || self.get_v0(glyph_id).is_some()
    }

    /// Returns the clip box for a glyph.
    pub fn clip_box(
        &self,
        glyph_id: GlyphId,
        #[cfg(feature = "variable-fonts")] coords: &[NormalizedCoordinate],
    ) -> Option<ClipBox> {
        self.clip_list.find(
            glyph_id,
            #[cfg(feature = "variable-fonts")]
            &self.variation_data(),
            #[cfg(feature = "variable-fonts")]
            coords,
        )
    }

    // This method should only be called from outside, not from within `colr.rs`.
    // From inside, you always should call paint_impl, so that the recursion stack can
    // be passed on and any kind of recursion can be prevented.
    /// Paints the color glyph.
    pub fn paint(
        &self,
        glyph_id: GlyphId,
        palette: u16,
        painter: &mut dyn Painter<'a>,
        #[cfg(feature = "variable-fonts")] coords: &[NormalizedCoordinate],
        foreground_color: RgbaColor,
    ) -> Option<()> {
        let mut stack = RecursionStack::new();
        #[cfg(not(feature = "variable-fonts"))]
        let coords = ();
        let result = self.paint_impl(
            glyph_id,
            palette,
            painter,
            &mut stack,
            coords,
            foreground_color,
        );

        // Malformed parts of a paint graph are skipped, but when a limit was hit, the image was
        // cut off at an arbitrary point. ~keep
        if stack.exceeded { None } else { result }
    }

    fn paint_impl(
        &self,
        glyph_id: GlyphId,
        palette: u16,
        painter: &mut dyn Painter<'a>,
        stack: &mut RecursionStack,
        coords: Coords,
        foreground_color: RgbaColor,
    ) -> Option<()> {
        if let Some(base) = self.get_v1(glyph_id) {
            self.paint_v1(base, palette, painter, stack, coords, foreground_color)
        } else if let Some(base) = self.get_v0(glyph_id) {
            self.paint_v0(base, palette, painter, stack, foreground_color)
        } else {
            None
        }
    }

    fn paint_v0(
        &self,
        base: BaseGlyphRecord,
        palette: u16,
        painter: &mut dyn Painter,
        stack: &mut RecursionStack,
        foreground_color: RgbaColor,
    ) -> Option<()> {
        let start = base.first_layer_index;
        let end = start.checked_add(base.num_layers)?;
        let layers = self.layers.slice(start..end)?;

        for layer in layers {
            // A v1 paint graph can refer to v0 glyphs, each of which can have 65535 layers.
            stack.visit()?;

            // Must be resolved before calling the painter. Otherwise, an invalid palette index
            // would leave us with a clip path that nobody pops. ~keep
            let color = if layer.palette_index == 0xFFFF {
                // A special case.
                foreground_color
            } else {
                self.palettes.get(palette, layer.palette_index)?
            };

            painter.outline_glyph(layer.glyph_id);
            painter.push_clip();
            painter.paint(Paint::Solid(color));
            painter.pop_clip();
        }

        Some(())
    }

    fn paint_v1(
        &self,
        base: BaseGlyphPaintRecord,
        palette: u16,
        painter: &mut dyn Painter<'a>,
        stack: &mut RecursionStack,
        coords: Coords,
        foreground_color: RgbaColor,
    ) -> Option<()> {
        // `clip_box` is a linear search. And its result can be variable.
        stack.spend(self.clip_list.records.len())?;
        self.spend_deltas(4, coords, stack)?;
        let clip_box = self.clip_box(
            base.glyph_id,
            #[cfg(feature = "variable-fonts")]
            coords,
        );
        if let Some(clip_box) = clip_box {
            painter.push_clip_box(clip_box);
        }

        self.parse_paint(
            add_offset(
                self.base_glyph_paints_offset.to_usize(),
                base.paint_table_offset,
            ),
            palette,
            painter,
            stack,
            coords,
            foreground_color,
        );

        if clip_box.is_some() {
            painter.pop_clip();
        }

        Some(())
    }

    // This is the recursive part. Its stack frame, and the ones of `paint_impl` and `paint_v1`,
    // are multiplied by the depth of a paint graph. So everything that parses paints is in
    // separate functions that return before the recursion. ~keep
    fn parse_paint(
        &self,
        offset: usize,
        palette: u16,
        painter: &mut dyn Painter<'a>,
        stack: &mut RecursionStack,
        coords: Coords,
        foreground_color: RgbaColor,
    ) -> Option<()> {
        // Charged before any other bail-out. Seeking, reading the format and the cycle check all
        // cost real work, so a graph whose nodes mostly point back at an ancestor would otherwise
        // be traversed for free and the budget would bound 256x more work than it claims. ~keep
        stack.visit()?;

        // Too deep or a cycle.
        if stack.is_full() || stack.contains(offset) {
            return None;
        }

        let node = self.read_node(offset, palette, painter, stack, coords, foreground_color)?;
        if let Node::Leaf = node {
            return Some(());
        }

        stack.push(offset).ok()?;
        let paint = |offset, painter: &mut dyn Painter<'a>, stack: &mut RecursionStack| {
            self.parse_paint(offset, palette, painter, stack, coords, foreground_color);
        };

        match node {
            Node::Leaf => {}
            Node::Layers { first, count } => {
                for i in 0..u32::from(count) {
                    let paint_offset = first
                        .checked_add(i)
                        .and_then(|index| self.layer_paint_offsets.get(index));
                    match paint_offset {
                        Some(paint_offset) => paint(
                            add_offset(self.layer_paint_offsets_offset.to_usize(), paint_offset),
                            painter,
                            stack,
                        ),
                        None => break,
                    }
                }
            }
            Node::Glyph {
                glyph_id,
                paint_offset,
            } => {
                painter.outline_glyph(glyph_id);
                painter.push_clip();
                paint(paint_offset, painter, stack);
                painter.pop_clip();
            }
            Node::ColrGlyph(glyph_id) => {
                self.paint_impl(glyph_id, palette, painter, stack, coords, foreground_color);
            }
            Node::Transform {
                transform,
                center,
                paint_offset,
            } => {
                if let Some((x, y)) = center {
                    painter.push_transform(Transform::new_translate(x, y));
                }
                painter.push_transform(transform);
                if let Some((x, y)) = center {
                    painter.push_transform(Transform::new_translate(-x, -y));
                }

                paint(paint_offset, painter, stack);

                painter.pop_transform();
                if center.is_some() {
                    painter.pop_transform();
                    painter.pop_transform();
                }
            }
            Node::Composite {
                mode,
                source_offset,
                backdrop_offset,
            } => {
                painter.push_layer(CompositeMode::SourceOver);
                paint(backdrop_offset, painter, stack);
                painter.push_layer(mode);
                paint(source_offset, painter, stack);
                painter.pop_layer();
                painter.pop_layer();
            }
        }
        stack.pop();

        Some(())
    }

    /// Parses a paint table. A paint without children is sent to the painter as well.
    #[inline(never)]
    fn read_node(
        &self,
        offset: usize,
        palette: u16,
        painter: &mut dyn Painter<'a>,
        stack: &mut RecursionStack,
        coords: Coords,
        foreground_color: RgbaColor,
    ) -> Option<Node> {
        let mut s = Stream::new_at(self.data, offset)?;
        let format = s.read::<u8>()?;

        // Starting from 2 and except the last one, every even format is followed by its variable
        // version. It has the same fields and the base index of their deltas after them.
        let is_variable = matches!(format, 3 | 5 | 7 | 9 | 13..=31) && format % 2 == 1;
        if is_variable && !cfg!(feature = "variable-fonts") {
            return Some(Node::Leaf);
        }

        match format {
            1 => {
                // PaintColrLayers
                Some(Node::Layers {
                    count: s.read::<u8>()?,
                    first: s.read::<u32>()?,
                })
            }
            2 | 3 => {
                // PaintSolid, PaintVarSolid
                let deltas = self.read_deltas::<1>(is_variable, &s, 4, coords, stack)?;
                let palette_index = s.read::<u16>()?;
                let alpha = s.read::<F2DOT14>()?;

                let mut color = if palette_index == u16::MAX {
                    foreground_color
                } else {
                    self.palettes.get(palette, palette_index)?
                };

                color.apply_alpha(alpha.apply_float_delta(deltas[0]));
                painter.paint(Paint::Solid(color));
                Some(Node::Leaf)
            }
            4..=9 => {
                let color_line_offset = add_offset(offset, s.read::<Offset24>()?);
                let (color_line, extend) = self.read_color_line(
                    is_variable,
                    color_line_offset,
                    coords,
                    stack,
                    foreground_color,
                )?;
                let paint = match format {
                    4 | 5 => self.read_linear_gradient(
                        is_variable,
                        &mut s,
                        color_line,
                        extend,
                        coords,
                        stack,
                    )?,
                    6 | 7 => self.read_radial_gradient(
                        is_variable,
                        &mut s,
                        color_line,
                        extend,
                        coords,
                        stack,
                    )?,
                    _ => self.read_sweep_gradient(
                        is_variable,
                        &mut s,
                        color_line,
                        extend,
                        coords,
                        stack,
                    )?,
                };
                painter.paint(paint);
                Some(Node::Leaf)
            }
            10 => {
                // PaintGlyph
                Some(Node::Glyph {
                    paint_offset: add_offset(offset, s.read::<Offset24>()?),
                    glyph_id: s.read::<GlyphId>()?,
                })
            }
            11 => {
                // PaintColrGlyph
                Some(Node::ColrGlyph(s.read::<GlyphId>()?))
            }
            12..=31 => self.read_transform(format, is_variable, offset, &mut s, coords, stack),
            32 => {
                // PaintComposite
                Some(Node::Composite {
                    source_offset: add_offset(offset, s.read::<Offset24>()?),
                    mode: s.read::<CompositeMode>()?,
                    backdrop_offset: add_offset(offset, s.read::<Offset24>()?),
                })
            }
            _ => Some(Node::Leaf),
        }
    }

    /// Parses paints from PaintTransform to PaintVarSkewAroundCenter.
    #[inline(never)]
    fn read_transform(
        &self,
        format: u8,
        is_variable: bool,
        offset: usize,
        s: &mut Stream,
        coords: Coords,
        stack: &mut RecursionStack,
    ) -> Option<Node> {
        let paint_offset = add_offset(offset, s.read::<Offset24>()?);

        let (transform, center) = match format {
            12 | 13 => {
                // PaintTransform, PaintVarTransform
                let ts_offset = add_offset(offset, s.read::<Offset24>()?);
                let mut s = Stream::new_at(self.data, ts_offset)?;
                let deltas = self.read_deltas::<6>(is_variable, &s, 24, coords, stack)?;
                let transform = Transform {
                    a: s.read::<Fixed>()?.apply_float_delta(deltas[0]),
                    b: s.read::<Fixed>()?.apply_float_delta(deltas[1]),
                    c: s.read::<Fixed>()?.apply_float_delta(deltas[2]),
                    d: s.read::<Fixed>()?.apply_float_delta(deltas[3]),
                    e: s.read::<Fixed>()?.apply_float_delta(deltas[4]),
                    f: s.read::<Fixed>()?.apply_float_delta(deltas[5]),
                };
                (transform, None)
            }
            14 | 15 => {
                // PaintTranslate, PaintVarTranslate
                let deltas = self.read_deltas::<2>(is_variable, s, 4, coords, stack)?;
                let tx = f32::from(s.read::<i16>()?) + deltas[0];
                let ty = f32::from(s.read::<i16>()?) + deltas[1];
                (Transform::new_translate(tx, ty), None)
            }
            // The rest consists of one or two factors, optionally followed by a center.
            20..=27 => {
                // PaintScaleUniform, PaintRotate
                let has_center = matches!(format, 22 | 23 | 26 | 27);
                let fields_len = if has_center { 6 } else { 2 };
                let deltas = self.read_deltas::<3>(is_variable, s, fields_len, coords, stack)?;
                let factor = s.read::<F2DOT14>()?.apply_float_delta(deltas[0]);
                let transform = if format < 24 {
                    Transform::new_scale(factor, factor)
                } else {
                    Transform::new_rotate(factor)
                };
                (transform, read_center(has_center, s, deltas[1], deltas[2])?)
            }
            _ => {
                // PaintScale, PaintSkew
                let has_center = matches!(format, 18 | 19 | 30 | 31);
                let fields_len = if has_center { 8 } else { 4 };
                let deltas = self.read_deltas::<4>(is_variable, s, fields_len, coords, stack)?;
                let x = s.read::<F2DOT14>()?.apply_float_delta(deltas[0]);
                let y = s.read::<F2DOT14>()?.apply_float_delta(deltas[1]);
                let transform = if format < 20 {
                    Transform::new_scale(x, y)
                } else {
                    Transform::new_skew(x, y)
                };
                (transform, read_center(has_center, s, deltas[2], deltas[3])?)
            }
        };

        Some(Node::Transform {
            transform,
            center,
            paint_offset,
        })
    }

    #[inline(never)]
    fn read_linear_gradient(
        &self,
        is_variable: bool,
        s: &mut Stream,
        color_line: ColorLine<'a>,
        extend: GradientExtend,
        coords: Coords,
        stack: &mut RecursionStack,
    ) -> Option<Paint<'a>> {
        let deltas = self.read_deltas::<6>(is_variable, s, 12, coords, stack)?;
        Some(Paint::LinearGradient(LinearGradient {
            x0: f32::from(s.read::<i16>()?) + deltas[0],
            y0: f32::from(s.read::<i16>()?) + deltas[1],
            x1: f32::from(s.read::<i16>()?) + deltas[2],
            y1: f32::from(s.read::<i16>()?) + deltas[3],
            x2: f32::from(s.read::<i16>()?) + deltas[4],
            y2: f32::from(s.read::<i16>()?) + deltas[5],
            extend,
            #[cfg(feature = "variable-fonts")]
            variation_data: self.variation_data(),
            color_line,
        }))
    }

    #[inline(never)]
    fn read_radial_gradient(
        &self,
        is_variable: bool,
        s: &mut Stream,
        color_line: ColorLine<'a>,
        extend: GradientExtend,
        coords: Coords,
        stack: &mut RecursionStack,
    ) -> Option<Paint<'a>> {
        let deltas = self.read_deltas::<6>(is_variable, s, 12, coords, stack)?;
        Some(Paint::RadialGradient(RadialGradient {
            x0: f32::from(s.read::<i16>()?) + deltas[0],
            y0: f32::from(s.read::<i16>()?) + deltas[1],
            r0: f32::from(s.read::<u16>()?) + deltas[2],
            x1: f32::from(s.read::<i16>()?) + deltas[3],
            y1: f32::from(s.read::<i16>()?) + deltas[4],
            r1: f32::from(s.read::<u16>()?) + deltas[5],
            extend,
            #[cfg(feature = "variable-fonts")]
            variation_data: self.variation_data(),
            color_line,
        }))
    }

    #[inline(never)]
    fn read_sweep_gradient(
        &self,
        is_variable: bool,
        s: &mut Stream,
        color_line: ColorLine<'a>,
        extend: GradientExtend,
        coords: Coords,
        stack: &mut RecursionStack,
    ) -> Option<Paint<'a>> {
        let deltas = self.read_deltas::<4>(is_variable, s, 8, coords, stack)?;
        Some(Paint::SweepGradient(SweepGradient {
            center_x: f32::from(s.read::<i16>()?) + deltas[0],
            center_y: f32::from(s.read::<i16>()?) + deltas[1],
            start_angle: s.read::<F2DOT14>()?.apply_float_delta(deltas[2]),
            end_angle: s.read::<F2DOT14>()?.apply_float_delta(deltas[3]),
            extend,
            color_line,
            #[cfg(feature = "variable-fonts")]
            variation_data: self.variation_data(),
        }))
    }

    /// Returns `N` deltas for the fields of a variable paint.
    ///
    /// `s` must be at the first field. The base index follows after `fields_len` bytes.
    /// All deltas of a non-variable paint are zero.
    fn read_deltas<const N: usize>(
        &self,
        is_variable: bool,
        s: &Stream,
        fields_len: usize,
        coords: Coords,
        stack: &mut RecursionStack,
    ) -> Option<[f32; N]> {
        if !is_variable {
            return Some([0.0; N]);
        }

        #[cfg(feature = "variable-fonts")]
        {
            let mut s = s.clone();
            s.advance(fields_len);
            let var_index_base = s.read::<u32>()?;
            self.spend_deltas(N as u32, coords, stack)?;
            Some(
                self.variation_data()
                    .read_deltas::<N>(var_index_base, coords),
            )
        }

        #[cfg(not(feature = "variable-fonts"))]
        {
            let _ = (s, fields_len, coords, stack);
            Some([0.0; N])
        }
    }

    /// Accounts for resolving `n` deltas.
    fn spend_deltas(&self, n: u32, coords: Coords, stack: &mut RecursionStack) -> Option<()> {
        #[cfg(feature = "variable-fonts")]
        if let Some(ref store) = self.item_variation_store {
            if !coords.is_empty() {
                // Resolving a delta requires evaluating each of its regions on each axis. There
                // are just a few of them in a real font, but there can be up to 65535.
                let regions = *stack
                    .max_regions
                    .get_or_insert_with(|| u32::from(store.max_region_count()));
                let cost = n
                    .saturating_mul(regions)
                    .saturating_mul(coords.len() as u32);
                stack.spend(cost)?;
            }
        }

        #[cfg(not(feature = "variable-fonts"))]
        let _ = (n, coords, stack);

        Some(())
    }

    #[inline(never)]
    fn read_color_line(
        &self,
        is_variable: bool,
        offset: usize,
        coords: Coords,
        stack: &mut RecursionStack,
        foreground_color: RgbaColor,
    ) -> Option<(ColorLine<'a>, GradientExtend)> {
        // The caller will most likely iterate over all color stops, so account for them here.
        #[cfg(feature = "variable-fonts")]
        if is_variable {
            let line = self.parse_var_color_line(offset, foreground_color)?;
            let stops = u32::from(line.colors.len());
            stack.spend(stops)?;
            self.spend_deltas(stops * 2, coords, stack)?;
            let extend = line.extend;
            return Some((ColorLine::VarColorLine(line), extend));
        }

        #[cfg(not(feature = "variable-fonts"))]
        let _ = (is_variable, coords);

        let line = self.parse_color_line(offset, foreground_color)?;
        stack.spend(u32::from(line.colors.len()))?;
        let extend = line.extend;
        Some((ColorLine::NonVarColorLine(line), extend))
    }

    fn parse_color_line(
        &self,
        offset: usize,
        foreground_color: RgbaColor,
    ) -> Option<NonVarColorLine<'a>> {
        let mut s = Stream::new_at(self.data, offset)?;
        let extend = s.read::<GradientExtend>()?;
        let count = s.read::<u16>()?;
        let colors = s.read_array16::<ColorStopRaw>(count)?;
        Some(NonVarColorLine {
            extend,
            colors,
            foreground_color,
            palettes: self.palettes,
        })
    }

    #[cfg(feature = "variable-fonts")]
    fn parse_var_color_line(
        &self,
        offset: usize,
        foreground_color: RgbaColor,
    ) -> Option<VarColorLine<'a>> {
        let mut s = Stream::new_at(self.data, offset)?;
        let extend = s.read::<GradientExtend>()?;
        let count = s.read::<u16>()?;
        let colors = s.read_array16::<VarColorStopRaw>(count)?;
        Some(VarColorLine {
            extend,
            colors,
            foreground_color,
            palettes: self.palettes,
        })
    }
}

/// Normalized variation coordinates, when supported.
#[cfg(feature = "variable-fonts")]
type Coords<'a> = &'a [NormalizedCoordinate];
#[cfg(not(feature = "variable-fonts"))]
type Coords = ();

/// A parsed paint table that has children. All offsets are from the start of the `COLR` table.
enum Node {
    /// Has no children, was already painted or isn't supported.
    Leaf,
    Layers {
        first: u32,
        count: u8,
    },
    Glyph {
        glyph_id: GlyphId,
        paint_offset: usize,
    },
    ColrGlyph(GlyphId),
    Transform {
        transform: Transform,
        /// The transform is applied around this point, when set.
        center: Option<(f32, f32)>,
        paint_offset: usize,
    },
    Composite {
        mode: CompositeMode,
        source_offset: usize,
        backdrop_offset: usize,
    },
}

/// Adds offsets. An overflow, which is possible only on 32-bit targets, results in an offset past
/// the end of the table, just like any other too large value.
#[inline]
fn add_offset(base: usize, offset: impl Offset) -> usize {
    base.saturating_add(offset.to_usize())
}

/// The outer `None` indicates a parsing error.
fn read_center(
    has_center: bool,
    s: &mut Stream,
    x_delta: f32,
    y_delta: f32,
) -> Option<Option<(f32, f32)>> {
    if !has_center {
        return Some(None);
    }

    let x = f32::from(s.read::<i16>()?) + x_delta;
    let y = f32::from(s.read::<i16>()?) + y_delta;
    Some(Some((x, y)))
}

struct RecursionStack {
    // The limit of 64 is chosen arbitrarily and not from the spec. But we have to stop somewhere...
    stack: [usize; 64],
    len: usize,
    // `stack`/`contains` only detect a cycle on the CURRENT root-to-leaf path (an entry is popped
    // as soon as its call returns), so a paint graph shaped as a DAG -- the same offset reachable
    // through multiple sibling branches, none of which individually cycles -- is not caught by it.
    // A chain of `PaintColrLayers` records where every layer slot at each level points at one
    // shared next-level record forces `branching^depth` calls while never re-entering the active
    // path. This budget bounds the total number of `parse_paint` calls and v0 layers for one
    // top-level `paint` call, independent of the DAG's branching factor.
    visits_left: u32,
    // The work per visit isn't constant. See `MAX_PAINT_WORK`.
    work_left: u32,
    /// Indicates that one of the limits above was hit.
    exceeded: bool,
    /// The largest number of regions a single delta can have. Resolved on demand.
    #[cfg(feature = "variable-fonts")]
    max_regions: Option<u32>,
}

// Not from the spec. HarfBuzz bounds the same traversal with `HB_MAX_GRAPH_EDGE_COUNT = 2048` and
// renders real color fonts with it, so real paint graphs sit far below this; we keep more headroom
// because we count nodes rather than edges. ~keep
const MAX_PAINT_VISITS: u32 = 100_000;

// Resolving variation deltas, searching for a clip box and iterating over color stops takes as long
// as a font wants it to: up to millions of steps per visit. This is the limit for the sum of those
// steps, each of which takes a few nanoseconds. Real fonts have just a few regions, clip boxes in
// the thousands and usually below ten stops. ~keep
const MAX_PAINT_WORK: u32 = 8_000_000;

impl RecursionStack {
    #[inline]
    pub fn new() -> Self {
        RecursionStack {
            stack: [0; 64],
            len: 0,
            visits_left: MAX_PAINT_VISITS,
            work_left: MAX_PAINT_WORK,
            exceeded: false,
            #[cfg(feature = "variable-fonts")]
            max_regions: None,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn is_full(&self) -> bool {
        self.len == self.stack.len()
    }

    #[inline]
    pub fn push(&mut self, offset: usize) -> Result<(), ()> {
        if self.is_full() {
            Err(())
        } else {
            self.stack[self.len] = offset;
            self.len += 1;
            Ok(())
        }
    }

    #[inline]
    pub fn contains(&self, offset: usize) -> bool {
        if let Some(offsets) = self.stack.get(..self.len) {
            return offsets.contains(&offset);
        }

        false
    }

    #[inline]
    pub fn pop(&mut self) {
        debug_assert!(!self.is_empty());
        self.len -= 1;
    }

    /// Accounts for a paint or a layer. Returns `None` when there were too many of them.
    #[inline]
    pub fn visit(&mut self) -> Option<()> {
        match self.visits_left.checked_sub(1) {
            Some(left) if !self.exceeded => {
                self.visits_left = left;
                Some(())
            }
            _ => {
                self.exceeded = true;
                None
            }
        }
    }

    /// Accounts for `n` steps of work. Returns `None` when there were too many of them.
    #[inline]
    pub fn spend(&mut self, n: u32) -> Option<()> {
        match self.work_left.checked_sub(n) {
            Some(left) => {
                self.work_left = left;
                Some(())
            }
            None => {
                self.exceeded = true;
                None
            }
        }
    }
}

#[cfg(feature = "variable-fonts")]
#[derive(Clone, Copy, Debug, Default)]
struct VariationData<'a> {
    variation_store: Option<ItemVariationStore<'a>>,
    delta_map: Option<DeltaSetIndexMap<'a>>,
}

#[cfg(feature = "variable-fonts")]
impl VariationData<'_> {
    // Inspired from `fontations`.
    fn read_deltas<const N: usize>(
        &self,
        var_index_base: u32,
        coordinates: &[NormalizedCoordinate],
    ) -> [f32; N] {
        const NO_VARIATION_DELTAS: u32 = 0xFFFFFFFF;
        let mut deltas = [0.0; N];

        if coordinates.is_empty()
            || self.variation_store.is_none()
            || var_index_base == NO_VARIATION_DELTAS
        {
            return deltas;
        }

        let variation_store = self.variation_store.as_ref().unwrap();

        for (i, delta) in deltas.iter_mut().enumerate() {
            // `var_index_base` comes straight from the paint table, so this addition can
            // overflow: an abort in debug, and a wrap to an unrelated delta index in
            // release. `0xFFFFFFFF` is already handled above as "no deltas". ~keep
            *delta = self
                .delta_map
                .zip(var_index_base.checked_add(i as u32))
                .and_then(|(d, index)| d.map(index))
                .and_then(|d| variation_store.parse_delta(d.0, d.1, coordinates))
                .unwrap_or(0.0);
        }

        deltas
    }
}
