//! Calls everything there is in the public API on a font.
//!
//! Used by the fuzz targets and by `tests/mutation.rs`. There is nothing to check, except that
//! this neither panics nor takes too long.

#![allow(missing_docs)]
#![allow(clippy::type_complexity)]
#![allow(clippy::collapsible_if)]

use ttf_parser as ttf;
use ttf_parser::GlyphId;

/// A SplitMix64 random number generator.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

struct NoOut(u32);
impl ttf::OutlineBuilder for NoOut {
    fn move_to(&mut self, _: f32, _: f32) {
        self.0 += 1
    }
    fn line_to(&mut self, _: f32, _: f32) {
        self.0 += 1
    }
    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1
    }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 += 1
    }
    fn close(&mut self) {
        self.0 += 1
    }
}

struct NoPaint<'f, 'a> {
    face: &'f ttf::Face<'a>,
    n: u32,
    /// The number of clips, layers and transforms that weren't popped yet.
    depth: [i32; 3],
}

impl NoPaint<'_, '_> {
    fn change_depth(&mut self, i: usize, n: i32) {
        self.depth[i] += n;
        assert!(self.depth[i] >= 0, "unexpected pop");
    }
}

impl<'f, 'a> ttf::colr::Painter<'a> for NoPaint<'f, 'a> {
    fn outline_glyph(&mut self, glyph_id: GlyphId) {
        self.n += 1;
        if self.n < 64 {
            let _ = self.face.outline_glyph(glyph_id, &mut NoOut(0));
        }
    }
    fn paint(&mut self, paint: ttf::colr::Paint<'a>) {
        self.n += 1;
        use ttf::colr::Paint;
        let coords = self.face.variation_coordinates();
        match paint {
            Paint::Solid(_) => {}
            Paint::LinearGradient(g) => {
                for s in g.stops(0, coords).take(300) {
                    std::hint::black_box(s);
                }
            }
            Paint::RadialGradient(g) => {
                for s in g.stops(0, coords).take(300) {
                    std::hint::black_box(s);
                }
            }
            Paint::SweepGradient(g) => {
                for s in g.stops(0, coords).take(300) {
                    std::hint::black_box(s);
                }
            }
        }
    }
    fn push_clip(&mut self) {
        self.change_depth(0, 1);
    }
    fn push_clip_box(&mut self, _: ttf::colr::ClipBox) {
        self.change_depth(0, 1);
    }
    fn pop_clip(&mut self) {
        self.change_depth(0, -1);
    }
    fn push_layer(&mut self, _: ttf::colr::CompositeMode) {
        self.change_depth(1, 1);
    }
    fn pop_layer(&mut self) {
        self.change_depth(1, -1);
    }
    fn push_transform(&mut self, _: ttf::Transform) {
        self.change_depth(2, 1);
    }
    fn pop_transform(&mut self) {
        self.change_depth(2, -1);
    }
}

/// Parses all kinds of faces and calls `f` for each valid one.
fn for_each_face(data: &[u8], mut f: impl FnMut(ttf::Face)) {
    let number_of_fonts = ttf::fonts_in_collection(data);
    let last = number_of_fonts.unwrap_or(0).saturating_sub(1);
    for index in [0, 1, last, u32::MAX] {
        if index > 1 && index != u32::MAX && index != last {
            continue;
        }

        if let Ok(raw) = ttf::RawFace::parse(data, index) {
            for tag in [b"name", b"OS/2", b"post", b"zzzz"] {
                bb(raw.table(ttf::Tag::from_bytes(tag)));
            }
        }

        match ttf::Face::parse(data, index) {
            Ok(face) if index == 0 || index == last => f(face),
            Ok(_) => {}
            Err(e) => bb(format!("{e} {e:?}")),
        }
    }
}

/// Glyphs to test: all of them in a small font and a sample of a large one, so that the time per
/// input is limited. In any case, some of them do not exist.
fn glyph_sample(n: u16) -> Vec<GlyphId> {
    let mut rng = Rng(u64::from(n));
    let mut v = Vec::new();
    if n <= 300 {
        v.extend((0..n).map(GlyphId));
    } else {
        v.extend((0..120).map(GlyphId));
        for _ in 0..150 {
            v.push(GlyphId(rng.below(n as usize) as u16));
        }
        v.extend((n - 10..n).map(GlyphId));
    }
    v.push(GlyphId(n));
    v.push(GlyphId(n.wrapping_add(1)));
    v.push(GlyphId(0x7FFF));
    v.push(GlyphId(0x8000));
    v.push(GlyphId(0xFFFE));
    v.push(GlyphId(0xFFFF));
    v
}

fn bb<T>(t: T) {
    std::hint::black_box(t);
}

fn dev(d: Option<ttf::gpos::Device>) {
    if let Some(ttf::gpos::Device::Hinting(h)) = d {
        for ppem in [0u16, 1, 8, 9, 12, 13, 16, 17, 24, 100, 0xFFFF] {
            bb(h.x_delta(1000, Some((ppem, ppem))));
            bb(h.y_delta(0, Some((ppem, ppem))));
            bb(h.y_delta(0xFFFF, Some((ppem, ppem))));
        }
    }
}
fn vr(v: ttf::gpos::ValueRecord) {
    dev(v.x_placement_device);
    dev(v.y_placement_device);
    dev(v.x_advance_device);
    dev(v.y_advance_device);
}
fn anchor(a: Option<ttf::gpos::Anchor>) {
    if let Some(a) = a {
        dev(a.x_device);
        dev(a.y_device);
    }
}

