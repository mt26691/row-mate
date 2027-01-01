//! Draws one value in its cell. An element of its own, because a frame has up to a thousand of them, and because text
//! that does not fit has to end in a mark that no value can contain.
//!
//! **A value is drawn whole, or a mark says that it is not.** The text system of Linux leaves out the number at the
//! start of `100 درهم` and says nothing, see "Text that is not drawn" in `knowledge/facts/gpui-kit.md`. So every line is
//! compared with its text before it is painted.

use super::value::{Look, Text};
use crate::{
    strings::grid as words,
    theme::tokens::{self, Palette},
};
use gpui_kit::{
    App, BorderStyle, Bounds, ContentMask, Element, ElementId, Font, FontFeatures, FontStyle,
    FontWeight, GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels, ShapedLine,
    SharedString, Style, TextAlign, TextRun, Window, component::ActiveTheme, fill, font, point, px,
    quad, relative, size,
};
use std::{ops::Range, panic::Location, sync::Arc};
use unicode_bidi::{Direction, get_base_direction};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// On both sides of the text.
pub const PADDING: Pixels = px(10.);
/// The line on the right of each cell.
pub const EDGE: Pixels = px(1.);
/// Around the word in the place of an empty text, and around the mark of a text that is cut.
const LABEL_PADDING: Pixels = px(5.);
const LABEL_HEIGHT: Pixels = px(18.);
const LABEL_CORNER: Pixels = px(3.);

/// Invisible, and a letter that is written from right to left.
const FROM_THE_RIGHT: &str = "\u{200f}";

/// The fonts of the grid. A value and its column name stand in different ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Faces {
    pub value: Font,
    pub null: Font,
    pub name: Font,
    pub label: Font,
}

impl Faces {
    pub fn of(cx: &App) -> Self {
        // Ligatures off, or `>=` in a value would be one sign. GPUI's own list leaves out `liga`.
        let off = ["calt", "liga", "clig", "dlig"].map(|feature| (feature.to_owned(), 0));
        let features = FontFeatures(Arc::new(
            off.into_iter().chain([("tnum".to_owned(), 1)]).collect(),
        ));
        let face = |family: &SharedString| Font {
            features: features.clone(),
            ..font(family.clone())
        };
        let (value, label) = (
            face(&cx.theme().mono_font_family),
            face(&cx.theme().font_family),
        );
        Self {
            null: Font {
                style: FontStyle::Italic,
                ..value.clone()
            },
            name: Font {
                weight: FontWeight::SEMIBOLD,
                ..label.clone()
            },
            value,
            label,
        }
    }
}

/// How one line of the grid is written.
#[derive(Clone)]
pub struct Ink {
    pub font: Font,
    pub size: Pixels,
    pub color: Hsla,
}

pub struct Drawn {
    look: Look,
    ink: Ink,
    /// For NULL and for the word in the place of an empty text.
    quiet: Ink,
    label: Font,
    palette: &'static Palette,
    right: bool,
    padding: (Pixels, Pixels),
    edge: bool,
    active: bool,
}

impl Drawn {
    /// A value in a cell.
    pub fn value(look: Look, faces: &Faces, palette: &'static Palette) -> Self {
        Self {
            look,
            ink: Ink {
                font: faces.value.clone(),
                size: tokens::size::BODY,
                color: palette.text.into(),
            },
            quiet: Ink {
                font: faces.null.clone(),
                size: tokens::size::BODY,
                color: palette.text_3.into(),
            },
            label: faces.label.clone(),
            palette,
            right: false,
            padding: (PADDING, PADDING),
            edge: true,
            active: false,
        }
    }

    /// Something else that is written in the grid, without a line on its right.
    pub fn plain(text: Text, ink: Ink, faces: &Faces, palette: &'static Palette) -> Self {
        Self {
            ink,
            edge: false,
            padding: (px(0.), px(0.)),
            ..Self::value(Look::Text(text), faces, palette)
        }
    }

    /// With the line on the right that every cell has.
    pub fn edge(mut self) -> Self {
        self.edge = true;
        self
    }

    pub fn right(mut self, right: bool) -> Self {
        self.right = right;
        self
    }

    pub fn padding(mut self, left: Pixels, right: Pixels) -> Self {
        self.padding = (left, right);
        self
    }

