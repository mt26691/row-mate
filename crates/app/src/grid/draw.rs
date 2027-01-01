//! Draws one value in its cell. An element of its own, because a frame has up to a thousand of them, and because text
//! that does not fit has to end in a mark that no value can contain.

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
use std::{panic::Location, sync::Arc};

/// On both sides of the text.
pub const PADDING: Pixels = px(10.);
/// The line on the right of each cell.
pub const EDGE: Pixels = px(1.);
/// Around the word in the place of an empty text, and around the mark of a text that is cut.
const LABEL_PADDING: Pixels = px(5.);
const LABEL_HEIGHT: Pixels = px(18.);
const LABEL_CORNER: Pixels = px(3.);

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
        let text = match &self.look {
            Look::Null => self.shape_null(window).width(),
            Look::Empty => self.shape_empty(window).width() + LABEL_PADDING * 2. + EDGE * 2.,
            Look::Text(text) => self.shape(text, window).width(),
        };
        let edge = if self.edge { EDGE } else { px(0.) };
        // Text is measured in fractions of a pixel, and cells have whole ones.
        (text + self.padding.0 + self.padding.1 + edge).ceil()
    }

    fn shape(&self, text: &Text, window: &Window) -> ShapedLine {
        let Ink { font, size, color } = &self.ink;
        let plain = |len| TextRun {
            len,
            font: font.clone(),
            color: *color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::with_capacity(text.marks.len() * 2 + 1);
        let mut from = 0;
        for mark in &text.marks {
            runs.push(plain(mark.start - from));
            runs.push(TextRun {
                color: self.palette.text_3.into(),
                background_color: Some(self.palette.hover.into()),
                ..plain(mark.len())
            });
            from = mark.end;
        }
        runs.push(plain(text.shown.len() - from));
        runs.retain(|run| run.len > 0);
        let text = SharedString::from(text.shown.clone());
        window.text_system().shape_line(text, *size, &runs, None)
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

    fn shape_null(&self, window: &Window) -> ShapedLine {
        Self::shape_word(words::NULL, &self.quiet, window)
    }

    fn shape_empty(&self, window: &Window) -> ShapedLine {
        let ink = Ink {
            font: self.label.clone(),
            size: tokens::size::META,
            color: self.quiet.color,
        };
        Self::shape_word(words::EMPTY, &ink, window)
    }

    fn shape_more(&self, window: &Window) -> ShapedLine {
        let ink = Ink {
            color: self.palette.text_2.into(),
            ..self.ink.clone()
        };
        Self::shape_word("…", &ink, window)
    }

    fn paint_line(
        &self,
        line: &ShapedLine,
        x: Pixels,
        room: Room,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = (self.ink.size * 1.5).round();
        let y = room.top + ((room.height - height) / 2.).round();
        let origin = point(x, y);
        // The only error is a glyph that the system cannot draw, and the next one still can be.
        let _ = line.paint_background(origin, height, TextAlign::Left, None, window, cx);
        let _ = line.paint(origin, height, TextAlign::Left, None, window, cx);
    }

    fn paint_text(
        &self,
        text: &Text,
        line: &ShapedLine,
        room: Room,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !text.cut && line.width() <= room.width {
            let x = match self.right {
                true => room.left + room.width - line.width(),
                false => room.left,
            };
            return self.paint_line(line, x, room, window, cx);
        }
        let more = self.shape_more(window);
        let patch = more.width() + LABEL_PADDING;
        let end = (room.width - patch).max(px(0.));
        // No half letters, because half an `8` looks like a `3`.
        let end = match line.index_for_x(end) {
            Some(index) => line.x_for_index(index).min(end).max(px(0.)),
            None => end.min(line.width()),
        };
        let bounds = Bounds::new(point(room.left, room.top), size(end, room.height));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.paint_line(line, room.left, room, window, cx);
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
        self.paint_line(&more, x, room, window, cx);
    }

    fn paint_empty(&self, line: &ShapedLine, room: Room, window: &mut Window, cx: &mut App) {
        let width = line.width() + LABEL_PADDING * 2. + EDGE * 2.;
        let x = match self.right {
            true => room.left + room.width - width,
            false => room.left,
        };
        let y = room.top + ((room.height - LABEL_HEIGHT) / 2.).round();
        window.paint_quad(quad(
            Bounds::new(point(x, y), size(width, LABEL_HEIGHT)),
            LABEL_CORNER,
            gpui_kit::transparent_black(),
            EDGE,
            self.palette.line_strong,
            BorderStyle::Dashed,
        ));
        self.paint_line(line, x + LABEL_PADDING + EDGE, room, window, cx);
    }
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
    type PrepaintState = ShapedLine;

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
    ) -> ShapedLine {
        match &self.look {
            Look::Null => self.shape_null(window),
            Look::Empty => self.shape_empty(window),
            Look::Text(text) => self.shape(text, window),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        line: &mut ShapedLine,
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
        window.with_content_mask(Some(ContentMask { bounds }), |window| match &self.look {
            Look::Null => {
                let x = match self.right {
                    true => room.left + room.width - line.width(),
                    false => room.left,
                };
                self.paint_line(line, x, room, window, cx);
            }
            Look::Empty => self.paint_empty(line, room, window, cx),
            Look::Text(text) => self.paint_text(text, line, room, window, cx),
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
