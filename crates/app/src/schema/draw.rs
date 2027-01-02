//! One row, in the sizes of `solo`, Every kind of row.

use super::{
    Tree,
    group::needs,
    key::{Key, Part},
    message::Message,
    place::{HEADING, Heights, ROW},
    rows::{Mark, Row, What},
    says::{self, AtEnd, Seen, Shown},
};
use crate::{
    parts,
    sidebar::mark,
    strings::{
        agents::{DRAFT, SEEN_IN_DRAFT},
        sources,
    },
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Role, SharedString,
    StatefulInteractiveElement, Styled, StyledText, TestSupportExt,
    assets::IconName,
    base::ElementExt,
    component::{ActiveTheme, h_flex, v_flex},
    div,
    prelude::FluentBuilder,
    px, relative, svg,
};
use tandem_core::Environment;

/// How far in a row begins. Deeper than that nothing moves in any further, because a name needs the room.
const STEPS: [f32; 6] = [12., 28., 44., 62., 82., 102.];
pub(super) const LAST_STEP: usize = STEPS.len() - 1;
/// What a row keeps free at both ends for the line around it when it has the keyboard.
const LINE: f32 = 2.;
/// The kit's rows have 1, which cuts off what is above and below a Vietnamese vowel.
const TEXT_LINE: f32 = 1.5;
/// The sign for a function. The kit has none that looks like one.
const FUNCTION: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="black" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 2.5c-2-.3-2.5.8-2.8 2.5L6.3 10c-.3 1.4-.9 2-2.3 1.7M4.8 5.8h4.6"/></svg>"#;

/// How a row looks besides what it says.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub selected: bool,
    /// The next key is for it, if the rows have the focus.
    pub is_meant: bool,
    /// The next key is for it, and it is drawn so.
    pub has_keys: bool,
    /// Too narrow for words that the icon says too.
    pub narrow: bool,
    pub filtering: bool,
    /// It stays at the top while its place has gone, so it is drawn beside the list.
    pub stuck: Option<Stuck>,
}

#[derive(Clone, Copy)]
pub(super) struct Stuck {
    /// The same row is in the list too. A screen reader should find it once.
    pub twice: bool,
}

pub(super) fn step(of: usize) -> Pixels {
    px(STEPS[of.min(LAST_STEP)])
}

impl Tree {
    pub(super) fn draw_row(&self, at: usize, look: Look, cx: &Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(at) else {
            return div().into_any_element();
        };
        let element = match (&row.what, &self.rename) {
            (What::Message(_, message), _) => self.draw_message(row, message, look, cx),
            (What::Group(group), Some(rename)) if group.name.is_same(&rename.group) => {
                self.draw_rename(row, rename, look, cx)
            }
            (What::Group(_) | What::Unusable(_, true), _) => div()
                .w_full()
                .border_t_1()
                .border_color(theme::palette(cx).line)
                .child(self.draw_line(row, HEADING - px(1.), look, cx))
                .into_any_element(),
            _ => self.draw_line(row, ROW, look, cx),
        };
        self.with_target(at, element, cx)
    }