fn cov(c: ttf::opentype_layout::Coverage, gs: &[GlyphId]) -> Vec<u16> {
    let mut idx = Vec::new();
    for g in gs {
        if let Some(i) = c.get(*g) {
            idx.push(i);
        }
        bb(c.contains(*g));
    }
    idx.push(0);
    idx.push(1);
    idx.push(0xFFFF);
    idx
}
fn classdef(c: ttf::opentype_layout::ClassDefinition, gs: &[GlyphId]) -> Vec<u16> {
    let mut v: Vec<u16> = gs.iter().map(|g| c.get(*g)).collect();
    v.push(0);
    v.push(1);
    v.push(0xFFFF);
    v.sort();
    v.dedup();
    v
}

fn context(c: ttf::opentype_layout::ContextLookup, gs: &[GlyphId]) {
    use ttf::opentype_layout::ContextLookup as C;
    cov(c.coverage(), gs);
    match c {
        C::Format1 { sets, .. } => {
            for i in 0..sets.len().min(64) {
                if let Some(set) = sets.get(i) {
                    for r in set.into_iter().take(64) {
                        for x in r.input.into_iter().take(64) {
                            bb(x);
                        }
                        for x in r.lookups.into_iter().take(64) {
                            bb(x);
                        }
                    }
                }
            }
            bb(sets.into_iter().take(100).count());
        }
        C::Format2 { classes, sets, .. } => {
            classdef(classes, gs);
            for set in sets.into_iter().take(64) {
                for r in set.into_iter().take(64) {
                    bb(r.input.len());
                    bb(r.lookups.get(0));
                }
            }
        }
        C::Format3 {
            coverages, lookups, ..
        } => {
            for c in coverages.into_iter().take(64) {
                cov(c, &gs[..gs.len().min(20)]);
            }
            for l in lookups.into_iter().take(64) {
                bb(l);
            }
        }
    }
}
fn chain(c: ttf::opentype_layout::ChainedContextLookup, gs: &[GlyphId]) {
    use ttf::opentype_layout::ChainedContextLookup as C;
    cov(c.coverage(), gs);
    match c {
        C::Format1 { sets, .. } => {
            for set in sets.into_iter().take(64) {
                for r in set.into_iter().take(64) {
                    bb(r.backtrack.len());
                    bb(r.input.get(0));
                    bb(r.lookahead.last());
                    for x in r.lookups.into_iter().take(16) {
                        bb(x);
                    }
                }
            }
        }
        C::Format2 {
            backtrack_classes,
            input_classes,
            lookahead_classes,
            sets,
            ..
        } => {
            classdef(backtrack_classes, gs);
            classdef(input_classes, gs);
            classdef(lookahead_classes, gs);
            for set in sets.into_iter().take(64) {
                for r in set.into_iter().take(64) {
                    bb(r.input.len());
                }
            }
        }
        C::Format3 {
            backtrack_coverages,
            input_coverages,
            lookahead_coverages,
            lookups,
            ..
        } => {
            for c in backtrack_coverages.into_iter().take(32) {
                cov(c, &gs[..gs.len().min(20)]);
            }
            for c in input_coverages.into_iter().take(32) {
                cov(c, &gs[..gs.len().min(20)]);
            }
            for c in lookahead_coverages.into_iter().take(32) {
                cov(c, &gs[..gs.len().min(20)]);
            }
            for l in lookups.into_iter().take(64) {
                bb(l);
            }
        }
    }
}

fn layout_common(t: &ttf::opentype_layout::LayoutTable, coords: &[ttf::NormalizedCoordinate]) {
    for s in t.scripts.into_iter().take(64) {
        bb(s.tag);
        if let Some(l) = s.default_language {
            for f in l.feature_indices.into_iter().take(200) {
                bb(t.features.get(f));
            }
        }
        for l in s.languages.into_iter().take(64) {
            bb(l.required_feature);
            for f in l.feature_indices.into_iter().take(100) {
                bb(f);
            }
        }
        bb(s.languages.find(ttf::Tag::from_bytes(b"dflt")));
    }
    bb(t.scripts.find(ttf::Tag::from_bytes(b"latn")));
    bb(t.scripts.index(ttf::Tag::from_bytes(b"DFLT")));
    for f in t.features.into_iter().take(300) {
        for l in f.lookup_indices.into_iter().take(100) {
            bb(l);
        }
    }
    bb(t.features.find(ttf::Tag::from_bytes(b"kern")));
    if let Some(v) = t.variations {
        let i = v.find_index(coords);
        bb(i);
        for vi in [0u32, 1, 2, 0xFFFF, 0xFFFFFFFF, i.unwrap_or(0)] {
            for fi in [0u16, 1, 5, 0xFFFF] {
                if let Some(f) = v.find_substitute(fi, vi) {
                    for l in f.lookup_indices.into_iter().take(100) {
                        bb(l);
                    }
                }
            }
        }
    }
}