    /// Where the next key of the person goes.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// How wide a cell has to be to show all of it.
    pub fn width(&self, window: &Window) -> Pixels {
        let framed = LABEL_PADDING * 2. + EDGE * 2.;
        let text = match (self.line(window), &self.look) {
            (Some(line), Look::Empty) => line.width() + framed,
            (Some(line), _) => line.width(),
            (None, _) => self.shape_label(words::NOT_DRAWN, window).width() + framed,
        };
        let edge = if self.edge { EDGE } else { px(0.) };
        // Text is measured in fractions of a pixel, and cells have whole ones.
        (text + self.padding.0 + self.padding.1 + edge).ceil()
    }

    /// `None` if the text system leaves out a part of the text.
    fn line(&self, window: &Window) -> Option<ShapedLine> {
        let text = match &self.look {
            Look::Null => return Some(Self::shape_word(words::NULL, &self.quiet, window)),
            Look::Empty => return Some(self.shape_label(words::EMPTY, window)),
            Look::Text(text) => text,
        };
        let whole =
            |before| Some(self.shape(before, text, window)).filter(|line| is_whole(line, before));
        // What the text system of Linux loses is a number in front of the first letter of such a line. With a letter
        // in front of the number all is there, and nothing changes its place, because this one has the direction that
        // the line has already.
        whole("").or_else(|| goes_left(&text.shown).then(|| whole(FROM_THE_RIGHT))?)
    }

    fn shape(&self, before: &str, text: &Text, window: &Window) -> ShapedLine {
        let Ink { font, size, color } = &self.ink;
        let plain = |len| TextRun {
            len,
            font: font.clone(),
            color: *color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::with_capacity(text.marks.len() * 2 + 2);
        runs.push(plain(before.len()));
        let mut from = 0;
        for mark in &text.marks {
            runs.push(plain(mark.start - from));
            runs.push(TextRun {
                color: self.palette.text_3.into(),
                ..plain(mark.len())
            });
            from = mark.end;
        }
        runs.push(plain(text.shown.len() - from));
        runs.retain(|run| run.len > 0);
        let text = format!("{before}{}", text.shown);
        window
            .text_system()
            .shape_line(text.into(), *size, &runs, None)
    }

    fn shape_word(word: &'static str, ink: &Ink, window: &Window) -> ShapedLine {
        let run = TextRun {
            len: word.len(),
            font: ink.font.clone(),
            color: ink.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = window.text_system();
        text.shape_line(word.into(), ink.size, &[run], None)
    }

    fn shape_label(&self, word: &'static str, window: &Window) -> ShapedLine {
        let ink = Ink {
            font: self.label.clone(),
            size: tokens::size::META,
            color: self.quiet.color,
        };
        Self::shape_word(word, &ink, window)
    }

    fn shape_more(&self, window: &Window) -> ShapedLine {
        let ink = Ink {
            color: self.palette.text_2.into(),
            ..self.ink.clone()
        };
        Self::shape_word("…", &ink, window)
    }

    /// Answers whether all of it was painted. GPUI stops at the first glyph that it cannot paint.
    fn paint_line(
        &self,
        line: &ShapedLine,
        x: Pixels,
        room: Room,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let (top, height) = self.line_box(room);
        line.paint(point(x, top), height, TextAlign::Left, None, window, cx)
            .is_ok()
    }

    /// The same for the value, with the patches under its marks.
    fn paint_value(
        &self,
        text: &Text,
        line: &ShapedLine,
        x: Pixels,
        room: Room,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let (top, height) = self.line_box(room);
        for patch in patches(text, line) {
            let at = point(x + patch.start, top);
            let bounds = Bounds::new(at, size(patch.end - patch.start, height));
            window.paint_quad(fill(bounds, self.palette.hover));
        }
        self.paint_line(line, x, room, window, cx)
    }

    /// Where a line begins from above, and how high it is.
    fn line_box(&self, room: Room) -> (Pixels, Pixels) {
        let height = (self.ink.size * 1.5).round();
        (room.top + ((room.height - height) / 2.).round(), height)
    }

    fn paint_text(
        &self,
        text: &Text,
        line: &ShapedLine,
        room: Room,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !text.cut && line.width() <= room.width {
            let x = self.start(line.width(), room);
            return self.paint_value(text, line, x, room, window, cx);
        }
        let more = self.shape_more(window);
        let patch = more.width() + LABEL_PADDING;
        let end = whole_letters(line, (room.width - patch).max(px(0.)));
        let bounds = Bounds::new(point(room.left, room.top), size(end, room.height));
        let painted = window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.paint_value(text, line, room.left, room, window, cx)
        });
        let at = point(
            room.left + end,
            room.top + ((room.height - LABEL_HEIGHT) / 2.).round(),
        );
        window.paint_quad(fill(
            Bounds::new(at, size(patch, LABEL_HEIGHT)),
            self.palette.hover,
        ));
        let x = at.x + LABEL_PADDING / 2.;
        // Without its dots the patch still says it.
        self.paint_line(&more, x, room, window, cx);
        painted
    }