    fn draw_line(&self, row: &Row, height: Pixels, look: Look, cx: &Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let key = row.key();
        let id = match look.stuck {
            Some(_) => format!("stuck/{}", key.path()).into(),
            None => key.id(),
        };
        let quiet = matches!(row.what, What::Quiet(..));
        let color = match &row.what {
            What::Quiet(..) => palette.text_3,
            What::Schema(schema) if schema.no_access.is_some() => palette.text_3,
            What::System(_) => palette.text_2,
            _ => palette.text,
        };
        let line = h_flex()
            .id(id)
            .map(|line| match look.stuck {
                Some(Stuck { twice: true }) => line,
                _ => self.accessible(line, row, look),
            })
            .test_support()
            .w_full()
            .h(height)
            .pl(step(row.step) - px(LINE))
            .pr(px(12. - LINE))
            .gap(px(6.))
            .border_2()
            .border_color(match look.has_keys {
                true => palette.human.into(),
                false => gpui_kit::transparent_black(),
            })
            .text_size(tokens::size::BODY)
            .line_height(relative(TEXT_LINE))
            .text_color(color)
            .when(look.selected, |line| line.bg(palette.human_tint))
            .when(!look.selected, |line| {
                line.hover(|style| style.bg(palette.hover))
            });
        let (line, seen) = if quiet {
            let words = div().min_w_0().truncate().child(row.name());
            (line.child(words), Seen::ALL)
        } else {
            let (name, name_as_drawn) = name(row, cx);
            let (end, end_as_drawn) = match &row.what {
                What::Group(group) if !group.needs.is_empty() => {
                    (needs(group, palette), Shown::All)
                }
                _ => end(says::at_end(row, look.filtering), look.narrow, palette),
            };
            let line = line
                .children(self.arrow(row, cx))
                .children(icon(row, palette))
                .child(name)
                .children(production(row, palette))
                .children(self.seen_by_agents(row, look.narrow, palette))
                .children(end);
            let seen = Seen {
                name: name_as_drawn,
                end: end_as_drawn,
            };
            (line, seen)
        };
        let line = line.when(self.is_held(row, cx), |line| line.opacity(0.5));
        self.with_drag(line, row, cx)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let key = key.clone();
                    move |tree, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        if let Some(at) = tree.pressed(&key, window, cx) {
                            tree.open_menu(at, event.position, window, cx);
                        }
                    }
                }),
            )
            .on_click(cx.listener({
                let key = key.clone();
                move |tree, event: &ClickEvent, window, cx| tree.clicked(&key, event, window, cx)
            }))
            // It would lie over the menu, which opens where the mouse is.
            .when(self.menu.is_none(), |line| {
                let tree = cx.entity();
                line.tooltip(move |window, cx| {
                    let lines = tree.read(cx).tip(&key, &seen);
                    parts::tip("schema-tip", lines, window, cx)
                })
            })
            .into_any_element()
    }

    /// At the end of a source that agents see.
    fn seen_by_agents(&self, row: &Row, narrow: bool, palette: &Palette) -> Option<AnyElement> {
        let What::Source(_, mark) = &row.what else {
            return None;
        };
        let is_seen = self.branch_of(row).is_some_and(|branch| branch.is_seen);
        if !is_seen || *mark == Mark::Removing {
            return None;
        }
        let draft = h_flex()
            .flex_none()
            .ml_auto()
            .gap(px(5.))
            .text_size(tokens::size::META)
            .text_color(palette.agent)
            .child(div().size(px(6.)).bg(palette.agent))
            .children((!narrow).then_some(DRAFT));
        Some(draft.into_any_element())
    }

    pub(super) fn accessible(
        &self,
        line: gpui_kit::Stateful<Div>,
        row: &Row,
        look: Look,
    ) -> gpui_kit::Stateful<Div> {
        let branch = self.branch_of(row);
        let is_lost = branch.is_some_and(|branch| branch.is_lost());
        let is_seen = branch.is_some_and(|branch| branch.is_seen);
        let says = says::read_out(row, is_lost, look.filtering);
        line.role(Role::TreeItem)
            .aria_label(match (&row.what, is_seen) {
                (What::Source(_, mark), true) if *mark != Mark::Removing => {
                    format!("{says}, {SEEN_IN_DRAFT}")
                }
                _ => says,
            })
            .aria_level(row.level)
            .aria_position_in_set(row.place.0)
            .aria_size_of_set(row.place.1)
            .aria_selected(look.selected)
            .when_some(row.open, |line, open| line.aria_expanded(open))
            .when(look.is_meant, |line| line.aria_active_descendant())
    }

    /// The place before the name. Free if there is nothing to unfold, and not there for a column.
    fn arrow(&self, row: &Row, cx: &Context<Self>) -> Option<AnyElement> {
        if matches!(row.what, What::Column(..)) {
            return None;
        }
        let place = div().flex_none().size(px(14.));
        let Some(open) = row.open else {
            return Some(place.into_any_element());
        };
        let icon = match open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        };
        let key = row.key();
        let arrow = place
            .id("arrow")
            // Easier to hit than what is seen.
            .child(
                div()
                    .id(SharedString::from(format!("arrow/{}", key.path())))
                    .test_support()
                    .m(px(-5.))
                    .p(px(5.))
                    .child(parts::small(icon).text_color(theme::palette(cx).text_3))
                    .on_click(cx.listener(move |tree, _, window, cx| {
                        cx.stop_propagation();
                        if let Some(at) = tree.pressed(&key, window, cx) {
                            tree.fold(at, cx);
                        }
                    })),
            );
        Some(arrow.into_any_element())
    }

    fn draw_message(
        &self,
        row: &Row,
        message: &Message,
        look: Look,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = theme::palette(cx);
        let key = row.key();
        let left = match key {
            Key::Nothing => 28.,
            _ => 48.,
        };
        let heights: Heights = self.place.heights.clone();
        let measured = key.clone();
        let text = message.text.iter().cloned();
        let element = v_flex()
            .id(key.id())
            .role(Role::TreeItem)
            .aria_label(message.says())
            .aria_level(row.level)
            .aria_position_in_set(row.place.0)
            .aria_size_of_set(row.place.1)
            .aria_selected(look.selected)
            .when(look.is_meant, |element| element.aria_active_descendant())
            .test_support()
            .w_full()
            .items_start()
            .gap(px(4.))
            .pt(px(4. - LINE))
            .pb(px(8. - LINE))
            .pl(px(left - LINE))
            .pr(px(12. - LINE))
            .border_2()
            .border_color(match look.has_keys {
                true => palette.human.into(),
                false => gpui_kit::transparent_black(),
            })
            .text_size(tokens::size::BODY)
            .line_height(relative(tokens::line::UI))
            .on_prepaint(move |bounds, _, _| {
                heights
                    .borrow_mut()
                    .insert(measured.clone(), bounds.size.height);
            })
            .child(
                div()
                    .w_full()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(message.title.clone()),
            )
            .children(text.map(|words| div().w_full().text_color(palette.text_2).child(words)))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .mt(px(4.))
                    .children(self.draw_buttons(&key.path(), &message.buttons, cx)),
            )
            .on_click(cx.listener(move |tree, _, window, cx| {
                tree.pressed(&key, window, cx);
            }));
        element.into_any_element()
    }
}