fn gsub(face: &ttf::Face, gs: &[GlyphId]) {
    use ttf::gsub::*;
    let t = match face.tables().gsub {
        Some(t) => t,
        None => return,
    };
    layout_common(&t, face.variation_coordinates());
    let n = t.lookups.len();
    for li in (0..n).take(400) {
        let l = match t.lookups.get(li) {
            Some(l) => l,
            None => continue,
        };
        bb(l.flags);
        bb(l.mark_filtering_set);
        for si in 0..l.subtables.len().min(64) {
            let st = match l.subtables.get::<SubstitutionSubtable>(si) {
                Some(s) => s,
                None => continue,
            };
            let idx = cov(st.coverage(), gs);
            bb(st.is_reverse());
            match st {
                SubstitutionSubtable::Single(s) => {
                    bb(s.coverage());
                    match s {
                        SingleSubstitution::Format1 { delta, .. } => bb(delta),
                        SingleSubstitution::Format2 { substitutes, .. } => {
                            for i in &idx {
                                bb(substitutes.get(*i));
                            }
                        }
                    }
                }
                SubstitutionSubtable::Multiple(s) => {
                    for i in &idx {
                        if let Some(seq) = s.sequences.get(*i) {
                            for g in seq.substitutes.into_iter().take(64) {
                                bb(g);
                            }
                        }
                    }
                    bb(s.sequences.into_iter().take(200).count());
                }
                SubstitutionSubtable::Alternate(s) => {
                    for i in &idx {
                        if let Some(set) = s.alternate_sets.get(*i) {
                            for g in set.alternates.into_iter().take(64) {
                                bb(g);
                            }
                        }
                    }
                }
                SubstitutionSubtable::Ligature(s) => {
                    for i in &idx {
                        if let Some(set) = s.ligature_sets.get(*i) {
                            for lig in set.into_iter().take(64) {
                                bb(lig.glyph);
                                for g in lig.components.into_iter().take(32) {
                                    bb(g);
                                }
                            }
                        }
                    }
                }
                SubstitutionSubtable::Context(c) => context(c, gs),
                SubstitutionSubtable::ChainContext(c) => chain(c, gs),
                SubstitutionSubtable::ReverseChainSingle(s) => {
                    for c in s.backtrack_coverages.into_iter().take(32) {
                        cov(c, &gs[..gs.len().min(20)]);
                    }
                    for c in s.lookahead_coverages.into_iter().take(32) {
                        cov(c, &gs[..gs.len().min(20)]);
                    }
                    for i in &idx {
                        bb(s.substitutes.get(*i));
                    }
                }
            }
        }
        bb(l.subtables
            .into_iter::<SubstitutionSubtable>()
            .take(64)
            .count());
    }
}

fn gpos(face: &ttf::Face, gs: &[GlyphId]) {
    use ttf::gpos::*;
    let t = match face.tables().gpos {
        Some(t) => t,
        None => return,
    };
    layout_common(&t, face.variation_coordinates());
    let n = t.lookups.len();
    let few = &gs[..gs.len().min(40)];
    for li in (0..n).take(400) {
        let l = match t.lookups.get(li) {
            Some(l) => l,
            None => continue,
        };
        for si in 0..l.subtables.len().min(64) {
            let st = match l.subtables.get::<PositioningSubtable>(si) {
                Some(s) => s,
                None => continue,
            };
            let idx = cov(st.coverage(), gs);
            match st {
                PositioningSubtable::Single(s) => match s {
                    SingleAdjustment::Format1 { value, .. } => vr(value),
                    SingleAdjustment::Format2 { values, .. } => {
                        bb(values.len());
                        bb(values.is_empty());
                        for i in &idx {
                            if let Some(v) = values.get(*i) {
                                vr(v);
                            }
                        }
                    }
                },
                PositioningSubtable::Pair(p) => match p {
                    PairAdjustment::Format1 { sets, .. } => {
                        bb(sets.len());
                        for i in &idx {
                            if let Some(set) = sets.get(*i) {
                                for g in few {
                                    if let Some((a, b)) = set.get(*g) {
                                        vr(a);
                                        vr(b);
                                    }
                                }
                            }
                        }
                    }
                    PairAdjustment::Format2 {
                        classes, matrix, ..
                    } => {
                        let c1 = classdef(classes.0, gs);
                        let c2 = classdef(classes.1, gs);
                        for a in c1.iter().take(24) {
                            for b in c2.iter().take(24) {
                                if let Some((x, y)) = matrix.get((*a, *b)) {
                                    vr(x);
                                    vr(y);
                                }
                            }
                        }
                    }
                },
                PositioningSubtable::Cursive(c) => {
                    bb(c.sets.len());
                    for i in &idx {
                        anchor(c.sets.entry(*i));
                        anchor(c.sets.exit(*i));
                    }
                }
                PositioningSubtable::MarkToBase(m) => {
                    let bi = cov(m.base_coverage, gs);
                    for i in &idx {
                        if let Some((c, a)) = m.marks.get(*i) {
                            anchor(Some(a));
                            for b in bi.iter().take(24) {
                                anchor(m.anchors.get(*b, c));
                            }
                        }
                    }
                    bb(m.marks.len());
                    anchor(m.anchors.get(0xFFFF, 0xFFFF));
                    anchor(m.anchors.get(m.anchors.rows, m.anchors.cols));
                }
                PositioningSubtable::MarkToLigature(m) => {
                    let li2 = cov(m.ligature_coverage, gs);
                    bb(m.ligature_array.len());
                    for i in idx.iter().take(24) {
                        if let Some((c, a)) = m.marks.get(*i) {
                            anchor(Some(a));
                            for b in li2.iter().take(16) {
                                if let Some(mat) = m.ligature_array.get(*b) {
                                    for r in 0..mat.rows.min(4) {
                                        anchor(mat.get(r, c));
                                    }
                                    anchor(mat.get(0xFFFF, c));
                                }
                            }
                        }
                    }
                }
                PositioningSubtable::MarkToMark(m) => {
                    let bi = cov(m.mark2_coverage, gs);
                    for i in &idx {
                        if let Some((c, a)) = m.marks.get(*i) {
                            anchor(Some(a));
                            for b in bi.iter().take(24) {
                                anchor(m.mark2_matrix.get(*b, c));
                            }
                        }
                    }
                }
                PositioningSubtable::Context(c) => context(c, gs),
                PositioningSubtable::ChainContext(c) => chain(c, gs),
            }
        }
    }
}