    /// A word of ours in the place of a value, in a frame that no value has.
    fn paint_label(&self, line: &ShapedLine, room: Room, window: &mut Window, cx: &mut App) {
        let width = line.width() + LABEL_PADDING * 2. + EDGE * 2.;
        let x = self.start(width, room);
        let y = room.top + ((room.height - LABEL_HEIGHT) / 2.).round();
        window.paint_quad(quad(
            Bounds::new(point(x, y), size(width, LABEL_HEIGHT)),
            LABEL_CORNER,
            gpui_kit::transparent_black(),
            EDGE,
            self.palette.line_strong,
            BorderStyle::Dashed,
        ));
        // Without its word the frame still says that this is no value.
        self.paint_line(line, x + LABEL_PADDING + EDGE, room, window, cx);
    }

    /// Over whatever has been painted of the value, because a part of it would pass for all of it.
    fn paint_not_drawn(&self, room: Room, window: &mut Window, cx: &mut App) {
        let bounds = Bounds::new(point(room.left, room.top), size(room.width, room.height));
        window.paint_quad(fill(bounds, self.palette.hover));
        let line = self.shape_label(words::NOT_DRAWN, window);
        self.paint_label(&line, room, window, cx);
    }

    /// Where something as wide as this begins.
    fn start(&self, width: Pixels, room: Room) -> Pixels {
        match self.right {
            true => room.left + room.width - width,
            false => room.left,
        }
    }
}

/// Whether the line has a glyph for every character behind `before`. Asked for every value in every frame.
fn is_whole(line: &ShapedLine, before: &str) -> bool {
    let glyphs = || {
        let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
        glyphs.map(|glyph| glyph.index)
    };
    let text = || line.text.char_indices();
    if glyphs().eq(text().map(|(at, _)| at)) {
        return true;
    }
    let mut drawn: Vec<usize> = glyphs().collect();
    drawn.sort_unstable();
    text()
        .skip_while(|(at, _)| *at < before.len())
        .all(|(at, character)| {
            drawn.binary_search(&at).is_ok() || (at > before.len() && joins(character))
        })
}

/// Whether it can be one shape with the character before it, and then has no glyph of its own: accents, emoji of
/// several characters, and letters of the scripts that connect them. Never a digit, a sign, or a letter of a script that
/// keeps them apart. The grid has ligatures such as `fi` switched off.
fn joins(character: char) -> bool {
    use GeneralCategory::{
        EnclosingMark, ModifierLetter, NonspacingMark, OtherLetter, SpacingMark,
    };
    match character {
        ' '..='~' => false,
        // Flags, colours of skin, and the two sound marks of half-width Japanese.
        '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{ff9e}' | '\u{ff9f}' => true,
        _ => match character.general_category() {
            NonspacingMark | SpacingMark | EnclosingMark => true,
            // From Arabic to the scripts of India, South-East Asia and the single parts of Korean syllables.
            OtherLetter | ModifierLetter => matches!(
                character,
                '\u{600}'..='\u{1cff}'
                    | '\u{a800}'..='\u{abff}'
                    | '\u{d7b0}'..='\u{d7ff}'
                    | '\u{fb50}'..='\u{fdff}'
                    | '\u{fe70}'..='\u{feff}'
                    | '\u{10a00}'..='\u{11fff}'
                    | '\u{1e900}'..='\u{1e95f}'
            ),
            _ => false,
        },
    }
}

/// Whether the line is written from right to left. The text system asks the same library, and a sign such as `﷼`
/// decides it as well as a letter.
fn goes_left(text: &str) -> bool {
    get_base_direction(text) == Direction::Rtl
}