fn icon(row: &Row, palette: &Palette) -> Option<AnyElement> {
    let small = |icon: IconName| {
        let icon = parts::small(icon).text_color(palette.text_3);
        Some(icon.into_any_element())
    };
    let marked = |mark: Mark, icon: IconName| match mark {
        Mark::None | Mark::Waiting | Mark::Removing => small(icon),
        Mark::Reading => {
            let ring = div().id("reading").test_support().flex_none();
            Some(ring.child(parts::ring("ring")).into_any_element())
        }
        Mark::Bad => Some(
            parts::small(IconName::CircleAlert)
                .text_color(palette.error)
                .into_any_element(),
        ),
    };
    let function = || {
        let sign = svg().data(FUNCTION).flex_none().size(px(14.));
        Some(sign.text_color(palette.text_3).into_any_element())
    };
    match &row.what {
        What::Source(source, mark) => {
            let up = match mark {
                Mark::Reading | Mark::Bad => return marked(*mark, IconName::Database),
                Mark::None => None,
                Mark::Waiting => Some(mark::Mark::Waits),
                Mark::Removing => Some(mark::Mark::Removing),
            };
            let icon = mark::icon(source.id, &row.name(), up, palette);
            Some(icon.into_any_element())
        }
        What::Schema(schema) => marked(schema.mark, IconName::Folder),
        What::System(_) => small(IconName::Folder),
        What::Folder(_, _, super::rows::Count::NotRead) => marked(Mark::Bad, IconName::Folder),
        What::Folder(_, which, _) => match which {
            super::key::Folder::Views => small(IconName::PanelTop),
            super::key::Folder::Functions => function(),
            super::key::Folder::Types => small(IconName::Braces),
        },
        What::Extension(..) => small(IconName::Package),
        What::Relation(relation, _) => small(match super::rows::is_view(relation) {
            true => IconName::PanelTop,
            false => IconName::Table2,
        }),
        What::Part(_, Part::Partitions) => small(IconName::Table2),
        What::Part(_, Part::KeysAndIndexes) => small(IconName::Hash),
        What::Function(..) => function(),
        What::Type(..) => small(IconName::Braces),
        What::Unusable(..) => Some(
            parts::small(IconName::TriangleAlert)
                .text_color(palette.warning)
                .into_any_element(),
        ),
        What::Group(_)
        | What::Column(..)
        | What::Key(..)
        | What::Index(..)
        | What::Partition(_)
        | What::Quiet(..)
        | What::Message(..) => None,
    }
}

