//! Moving a source into another group with the mouse. The field of ⌘G does the same without one.

use super::{
    Tree,
    place::ROW,
    rows::{Mark, Row, What},
};
use crate::{
    parts,
    strings::groups as text,
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, AppContext, Context, IntoElement, ParentElement, Pixels, Point, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Task, Window,
    assets::IconName,
    component::{ActiveTheme, h_flex},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use std::time::Duration;
use tandem_core::{GroupName, SourceId};

/// While a source is held near an end of the rows, they go on this often and this far.
const PULL: (Duration, Pixels) = (Duration::from_millis(16), px(6.));

/// What the mouse takes along.
pub(super) struct Dragged(pub SourceId);

/// Counts only while something is dragged: nobody says when a drag ends elsewhere.
pub(super) struct Held {
    source: SourceId,
    /// The mouse, from the upper end of the rows. `None` beside them.
    y: Option<Pixels>,
    to: Option<Into>,
    _pull: Task<()>,
}

/// Where it would be dropped: into this group, or among the sources that have none.
type Into = Option<GroupName>;

impl Tree {
    /// Without a group there is nowhere to go, and a drag would only look as if there were.
    pub(super) fn can_be_dragged(&self, row: &Row) -> Option<SourceId> {
        match &row.what {
            What::Source(source, mark) if *mark != Mark::Removing => {
                self.has_groups().then_some(source.id)
            }
            _ => None,
        }
    }

    fn hold(&mut self, source: SourceId, cx: &mut Context<Self>) {
        let (every, far) = PULL;
        let pull = cx.spawn(async move |tree, cx| {
            loop {
                cx.background_executor().timer(every).await;
                let goes_on = tree.update(cx, |tree, cx| tree.pull(far, cx));
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        });
        self.held = Some(Held {
            source,
            y: None,
            to: None,
            _pull: pull,
        });
        cx.notify();
    }

    /// The mouse does not move while it waits at an end for the rows to come, so nobody else would ask.
    fn pull(&mut self, far: Pixels, cx: &mut Context<Self>) -> bool {
        if !cx.has_active_drag() {
            self.held = None;
            cx.notify();
            return false;
        }
        let Some(y) = self.held.as_ref().and_then(|held| held.y) else {
            return self.held.is_some();
        };
        let by = match y {
            y if y < px(0.) => px(0.),
            y if y < ROW => -far,
            y if y > self.place.room() - ROW => far,
            _ => px(0.),
        };
        if by != px(0.) {
            self.place.list.scroll_by(by);
            self.aim(cx);
            cx.notify();
        }
        true
    }

    /// The source that is under way, if the mouse still has it.
    fn dragged(&self, cx: &gpui_kit::App) -> Option<&Held> {
        self.held.as_ref().filter(|_| cx.has_active_drag())
    }

    pub(super) fn is_held(&self, row: &Row, cx: &gpui_kit::App) -> bool {
        let held = self.dragged(cx).map(|held| held.source);
        matches!(&row.what, What::Source(source, _) if Some(source.id) == held)
    }

    pub(super) fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let rows = self.place.list.viewport_bounds();
        let y = at.y - rows.top();
        let inside =
            at.x >= rows.left() && at.x < rows.right() && y >= -ROW && y < self.place.room();
        if let Some(held) = &mut self.held {
            held.y = inside.then_some(y);
        }
        self.aim(cx);
    }

    /// Finds out again where it would be dropped.
    fn aim(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.as_ref() else {
            return;
        };
        let own = self.branch(held.source).map(|one| one.source.group.clone());
        let to = held.y.and_then(|y| match y < px(0.) {
            true => self.offers_none(cx).then_some(None),
            false => self.group_of(self.seen_row_at(y)?),
        });
        // Where it is already, nothing would happen.
        let is_own = match (&to, &own) {
            (Some(Some(to)), Some(Some(own))) => to.is_same(own),
            (Some(None), Some(None)) => true,
            _ => false,
        };
        let to = to.filter(|_| !is_own);
        if let Some(held) = &mut self.held
            && held.to != to
        {
            held.to = to;
            cx.notify();
        }
    }

    /// The row that the person sees there, which can be one that stays at the top.
    fn seen_row_at(&self, y: Pixels) -> Option<usize> {
        let stuck = self.place.stuck(&self.rows);
        let mut stuck = stuck.into_iter();
        let at = stuck.find(|(_, top)| y >= *top && y < *top + ROW);
        at.map(|(at, _)| at)
            .or_else(|| self.place.row_at(&self.rows, y))
    }

    /// The group that the selected row is or belongs to, if there is one.
    pub fn group_of_selected(&self) -> Option<GroupName> {
        self.group_of(self.selected?)?
    }

    /// `None` for a row that belongs to no source and no group.
    fn group_of(&self, at: usize) -> Option<Into> {
        let mut next = Some(at);
        while let Some(row) = next.and_then(|at| self.rows.get(at)) {
            match &row.what {
                What::Group(group) => return Some(Some(group.name.clone())),
                What::Source(source, _) => return Some(source.group.clone()),
                _ => next = row.parent,
            }
        }
        None
    }

    pub(super) fn drop_here(&mut self, source: SourceId, cx: &mut Context<Self>) {
        cx.notify();
        if let Some(to) = self.held.take().and_then(|held| held.to) {
            self.move_source(source, to, cx);
        }
    }

    /// Whether the row that stands for no group is there, because no source is without one.
    fn offers_none(&self, cx: &gpui_kit::App) -> bool {
        let is_loose = |row: &Row| row.level == 1 && matches!(row.what, What::Source(..));
        self.dragged(cx).is_some() && !self.rows.iter().any(is_loose)
    }

    // ------------------------------------------------------------ drawing

    /// The row takes a source along that somebody pulls at.
    pub(super) fn with_drag(
        &self,
        line: parts::Said,
        row: &Row,
        cx: &Context<Self>,
    ) -> parts::Said {
        let Some(source) = self.can_be_dragged(row) else {
            return line;
        };
        let (tree, name) = (cx.weak_entity(), row.name());
        line.on_drag(Dragged(source), move |_, offset, _, cx| {
            // Otherwise the window is going.
            let _ = tree.update(cx, |tree, cx| tree.hold(source, cx));
            let name = name.clone();
            cx.new(|_| Ghost { name, offset })
        })
    }

    /// Shows that the source would come into the group of this row. All its rows together have one line around them.
    pub(super) fn with_target(&self, at: usize, row: AnyElement, cx: &Context<Self>) -> AnyElement {
        let Some(to) = self.dragged(cx).and_then(|held| held.to.as_ref()) else {
            return row;
        };
        let is_in = |at: Option<usize>| at.and_then(|at| self.group_of(at)).as_ref() == Some(to);
        if !is_in(Some(at)) {
            return row;
        }
        let (first, last) = (!is_in(at.checked_sub(1)), !is_in(Some(at + 1)));
        let palette = theme::palette(cx);
        div()
            .relative()
            .w_full()
            .bg(palette.human_tint)
            .child(row)
            .child(around(first, last, palette.human))
            .into_any_element()
    }

    /// Above the rows while something is dragged that could only go from one group to another otherwise.
    pub(super) fn draw_none(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.offers_none(cx) {
            return None;
        }
        let palette = theme::palette(cx);
        let is_target = matches!(self.dragged(cx), Some(Held { to: Some(None), .. }));
        let row = parts::said("group-none", Role::Label, text::NO_GROUP)
            .relative()
            .flex_none()
            .w_full()
            .h(ROW)
            .pl(px(32.))
            .text_size(tokens::size::BODY)
            .line_height(ROW)
            .text_color(palette.text_2)
            .when(is_target, |row| {
                row.bg(palette.human_tint)
                    .child(around(true, true, palette.human))
            })
            .child(text::NO_GROUP);
        Some(row.into_any_element())
    }
}

fn around(first: bool, last: bool, color: tokens::Color) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .border_color(color)
        .border_l_2()
        .border_r_2()
        .when(first, |line| line.border_t_2())
        .when(last, |line| line.border_b_2())
}

/// The source, as it hangs at the mouse.
struct Ghost {
    name: SharedString,
    /// Where in its row it was taken.
    offset: Point<Pixels>,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        // Outside of the window's own view nothing passes the font on.
        let font = cx.theme().font_family.clone();
        // Beside the mouse, so that the row under it can be seen.
        div()
            .font_family(font)
            .pl(self.offset.x + px(12.))
            .pt(self.offset.y + px(4.))
            .child(
                h_flex()
                    .h(px(26.))
                    .max_w(px(236.))
                    .px(px(10.))
                    .gap(px(6.))
                    .border_1()
                    .border_color(palette.line_strong)
                    .rounded(tokens::radius::CONTROL)
                    .bg(palette.raised)
                    .shadow(theme::shadow())
                    .text_color(palette.text)
                    .text_size(tokens::size::BODY)
                    .line_height(relative(1.5))
                    .child(parts::small(IconName::Database).text_color(palette.text_3))
                    .child(div().min_w_0().truncate().child(self.name.clone())),
            )
    }
}