/// From where to where the marks of a text stand in its line. GPUI can paint a background too, but not where the text goes
/// from right to left.
fn patches(text: &Text, line: &ShapedLine) -> Vec<Range<Pixels>> {
    let mut patches: Vec<Range<Pixels>> = Vec::new();
    if text.marks.is_empty() {
        return patches;
    }
    let before = line.text.len().saturating_sub(text.shown.len());
    let is_marked = |index: usize| {
        let mark = text
            .marks
            .partition_point(|mark| mark.end + before <= index);
        let mark = text.marks.get(mark);
        mark.is_some_and(|mark| mark.start + before <= index)
    };
    let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
    let mut glyphs: Vec<_> = glyphs
        .map(|glyph| (glyph.position.x, glyph.index))
        .collect();
    glyphs.sort_unstable();
    for (at, (start, index)) in glyphs.iter().enumerate() {
        if !is_marked(*index) {
            continue;
        }
        let end = glyphs.get(at + 1).map_or(line.width(), |next| next.0);
        match patches.last_mut() {
            Some(last) if last.end == *start => last.end = end,
            _ => patches.push(*start..end),
        }
    }
    patches
}

/// How much of a line fits without a half letter, because half an `8` looks like a `3`. Not with `index_for_x` of GPUI,
/// which takes a line from right to left for a line from left to right.
fn whole_letters(line: &ShapedLine, room: Pixels) -> Pixels {
    if room >= line.width() {
        return line.width();
    }
    let glyphs = || {
        let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
        glyphs.map(|glyph| (glyph.position.x, glyph.index))
    };
    let begun = glyphs().filter(|(start, _)| *start <= room);
    let Some((_, letter)) = begun.max_by_key(|(start, _)| *start) else {
        return px(0.);
    };
    // The accents of a letter begin further right than the letter.
    let of_letter = glyphs().filter(|(_, index)| *index == letter);
    let start = of_letter.map(|(start, _)| start).min();
    start.unwrap_or_default().max(px(0.))
}

/// Where the text may stand.
#[derive(Clone, Copy)]
struct Room {
    left: Pixels,
    top: Pixels,
    width: Pixels,
    height: Pixels,
}