fn mv(v: ttf::math::MathValue) {
    bb(v.value);
    dev(v.device);
}

fn math(face: &ttf::Face, gs: &[GlyphId]) {
    let t = match face.tables().math {
        Some(t) => t,
        None => return,
    };
    if let Some(c) = t.constants {
        bb(c.script_percent_scale_down());
        bb(c.script_script_percent_scale_down());
        bb(c.delimited_sub_formula_min_height());
        bb(c.display_operator_min_height());
        mv(c.math_leading());
        mv(c.axis_height());
        mv(c.accent_base_height());
        mv(c.flattened_accent_base_height());
        mv(c.subscript_shift_down());
        mv(c.subscript_top_max());
        mv(c.subscript_baseline_drop_min());
        mv(c.superscript_shift_up());
        mv(c.superscript_shift_up_cramped());
        mv(c.superscript_bottom_min());
        mv(c.superscript_baseline_drop_max());
        mv(c.sub_superscript_gap_min());
        mv(c.superscript_bottom_max_with_subscript());
        mv(c.space_after_script());
        mv(c.upper_limit_gap_min());
        mv(c.upper_limit_baseline_rise_min());
        mv(c.lower_limit_gap_min());
        mv(c.lower_limit_baseline_drop_min());
        mv(c.stack_top_shift_up());
        mv(c.stack_top_display_style_shift_up());
        mv(c.stack_bottom_shift_down());
        mv(c.stack_bottom_display_style_shift_down());
        mv(c.stack_gap_min());
        mv(c.stack_display_style_gap_min());
        mv(c.stretch_stack_top_shift_up());
        mv(c.stretch_stack_bottom_shift_down());
        mv(c.stretch_stack_gap_above_min());
        mv(c.stretch_stack_gap_below_min());
        mv(c.fraction_numerator_shift_up());
        mv(c.fraction_numerator_display_style_shift_up());
        mv(c.fraction_denominator_shift_down());
        mv(c.fraction_denominator_display_style_shift_down());
        mv(c.fraction_numerator_gap_min());
        mv(c.fraction_num_display_style_gap_min());
        mv(c.fraction_rule_thickness());
        mv(c.fraction_denominator_gap_min());
        mv(c.fraction_denom_display_style_gap_min());
        mv(c.skewed_fraction_horizontal_gap());
        mv(c.skewed_fraction_vertical_gap());
        mv(c.overbar_vertical_gap());
        mv(c.overbar_rule_thickness());
        mv(c.overbar_extra_ascender());
        mv(c.underbar_vertical_gap());
        mv(c.underbar_rule_thickness());
        mv(c.underbar_extra_descender());
        mv(c.radical_vertical_gap());
        mv(c.radical_display_style_vertical_gap());
        mv(c.radical_rule_thickness());
        mv(c.radical_extra_ascender());
        mv(c.radical_kern_before_degree());
        mv(c.radical_kern_after_degree());
        bb(c.radical_degree_bottom_raise_percent());
    }
    if let Some(gi) = t.glyph_info {
        for g in gs {
            if let Some(ic) = gi.italic_corrections {
                if let Some(v) = ic.get(*g) {
                    mv(v);
                }
            }
            if let Some(ic) = gi.top_accent_attachments {
                if let Some(v) = ic.get(*g) {
                    mv(v);
                }
            }
            if let Some(c) = gi.extended_shapes {
                bb(c.get(*g));
            }
            if let Some(k) = gi.kern_infos {
                if let Some(ki) = k.get(*g) {
                    for k in [ki.top_right, ki.top_left, ki.bottom_right, ki.bottom_left]
                        .into_iter()
                        .flatten()
                    {
                        for i in (0..k.count().min(40)).chain([k.count(), 0xFFFF]) {
                            if let Some(v) = k.height(i) {
                                mv(v);
                            }
                            if let Some(v) = k.kern(i) {
                                mv(v);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(v) = t.variants {
        bb(v.min_connector_overlap);
        for c in [v.vertical_constructions, v.horizontal_constructions] {
            for g in gs {
                if let Some(gc) = c.get(*g) {
                    for x in gc.variants.into_iter().take(64) {
                        bb(x);
                    }
                    if let Some(a) = gc.assembly {
                        mv(a.italics_correction);
                        for p in a.parts.into_iter().take(64) {
                            bb(p.part_flags.extender());
                        }
                    }
                }
            }
        }
    }
}

fn kern(face: &ttf::Face, gs: &[GlyphId]) {
    let t = match face.tables().kern {
        Some(t) => t,
        None => return,
    };
    bb(t.subtables.len());
    let few = &gs[..gs.len().min(48)];
    for st in t.subtables.into_iter().take(64) {
        for a in few {
            for b in few {
                bb(st.glyphs_kerning(*a, *b));
            }
        }
        match st.format {
            ttf::kern::Format::Format0(s) => {
                for p in s.pairs.into_iter().take(200) {
                    bb(p.left());
                    bb(p.right());
                }
            }
            ttf::kern::Format::Format1(ref s) => {
                let mut state = 0u16;
                for g in gs.iter().take(200) {
                    let c = s.class(*g).unwrap_or(1);
                    for st in [state, 0, 1, 2, 0xFFFF] {
                        if let Some(e) = s.entry(st, c) {
                            bb(e.has_offset());
                            bb(e.has_push());
                            bb(e.has_advance());
                            bb(e.has_mark());
                            bb(e.has_reset());
                            let vo = e.value_offset();
                            bb(s.kerning(vo));
                            bb(s.kerning(vo.next()));
                            bb(s.new_state(e.new_state));
                            state = s.new_state(e.new_state);
                        }
                    }
                    for c in [0u8, 1, 2, 3, 0xFF] {
                        bb(s.entry(state, c));
                    }
                }
                bb(s.new_state(0));
                bb(s.new_state(0xFFFF));
            }
            _ => {}
        }
    }
}

fn ext_state<T: ttf::FromData>(
    s: &ttf::apple_layout::ExtendedStateTable<T>,
    gs: &[GlyphId],
) -> Vec<T> {
    let mut out = Vec::new();
    let mut state = 0u16;
    for g in gs.iter().take(200) {
        let c = s.class(*g).unwrap_or(1);
        for st in [state, 0, 1, 0xFFFF] {
            for c in [c, 0, 1, 2, 3, 0xFFFF] {
                if let Some(e) = s.entry(st, c) {
                    bb(e.has_offset());
                    bb(e.value_offset());
                    state = e.new_state;
                    if out.len() < 400 {
                        out.push(e.extra);
                    }
                }
            }
        }
    }
    out
}

fn kerx(face: &ttf::Face, gs: &[GlyphId]) {
    let t = match face.tables().kerx {
        Some(t) => t,
        None => return,
    };
    let few = &gs[..gs.len().min(48)];
    for st in t.subtables.into_iter().take(64) {
        bb(st.tuple_count);
        for a in few {
            for b in few {
                bb(st.glyphs_kerning(*a, *b));
            }
        }
        match st.format {
            ttf::kerx::Format::Format0(s) => {
                for p in s.pairs.into_iter().take(200) {
                    bb(p.left());
                }
            }
            ttf::kerx::Format::Format1(ref s) => {
                for e in ext_state(&s.state_table, gs) {
                    bb(s.glyphs_kerning(e.action_index));
                }
                bb(s.glyphs_kerning(0xFFFF));
            }
            ttf::kerx::Format::Format4(ref s) => {
                for e in ext_state(&s.state_table, gs) {
                    bb(s.anchor_points.get(e.action_index));
                }
                bb(s.anchor_points.get(0xFFFF));
            }
            _ => {}
        }
    }
}

fn aat_lookup(l: &ttf::apple_layout::Lookup, gs: &[GlyphId]) {
    for g in gs {
        bb(l.value(*g));
    }
}

fn morx(face: &ttf::Face, gs: &[GlyphId]) {
    use ttf::morx::SubtableKind as K;
    let t = match face.tables().morx {
        Some(ref t) => t.clone(),
        None => return,
    };
    for chain in t.chains.into_iter().take(32) {
        bb(chain.default_flags);
        for f in chain.features.into_iter().take(200) {
            bb(f);
        }
        for st in chain.subtables.into_iter().take(128) {
            bb(st.coverage.is_logical());
            bb(st.coverage.is_all_directions());
            bb(st.coverage.is_backwards());
            bb(st.coverage.is_vertical());
            bb(st.feature_flags);
            match st.kind {
                K::Rearrangement(ref s) => {
                    ext_state(s, gs);
                }
                K::Contextual(ref s) => {
                    for e in ext_state(&s.state, gs) {
                        for i in [e.mark_index, e.current_index] {
                            if let Some(l) = s.lookup(u32::from(i)) {
                                aat_lookup(&l, &gs[..gs.len().min(60)]);
                            }
                        }
                    }
                    bb(s.lookup(0xFFFFFFFF));
                }
                K::Ligature(ref s) => {
                    for e in ext_state(&s.state, gs) {
                        let mut i = u32::from(e);
                        for _ in 0..16 {
                            if let Some(a) = s.ligature_actions.get(i) {
                                bb(s.components.get(a & 0x3FFFFFFF));
                                bb(s.ligatures.get(a & 0xFFFF));
                                if a & 0x80000000 != 0 {
                                    break;
                                }
                            }
                            i = i.wrapping_add(1);
                        }
                    }
                }
                K::NonContextual(ref l) => aat_lookup(l, gs),
                K::Insertion(ref s) => {
                    for e in ext_state(&s.state, gs) {
                        bb(s.glyphs.get(u32::from(e.current_insert_index)));
                        bb(s.glyphs.get(u32::from(e.marked_insert_index)));
                    }
                }
            }
        }
    }
}

fn metric_offsets(face: &ttf::Face) {
    if let Some(m) = face.tables().mvar {
        for t in [b"hasc", b"xhgt", b"undo", b"zzzz"] {
            bb(m.metric_offset(ttf::Tag::from_bytes(t), face.variation_coordinates()));
        }
    }
}

fn metrics(face: &ttf::Face) {
    bb((
        face.is_regular(),
        face.is_italic(),
        face.is_bold(),
        face.is_oblique(),
        face.style(),
        face.is_monospaced(),
        face.is_variable(),
    ));
    bb((
        face.weight().to_number(),
        face.width().to_number(),
        face.italic_angle(),
        face.ascender(),
        face.descender(),
        face.height(),
        face.line_gap(),
    ));
    bb((
        face.typographic_ascender(),
        face.typographic_descender(),
        face.typographic_line_gap(),
        face.vertical_ascender(),
        face.vertical_descender(),
        face.vertical_height(),
        face.vertical_line_gap(),
    ));
    bb((
        face.units_per_em(),
        face.x_height(),
        face.capital_height(),
        face.underline_metrics(),
        face.strikeout_metrics(),
        face.subscript_metrics(),
        face.superscript_metrics(),
    ));
    bb((
        face.permissions(),
        face.is_subsetting_allowed(),
        face.is_outline_embedding_allowed(),
        face.global_bounding_box(),
        face.color_palettes(),
    ));
    let ur = face.unicode_ranges();
    for c in [
        'a',
        '\u{0}',
        '\u{4e00}',
        '\u{10FFFF}',
        '\u{1F600}',
        '\u{FFFF}',
    ] {
        bb(ur.contains_char(c));
    }
}

fn gdef(face: &ttf::Face, gs: &[GlyphId]) {
    if let Some(t) = face.tables().gdef {
        bb(t.has_glyph_classes());
        for g in gs {
            bb(t.glyph_class(*g));
            bb(t.glyph_mark_attachment_class(*g));
            for s in [None, Some(0u16), Some(1), Some(0xFFFF)] {
                bb(t.is_mark_glyph(*g, s));
            }
        }
        for o in [0u16, 1, 2, 0xFFFF] {
            for i in [0u16, 1, 2, 100, 0xFFFF] {
                bb(t.glyph_variation_delta(o, i, face.variation_coordinates()));
            }
        }
    }
}

fn names(face: &ttf::Face) {
    let names = face.names();
    bb(names.len());
    for i in (0..names.len().min(400)).chain([names.len(), 0xFFFF]) {
        if let Some(nm) = names.get(i) {
            bb(nm.to_string());
            bb(nm.is_unicode());
            bb(nm.language());
            bb(format!("{:?}", nm).len());
        }
    }
    bb(names.into_iter().take(500).count());
    for nm in ["a", ".notdef", "A", "uni0041", "", "space"] {
        bb(face.glyph_index_by_name(nm));
    }
}

fn cmap(face: &ttf::Face) {
    for c in [
        'a',
        'A',
        '\u{0}',
        ' ',
        '\u{7f}',
        '\u{ff}',
        '\u{100}',
        '\u{4e00}',
        '\u{FFFF}',
        '\u{10000}',
        '\u{1F600}',
        '\u{10FFFF}',
        '\u{E000}',
        '\u{FE0F}',
    ] {
        bb(face.glyph_index(c));
        for v in ['\u{FE00}', '\u{FE0F}', '\u{E0100}', '\u{E01EF}'] {
            bb(face.glyph_variation_index(c, v));
        }
    }
    if let Some(cmap) = face.tables().cmap {
        bb(cmap.subtables.len());
        for i in (0..cmap.subtables.len().min(32)).chain([0xFFFF]) {
            if let Some(st) = cmap.subtables.get(i) {
                bb(st.is_unicode());
                for c in [
                    0u32, 1, 0x20, 0x41, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFE, 0xFFFF, 0x10000,
                    0x1F600, 0x10FFFF, 0x110000, 0x7FFFFFFF, 0xFFFFFFFE, 0xFFFFFFFF,
                ] {
                    bb(st.glyph_index(c));
                    for v in [0xFE00u32, 0xFE0F, 0xE0100, 0, 0xFFFFFFFF] {
                        bb(st.glyph_variation_index(c, v));
                    }
                }
            }
        }
    }
    if let Some(cmap) = face.tables().cmap {
        for st in cmap.subtables.into_iter().take(16) {
            let mut n = 0u64;
            st.codepoints(|c| {
                n += 1;
                if n < 2000 {
                    bb(st.glyph_index(c));
                }
            });
            bb(n);
            match st.format {
                ttf::cmap::Format::SegmentMappingToDeltaValues(t) => {
                    bb(t.codepoints_iter().nth(100))
                }
                ttf::cmap::Format::SegmentedCoverage(t) => bb(t.codepoints_iter().nth(100)),
                _ => {}
            }
        }
    }
}

fn glyph_metrics(face: &ttf::Face, gs: &[GlyphId]) {
    for g in gs {
        bb((
            face.glyph_hor_advance(*g),
            face.glyph_ver_advance(*g),
            face.glyph_hor_side_bearing(*g),
            face.glyph_ver_side_bearing(*g),
            face.glyph_y_origin(*g),
        ));
        bb(face.glyph_name(*g));
        bb(face.glyph_phantom_points(*g));
    }
}

fn outlines(face: &ttf::Face, gs: &[GlyphId]) {
    for g in gs {
        let mut b = NoOut(0);
        bb(face.outline_glyph(*g, &mut b));
        bb(face.glyph_bounding_box(*g));
    }
}

fn images(face: &ttf::Face, gs: &[GlyphId]) {
    for g in gs.iter().take(150) {
        for ppem in [0u16, 1, 16, 32, 160, 0xFFFF] {
            if let Some(i) = face.glyph_raster_image(*g, ppem) {
                bb((
                    i.x,
                    i.y,
                    i.width,
                    i.height,
                    i.pixels_per_em,
                    i.format,
                    i.data.len(),
                ));
            }
        }
        if let Some(d) = face.glyph_svg_image(*g) {
            bb(d.glyphs_range());
            bb(d.data.len());
        }
    }
}

fn colr(face: &ttf::Face, gs: &[GlyphId]) {
    for g in gs.iter().take(150) {
        bb(face.is_color_glyph(*g));
        for pal in [0u16, 1, 0xFFFF] {
            let mut p = NoPaint {
                face,
                n: 0,
                depth: [0; 3],
            };
            bb(face.paint_color_glyph(*g, pal, ttf::RgbaColor::new(0, 0, 0, 255), &mut p));
            assert_eq!(p.depth, [0; 3], "missing pop");
        }
        if let Some(c) = face.tables().colr {
            bb(c.clip_box(*g, face.variation_coordinates()));
            bb(c.contains(*g));
            bb(c.is_simple());
        }
    }
}

fn aat_misc(face: &ttf::Face, gs: &[GlyphId]) {
    if let Some(ref t) = face.tables().ankr {
        for g in gs {
            if let Some(p) = t.points(*g) {
                for x in p.into_iter().take(64) {
                    bb(x);
                }
            }
        }
    }
    if let Some(t) = face.tables().feat {
        bb(t.names.len());
        for f in t.names.into_iter().take(200) {
            for s in f.setting_names.into_iter().take(64) {
                bb(s);
            }
            bb(f.default_setting_index);
        }
        for f in [0u16, 1, 3, 0xFFFF] {
            bb(t.names.find(f));
            bb(t.names.get(f));
        }
    }
    if let Some(t) = face.tables().trak {
        for td in [t.horizontal, t.vertical] {
            bb(td.tracks.len());
            for tr in td.tracks.into_iter().take(64) {
                for v in tr.values.into_iter().take(64) {
                    bb(v);
                }
            }
            bb(td.tracks.get(0xFFFF));
            for s in td.sizes.into_iter().take(64) {
                bb(s);
            }
        }
    }
}

fn stat(face: &ttf::Face) {
    if let Some(t) = face.tables().stat {
        for a in t.axes.into_iter().take(64) {
            bb(a);
        }
        bb(t.fallback_name_id);
        for st in t.subtables().take(500) {
            bb(st.value());
            bb(st.contains(ttf::Fixed(1.0)));
            bb(st.name_id());
            bb(st.is_elidable());
            bb(st.is_older_sibling());
        }
        for tag in [b"wght", b"wdth", b"ital", b"zzzz"] {
            bb(t.subtable_for_axis(ttf::Tag::from_bytes(tag), None));
            bb(t.subtable_for_axis(ttf::Tag::from_bytes(tag), Some(ttf::Fixed(400.0))));
        }
    }
}

fn cff(face: &ttf::Face, gs: &[GlyphId]) {
    if let Some(c) = face.tables().cff {
        bb(c.number_of_glyphs());
        bb(c.matrix());
        for g in gs {
            bb(c.glyph_width(*g));
            bb(c.glyph_name(*g));
            bb(c.glyph_cid(*g));
        }
        for cp in [0u8, 32, 65, 128, 255] {
            bb(c.glyph_index(cp));
        }
        for nm in ["a", ".notdef", "A", "zzz", ""] {
            bb(c.glyph_index_by_name(nm));
        }
    }
}

fn other_tables(face: &ttf::Face, gs: &[GlyphId]) {
    metric_offsets(face);
    if let Some(t) = face.tables().post {
        bb(t.names().take(70000).count());
        bb(t.underline_metrics);
        bb(t.is_monospaced);
    }
    if let Some(t) = face.tables().vorg {
        for g in gs {
            bb(t.glyph_y_origin(*g));
        }
    }
    if let Some(t) = face.tables().svg {
        bb(t.documents.len());
        for d in t.documents.into_iter().take(200) {
            bb(d.glyphs_range());
        }
        bb(t.documents.get(0xFFFF));
    }
    if let Some(t) = face.tables().sbix {
        bb(t.strikes.len());
        for s in t.strikes.into_iter().take(32) {
            bb(s.len());
            for g in gs.iter().take(40) {
                bb(s.get(*g).map(|i| i.data.len()));
            }
        }
        bb(t.strikes.get(0xFFFFFFFF));
    }
    if let Some(t) = face.tables().os2 {
        bb((t.version, t.panose()));
    }
    if let Some(t) = face.tables().hmtx {
        bb(t.number_of_metrics);
    }
    if let Some(t) = face.tables().avar {
        bb(t.segment_maps.len());
        let mut co = [ttf::NormalizedCoordinate::from(0.5f32); 4];
        for i in [0usize, 1, 3, 100] {
            bb(t.map_coordinate(&mut co, i));
        }
    }
    if let Some(t) = face.tables().fvar {
        for a in t.axes.into_iter().take(100) {
            bb(a);
        }
    }
    for tag in [b"head", b"zzzz"] {
        bb(face
            .raw_face()
            .table(ttf::Tag::from_bytes(tag))
            .map(|d| d.len()));
    }
    bb(format!("{:?}", face).len());
}

/// Selects different values of all axes and calls `f` for each combination.
fn for_each_variation(face: &mut ttf::Face, mut f: impl FnMut(&ttf::Face, usize)) {
    if !face.is_variable() {
        return;
    }

    let axes: Vec<ttf::VariationAxis> = face.variation_axes().into_iter().take(80).collect();
    for round in 0..4 {
        for (i, a) in axes.iter().enumerate() {
            let v = match round {
                0 => a.max_value,
                1 => a.min_value,
                2 => (a.def_value + a.max_value) / 2.0 + 0.37,
                _ => [-1e30, 1e30, f32::NAN, f32::NEG_INFINITY][i % 4],
            };
            bb(face.set_variation(a.tag, v));
        }
        bb(face.set_variation(ttf::Tag::from_bytes(b"zzzz"), 1.0));
        bb(face.has_non_default_variation_coordinates());
        f(face, round);
    }
}

/// Face parsing, metrics, names, code points, images and tables without a target of their own.
pub fn face(data: &[u8]) {
    for_each_face(data, |face| {
        let gs = glyph_sample(face.number_of_glyphs());
        metrics(&face);
        names(&face);
        cmap(&face);
        glyph_metrics(&face, &gs);
        images(&face, &gs);
        stat(&face);
        other_tables(&face, &gs);
    });
}

/// `glyf`, `CFF` and `CFF2` outlines.
pub fn outline(data: &[u8]) {
    for_each_face(data, |face| {
        let gs = glyph_sample(face.number_of_glyphs());
        outlines(&face, &gs);
        cff(&face, &gs);
    });
}

/// Color glyphs, including variable ones.
pub fn color(data: &[u8]) {
    for_each_face(data, |mut face| {
        let gs = glyph_sample(face.number_of_glyphs());
        colr(&face, &gs);
        for_each_variation(&mut face, |face, _| colr(face, &gs));
    });
}

/// `GDEF`, `GSUB`, `GPOS` and `MATH` tables.
pub fn layout(data: &[u8]) {
    for_each_face(data, |mut face| {
        let gs = glyph_sample(face.number_of_glyphs());
        gdef(&face, &gs);
        gsub(&face, &gs);
        gpos(&face, &gs);
        math(&face, &gs);
        // Feature variations and variable devices.
        for_each_variation(&mut face, |face, round| {
            if round == 0 {
                let gs = &gs[..gs.len().min(30)];
                gdef(face, gs);
                gsub(face, gs);
                gpos(face, gs);
            }
        });
    });
}

/// Apple Advanced Typography tables.
pub fn aat(data: &[u8]) {
    for_each_face(data, |face| {
        let gs = glyph_sample(face.number_of_glyphs());
        kern(&face, &gs);
        kerx(&face, &gs);
        morx(&face, &gs);
        aat_misc(&face, &gs);
    });
}

/// Outlines and metrics of variable fonts.
pub fn variations(data: &[u8]) {
    for_each_face(data, |mut face| {
        let gs = glyph_sample(face.number_of_glyphs());
        for_each_variation(&mut face, |face, _| {
            metrics(face);
            metric_offsets(face);
            glyph_metrics(face, &gs);
            outlines(face, &gs);
        });
    });
}