fn name(row: &Row, cx: &App) -> (Div, Shown) {
    let name = row.name();
    let marks: Vec<_> = marks_as_drawn(row);
    let words = parts::bold(&name, &marks);
    let shown = Shown::As(name, words.layout().clone());
    let place = div().min_w(px(24.)).whitespace_nowrap().overflow_hidden();
    let place = match &row.what {
        What::System(_) | What::Folder(..) | What::Part(..) | What::Extension(..) => {
            place.text_ellipsis()
        }
        // Its table stands above it, and the end tells it from the others.
        What::Partition(_) => place.text_ellipsis_start(),
        _ => place.text_ellipsis_middle(),
    }
    .when(matches!(row.what, What::Group(_)), |place| {
        place.font_weight(FontWeight::SEMIBOLD)
    })
    .when(matches!(row.what, What::Column(..)), |place| {
        place
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(tokens::size::META)
    })
    .child(words);
    (place, shown)
}

/// Behind the name of a source.
fn production(row: &Row, palette: &Palette) -> Option<AnyElement> {
    let What::Source(source, _) = &row.what else {
        return None;
    };
    (source.environment == Environment::Production).then(|| {
        parts::environment(
            ("source-environment", source.id.number()).into(),
            source.environment,
            sources::PROD,
            palette,
        )
        .into_any_element()
    })
}

/// The marks count in the name, and what is drawn has its hidden characters written out.
fn marks_as_drawn(row: &Row) -> Vec<std::ops::Range<usize>> {
    let whole = row.whole_name();
    let drawn = |at: usize| {
        let before = whole.get(..at).unwrap_or(whole);
        parts::hidden::written_out(before).len()
    };
    let marks = row.marks.iter();
    marks
        .map(|mark| drawn(mark.start())..drawn(mark.end()))
        .collect()
}

/// How much sooner than a name the type behind it gives way. With less, the name would lose the smallest part of a pixel
/// at the same time, and a name that does not quite fit has dots in it.
const SOFT: f32 = 1e8;

fn end(end: AtEnd, narrow: bool, palette: &Palette) -> (Option<AnyElement>, Shown) {
    let place = div()
        .ml_auto()
        .whitespace_nowrap()
        .text_size(tokens::size::META)
        .text_color(palette.text_3);
    let (place, shown) = match end {
        AtEnd::Nothing => return (None, Shown::All),
        AtEnd::Word(_) | AtEnd::SoftWord(_) if narrow => return (None, Shown::Nothing),
        AtEnd::Whole(words) => (place.flex_none().child(words), Shown::All),
        AtEnd::Word(word) => (place.flex_none().child(word), Shown::All),
        AtEnd::Soft(words) | AtEnd::SoftWord(words) => {
            let drawn = StyledText::new(words.clone());
            let shown = Shown::As(words, drawn.layout().clone());
            let place = place
                .flex_shrink(SOFT)
                .min_w(px(40.))
                .overflow_hidden()
                .text_ellipsis()
                .text_right()
                .child(drawn);
            (place, shown)
        }
    };
    (Some(place.into_any_element()), shown)
}