impl Element for Drawn {
    type RequestLayoutState = ();
    type PrepaintState = Option<ShapedLine>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        style.min_size.width = px(0.).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Option<ShapedLine> {
        self.line(window)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        line: &mut Option<ShapedLine>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let edge = if self.edge { EDGE } else { px(0.) };
        let (left, right) = self.padding;
        let room = Room {
            left: bounds.left() + left,
            top: bounds.top(),
            width: (bounds.size.width - left - right - edge).max(px(0.)),
            height: bounds.size.height,
        };
        // Whatever is in the text, it ends with its cell.
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let painted = match (line, &self.look) {
                (None, _) => false,
                (Some(line), Look::Empty) => {
                    self.paint_label(line, room, window, cx);
                    true
                }
                (Some(line), Look::Null) => {
                    self.paint_line(line, self.start(line.width(), room), room, window, cx)
                }
                (Some(line), Look::Text(text)) => self.paint_text(text, line, room, window, cx),
            };
            if !painted {
                self.paint_not_drawn(room, window, cx);
            }
        });
        if self.edge {
            let at = point(bounds.right() - EDGE, bounds.top());
            let line = Bounds::new(at, size(EDGE, bounds.size.height));
            window.paint_quad(fill(line, self.palette.line));
        }
        if self.active {
            window.paint_quad(quad(
                bounds,
                px(0.),
                gpui_kit::transparent_black(),
                px(2.),
                self.palette.human,
                BorderStyle::Solid,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{grid::value, theme};
    use gpui_kit::{
        AvailableSpace, DevicePixels, FontId, FontMetrics, FontRun, GlyphId, LineLayout,
        NoopTextSystem, PlatformTextSystem, RenderGlyphParams, ShapedGlyphs, Size, TestAppContext,
        TestDispatcher, TextRenderingMode, VisualTestContext,
    };
    use std::{borrow::Cow, sync::Mutex};
    use tandem_runtime::{Cell, ColumnKind};

    type Outcome<T> = gpui_kit::Result<T>;

    /// A text system with a fault, which also remembers what it was asked for.
    struct Faulty {
        whole: NoopTextSystem,
        /// It leaves this one out of a line.
        loses: char,
        /// It cannot paint what takes two units of UTF-16, as if the graphics card had no room for it.
        paints_all: bool,
        asked: Mutex<Vec<String>>,
    }

    impl PlatformTextSystem for Faulty {
        fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Outcome<()> {
            self.whole.add_fonts(fonts)
        }

        fn all_font_names(&self) -> Vec<String> {
            self.whole.all_font_names()
        }

        fn font_id(&self, font: &Font) -> Outcome<FontId> {
            self.whole.font_id(font)
        }

        fn font_metrics(&self, font: FontId) -> FontMetrics {
            self.whole.font_metrics(font)
        }

        fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Outcome<Bounds<f32>> {
            self.whole.typographic_bounds(font, glyph)
        }

        fn advance(&self, font: FontId, glyph: GlyphId) -> Outcome<Size<f32>> {
            self.whole.advance(font, glyph)
        }

        fn glyph_for_char(&self, font: FontId, character: char) -> Option<GlyphId> {
            self.whole.glyph_for_char(font, character)
        }

        fn glyph_raster_bounds(&self, glyph: &RenderGlyphParams) -> Outcome<Bounds<DevicePixels>> {
            match glyph.glyph_id {
                GlyphId(2) if !self.paints_all => Err(gpui_kit::private::anyhow::anyhow!("full")),
                _ => self.whole.glyph_raster_bounds(glyph),
            }
        }

        fn rasterize_glyph(
            &self,
            glyph: &RenderGlyphParams,
            bounds: Bounds<DevicePixels>,
        ) -> Outcome<(Size<DevicePixels>, Vec<u8>)> {
            self.whole.rasterize_glyph(glyph, bounds)
        }

        fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
            self.asked.lock().unwrap().push(text.to_owned());
            let mut line = self.whole.layout_line(text, size, runs);
            for run in &mut line.runs {
                let kept = run.glyphs.iter().cloned();
                let kept = kept.filter(|glyph| !text[glyph.index..].starts_with(self.loses));
                run.glyphs = ShapedGlyphs::from_vec(kept.collect());
            }
            line
        }

        fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
            self.whole.recommended_rendering_mode(font, size)
        }
    }

    fn with(system: Arc<dyn PlatformTextSystem>, test: impl FnOnce(&mut VisualTestContext)) {
        let dispatcher = TestDispatcher::new(0);
        let mut cx = TestAppContext::build_with_text_system(dispatcher, None, system);
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(cx).unwrap();
        });
        test(cx.add_empty_window());
    }

    fn drawn(text: &str, cx: &mut VisualTestContext) -> Drawn {
        let look = value::look(Cell::Text(text), ColumnKind::Text, 200);
        cx.update(|_, cx| Drawn::value(look, &Faces::of(cx), theme::palette(cx)))
    }

    fn line(text: &str, cx: &mut VisualTestContext) -> Option<ShapedLine> {
        let drawn = drawn(text, cx);
        cx.update(|window, _| drawn.line(window))
    }

    /// Draws it in a cell, and answers which texts the text system had to lay out for it.
    fn paints(text: &str, loses: char, paints_all: bool) -> Vec<String> {
        let system = Arc::new(Faulty {
            whole: NoopTextSystem,
            loses,
            paints_all,
            asked: Mutex::default(),
        });
        with(system.clone(), |cx| {
            let drawn = drawn(text, cx);
            system.asked.lock().unwrap().clear();
            let space = size(px(400.), px(28.)).map(AvailableSpace::Definite);
            cx.draw(point(px(0.), px(0.)), space, |_, _| drawn);
        });
        let asked = system.asked.lock().unwrap();
        asked.clone()
    }

    #[test]
    fn a_line_with_a_hole_is_not_drawn_as_if_it_were_whole() {
        let mark = words::NOT_DRAWN.to_owned();
        for whole in ["1500", "Nguyễn 👍 订单", "a\tb", ""] {
            assert!(!paints(whole, '#', true).contains(&mark), "{whole}");
        }
        for (torn, loses) in [
            ("1500", '5'),
            ("1500", '1'),
            ("order #4711", '#'),
            ("Nguyễn Thị", 'ễ'),
            ("订单 已付款", '付'),
            // A mark of ours is part of the line too.
            ("a\tb", '→'),
            ("١٥٠٠ درهم", '٥'),
        ] {
            assert!(paints(torn, loses, true).contains(&mark), "{torn}");
        }
        // GPUI stops at the first glyph that it cannot paint, and leaves out all behind it.
        assert!(paints("👍 1500", '#', false).contains(&mark));
    }

    /// The system that Linux has, with the fonts of this machine. The coverage does not depend on them, because a letter
    /// without a font is a box.
    #[cfg(target_os = "linux")]
    fn on_linux(test: impl FnOnce(&mut VisualTestContext)) {
        with(
            Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("")),
            test,
        );
    }

    /// Where each character of the text begins on the screen, in the order of the text.
    #[cfg(target_os = "linux")]
    fn places(text: &str, line: &ShapedLine) -> Vec<Option<Pixels>> {
        let before = line.text.find(text).unwrap();
        let glyphs: Vec<_> = line.runs.iter().flat_map(|run| run.glyphs.iter()).collect();
        text.char_indices()
            .map(|(at, _)| {
                let glyph = glyphs.iter().find(|glyph| glyph.index == before + at)?;
                Some(glyph.position.x)
            })
            .collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_number_before_hebrew_or_arabic_is_drawn() {
        on_linux(|cx| {
            for (number, rest) in [
                ("100", " درهم"),
                ("1,500.00", " درهم"),
                ("١٥٠٠", " درهم"),
                ("2027-01-01", " א"),
                ("#4711", " א"),
                ("7", "א"),
                ("200 100", " א"),
                ("-5", " שלום"),
                ("+84 912 345 678", " א"),
                // No letter stands in these, and still they go from right to left.
                ("100", " ﷼"),
                ("12", "؟"),
                ("7", " ״"),
            ] {
                let text = format!("{number}{rest}");
                let line = line(&text, cx).expect(&text);
                let places = places(&text, &line);
                assert!(places.iter().all(Option::is_some), "{text}: {places:?}");
                // To the right of the word, as a person who reads from right to left expects it.
                let (number, rest) = places.split_at(number.chars().count());
                assert!(number.iter().min() > rest.iter().max(), "{text}");
                let right = number.iter().max().copied().flatten();
                assert!(right < Some(line.width()), "{text}");
            }
        });
    }

    /// The patch is what tells a tab from the arrow that somebody has written.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_mark_has_its_patch_whichever_way_the_text_goes() {
        on_linux(|cx| {
            for (text, marks) in [
                ("a\tb", 1),
                ("א\tב", 1),
                ("a א\tב c", 1),
                ("12\tא\u{200b}ב", 2),
                ("  12 א ", 2),
                ("a\t\u{200b}b", 1),
                ("א→ב", 0),
            ] {
                let drawn = drawn(text, cx);
                let Look::Text(look) = &drawn.look else {
                    panic!("{text}");
                };
                let line = cx.update(|window, _| drawn.line(window)).expect(text);
                let patches = patches(look, &line);
                assert_eq!(patches.len(), marks, "{text}");
                let before = line.text.len() - look.shown.len();
                for glyph in line.runs.iter().flat_map(|run| run.glyphs.iter()) {
                    let x = glyph.position.x + px(1.);
                    let marked = look.marks.iter().any(|mark| {
                        glyph.index >= before && mark.contains(&(glyph.index - before))
                    });
                    let patched = patches.iter().any(|patch| patch.contains(&x));
                    assert_eq!(patched, marked, "{text}: {}", glyph.index);
                }
            }
        });
    }

    /// A narrow cell shows as much as fits, whichever way the text goes, and never less than it could.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_cut_line_ends_between_two_letters() {
        on_linux(|cx| {
            for text in [
                "SELECT amount FROM orders",
                "שלום שלום שלום",
                "q\u{303}q\u{303}q\u{303}q\u{303}q\u{303}q\u{303}",
            ] {
                let line = line(text, cx).expect(text);
                let room = px(40.);
                let end = whole_letters(&line, room);
                assert!(end <= room && end > room - px(13.), "{text}: {end}");
            }
        });
    }

    /// Several characters can be one shape, and then only the first of them has a place.
    #[cfg(target_os = "linux")]
    #[test]
    fn letters_that_join_are_no_hole() {
        on_linux(|cx| {
            for text in [
                "لا إله، لله",
                "क्षत्रिय हिन्दी",
                "ที่นี่ น้ำ",
                "ខ្មែរ မြန်မာ தமிழ்",
                "한국어 가",
                "ｶﾌﾞｼｷｶﾞｲｼｬ ﾔﾏﾀﾞ ﾊﾟ",
                "2027؛ ok",
                "👍🏽 🇻🇳 🇯🇵",
                "q\u{303} Nguyễn Thị Hằng",
                "fi ffl != -> >=",
                "INV 200 א",
                "12 א 34 ב 56",
                "עברית ‎",
                "الف١٢٣ب",
            ] {
                assert!(line(text, cx).is_some(), "{text}");
            }
        });
    }
}
