//! The field that gives a source its group: the names that exist below it, and a new name makes a new group.

use crate::{
    desk::Desk,
    groups,
    parts::{self, Tone, find::plain, note},
    strings::groups as text,
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription,
    TestSupportExt, Window,
    assets::IconName,
    base::ElementExt,
    component::{
        h_flex,
        input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
        live_region::LiveRegion,
        tooltip::Tooltip,
        v_flex,
    },
    deferred, div,
    prelude::FluentBuilder,
    px, relative,
};
use std::{cell::Cell, rc::Rc};
use tandem_core::{BadGroupName, GroupName};

const ROW: f32 = 26.;
/// So many names are there without scrolling.
const ROWS: f32 = 9.;
const FIELD: f32 = 26.;
/// So many letters are seen in any case.
const FITS: usize = 18;
/// Where it opens over the tree.
const ALONE: Pixels = px(232.);

pub(crate) enum ChooseEvent {
    /// The field stands for another group now. Only in a form.
    Changed,
    /// The person wants this one. Only where the field stands alone.
    Chosen(Option<GroupName>),
    /// Enter, and no list is open that it could mean.
    Enter,
    /// Nothing was chosen.
    Leave,
}

/// A line below the field.
#[derive(Clone, Debug)]
enum Entry {
    None,
    There(GroupName, usize),
    New(GroupName),
}

impl Entry {
    fn group(&self) -> Option<&GroupName> {
        match self {
            Self::None => None,
            Self::There(name, _) | Self::New(name) => Some(name),
        }
    }

    fn words(&self) -> String {
        match self {
            Self::None => text::NO_GROUP.to_owned(),
            Self::There(name, _) => name.as_str().to_owned(),
            Self::New(name) => text::new(name.as_str()),
        }
    }

    fn end(&self) -> Option<String> {
        match self {
            Self::There(_, sources) => Some(text::sources(*sources)),
            Self::None | Self::New(_) => None,
        }
    }

    fn says(&self) -> String {
        let end = self.end().map(|end| format!(", {end}"));
        format!("{}{}", self.words(), end.unwrap_or_default())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// It is one field of many, and the list opens when somebody wants it.
    InForm,
    /// It is all there is, over the row of this source.
    Alone,
}

pub(crate) struct Choose {
    desk: Entity<Desk>,
    stands: Stands,
    /// What a screen reader calls it.
    name: SharedString,
    field: Entity<InputState>,
    typed: SharedString,
    /// The group of the source now.
    now: Option<GroupName>,
    open: bool,
    /// Nobody has typed since the list opened, so all names are in it.
    all: bool,
    entries: Vec<Entry>,
    on: usize,
    scroll: ScrollHandle,
    /// Where the field is.
    around: Rc<Cell<Bounds<Pixels>>>,
    /// What a screen reader says, and its number: an id that is new makes it read.
    told: (usize, SharedString),
    _events: [Subscription; 3],
}

impl EventEmitter<ChooseEvent> for Choose {}

impl Choose {
    pub fn in_form(desk: Entity<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(desk, Stands::InForm, text::GROUP.into(), None, window, cx)
    }

    /// Has the focus from now on, and the list is open. `source` is what the person calls it.
    pub fn alone(
        desk: Entity<Desk>,
        source: &str,
        now: Option<GroupName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = text::of(source).into();
        let mut choose = Self::new(desk, Stands::Alone, name, now, window, cx);
        choose.field.update(cx, |field, cx| {
            field.select_all(window, cx);
            field.focus(window, cx);
        });
        choose.show_all(cx);
        choose
    }

    fn new(
        desk: Entity<Desk>,
        stands: Stands,
        name: SharedString,
        now: Option<GroupName>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let written = SharedString::from(written(now.as_ref()));
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(text::NONE)
                .default_value(written.clone())
        });
        let events = [
            cx.subscribe_in(&field, window, |choose, field, event, window, cx| {
                match event {
                    // The input method takes this one, and the next one is for us.
                    InputEvent::PressEnter { .. } if field.read(cx).is_composing() => {}
                    InputEvent::PressEnter { .. } => choose.enter(window, cx),
                    // The window of another program does not end it.
                    InputEvent::Blur if !field.focus_handle(cx).is_focused(window) => {
                        choose.left(window, cx);
                    }
                    InputEvent::Blur | InputEvent::Focus | InputEvent::Change => {}
                }
            }),
            // The field tells of no change while a word is being composed, and Unikey composes until the word ends.
            cx.observe(&field, |choose: &mut Self, field, cx| {
                let typed = field.read(cx).value();
                if typed != choose.typed {
                    choose.typed = typed;
                    (choose.open, choose.all) = (true, false);
                    choose.look(None, cx);
                    cx.emit(ChooseEvent::Changed);
                }
            }),
            // Names come and go, also while it is open.
            cx.observe(&desk, |choose, _, cx| {
                let on = choose.entries.get(choose.on).cloned();
                choose.look(on, cx);
            }),
        ];
        Self {
            desk,
            stands,
            name,
            field,
            typed: written,
            now,
            open: stands == Stands::Alone,
            all: true,
            entries: Vec::new(),
            on: 0,
            scroll: ScrollHandle::new(),
            around: Rc::default(),
            told: (0, SharedString::default()),
            _events: events,
        }
    }

    /// What the field stands for. An existing name counts as it is written there.
    pub fn chosen(&self, cx: &App) -> Result<Option<GroupName>, BadGroupName> {
        let name = match GroupName::new(&self.typed) {
            Err(BadGroupName::Empty) => return Ok(None),
            name => name?,
        };
        let there = groups::there(self.desk.read(cx).workspace(), &name);
        Ok(Some(there.unwrap_or(name)))
    }

    /// The source has this group now.
    pub fn set(&mut self, now: Option<GroupName>, window: &mut Window, cx: &mut Context<Self>) {
        self.write(now.as_ref(), window, cx);
        self.now = now;
        self.open = false;
        cx.notify();
    }

    fn write(&mut self, group: Option<&GroupName>, window: &mut Window, cx: &mut Context<Self>) {
        // Before the field tells of it, or it would seem to be typed.
        self.typed = written(group).into();
        let typed = self.typed.clone();
        self.field
            .update(cx, |field, cx| field.set_value(typed, window, cx));
    }

    fn show_all(&mut self, cx: &mut Context<Self>) {
        (self.open, self.all) = (true, true);
        self.look(None, cx);
    }

    /// Makes the list anew. `on` stays chosen if it is still there.
    fn look(&mut self, on: Option<Entry>, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let there = groups::all(self.desk.read(cx).workspace());
        let typed = GroupName::new(&self.typed);
        let same = |entry: &Entry| match (&typed, entry) {
            (Ok(typed), Entry::There(there, _)) => typed.is_same(there),
            _ => false,
        };
        let is_empty = typed == Err(BadGroupName::Empty);
        let entries = there
            .into_iter()
            .map(|(name, count)| Entry::There(name, count));
        if self.all || is_empty {
            self.entries = std::iter::once(Entry::None).chain(entries).collect();
        } else {
            let word = plain(self.typed.trim());
            let found = entries.filter(|entry| {
                let name = entry.group().map(|name| plain(name.as_str()));
                name.is_some_and(|name| name.contains(&word))
            });
            self.entries = found.collect();
            if let Ok(name) = &typed
                && !self.entries.iter().any(same)
            {
                self.entries.push(Entry::New(name.clone()));
            }
        }
        let mut entries = self.entries.iter();
        let on = match on {
            Some(on) => entries.position(|entry| entry.words() == on.words()),
            None => entries.position(same),
        };
        self.go(on.unwrap_or(0), cx);
    }

    fn go(&mut self, to: usize, cx: &mut Context<Self>) {
        self.on = to.min(self.entries.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.on);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        // While something is composed, the keys belong to the input method.
        if self.field.read(cx).is_composing() {
            return;
        }
        cx.stop_propagation();
        match self.open {
            true => self.go(self.on.saturating_add_signed(by), cx),
            false => self.show_all(cx),
        }
        if let Some(says) = self.entries.get(self.on).map(Entry::says) {
            self.tell(says, cx);
        }
    }

    fn tell(&mut self, words: String, cx: &mut Context<Self>) {
        self.told = (self.told.0 + 1, words.into());
        cx.notify();
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((what, then)) = self.problem() {
            return self.tell(format!("{what} {then}"), cx);
        }
        match self.open {
            true => self.choose(self.on, window, cx),
            false => cx.emit(ChooseEvent::Enter),
        }
    }

    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        // There is none below a name that cannot be one.
        let Some(entry) = self.entries.get(at) else {
            return;
        };
        let group = entry.group().cloned();
        match self.stands {
            Stands::Alone => cx.emit(ChooseEvent::Chosen(group)),
            Stands::InForm => {
                self.write(group.as_ref(), window, cx);
                self.open = false;
                self.field.update(cx, |field, cx| field.focus(window, cx));
                cx.emit(ChooseEvent::Changed);
                cx.notify();
            }
        }
    }

    /// The focus is somewhere else.
    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.stands {
            Stands::Alone => cx.emit(ChooseEvent::Leave),
            Stands::InForm => {
                self.open = false;
                // As the name is written there, and without the spaces around it.
                if let Ok(group) = self.chosen(cx)
                    && written(group.as_ref()) != *self.typed
                {
                    self.write(group.as_ref(), window, cx);
                }
                cx.notify();
            }
        }
    }

    fn escape(&mut self, cx: &mut Context<Self>) {
        // The kit ends the composition with it, and nothing else should happen.
        if self.field.read(cx).is_composing() || !self.open {
            return;
        }
        cx.stop_propagation();
        match self.stands {
            Stands::Alone => cx.emit(ChooseEvent::Leave),
            Stands::InForm => {
                self.open = false;
                cx.notify();
            }
        }
    }

    // ------------------------------------------------------------ drawing

    fn problem(&self) -> Option<(String, String)> {
        GroupName::new(&self.typed).err().and_then(text::wrong)
    }

    /// Below the field in a form: what is wrong, or what a group does.
    fn about(&self, cx: &App) -> Option<AnyElement> {
        let palette = theme::palette(cx);
        if let Some(problem) = self.problem() {
            return Some(note("group-note", Tone::Error, &problem, palette).into_any_element());
        }
        let chosen = self.chosen(cx).ok().flatten()?;
        let words = match groups::there(self.desk.read(cx).workspace(), &chosen) {
            Some(_) => text::ONLY_SORTS,
            None => text::MADE_ON_SAVE,
        };
        Some(parts::quiet("group-note", words, palette).into_any_element())
    }

    fn input(&self, cx: &Context<Self>) -> Input {
        let palette = theme::palette(cx);
        let input = Input::new(&self.field)
            .id("group")
            .role(Role::EditableComboBox)
            .aria_label(match self.problem() {
                Some((what, then)) => format!("{}. {what} {then}", self.name),
                None => self.name.to_string(),
            })
            .px(px(8.))
            .text_size(tokens::size::BODY)
            .when(self.problem().is_some(), |input| {
                input.border_color(palette.error)
            });
        Styled::h(input, px(FIELD))
    }

    fn row(&self, at: usize, entry: &Entry, cx: &Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let is_now = match (entry, &self.now) {
            (Entry::There(name, _), Some(now)) => name.is_same(now),
            _ => false,
        };
        let sign = match entry {
            _ if is_now => Some(IconName::Check),
            Entry::New(_) => Some(IconName::Plus),
            _ => None,
        };
        h_flex()
            .id(("group-entry", at))
            .role(Role::ListBoxOption)
            .aria_label(entry.says())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.entries.len())
            .aria_selected(at == self.on)
            .test_support()
            .flex_none()
            .w_full()
            .h(px(ROW))
            .px(px(10.))
            .gap(px(8.))
            .when(at == self.on, |row| row.bg(palette.human_tint))
            .child(
                div()
                    .flex_none()
                    .size(px(14.))
                    .children(sign.map(|sign| parts::small(sign).text_color(palette.text_3))),
            )
            .child(
                div()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis_middle()
                    .child(entry.words()),
            )
            .children(entry.end().map(|end| {
                div()
                    .flex_none()
                    .ml_auto()
                    .pl(px(8.))
                    .text_color(palette.text_3)
                    .child(end)
            }))
            // Two long names can look the same here.
            .when(entry.words().chars().count() > FITS, |row| {
                let words = entry.words();
                row.tooltip(move |window, cx| Tooltip::new(words.clone()).build(window, cx))
            })
            .on_mouse_move(cx.listener(move |choose, _, _, cx| {
                if choose.on != at {
                    choose.on = at;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |choose, _, window, cx| choose.choose(at, window, cx)))
            .into_any_element()
    }

    fn list(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.open || self.entries.is_empty() {
            return None;
        }
        let rows = self.entries.iter().enumerate();
        let list = v_flex()
            .id("group-list")
            .role(Role::ListBox)
            .aria_label(self.name.clone())
            .test_support()
            .w_full()
            .max_h(px(ROW * ROWS))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows.map(|(at, entry)| self.row(at, entry, cx)))
            // The field keeps the focus.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default());
        Some(list.into_any_element())
    }

    fn surface(&self, cx: &App) -> Div {
        let palette = theme::palette(cx);
        div()
            .occlude()
            .overflow_hidden()
            .bg(palette.raised)
            .border_1()
            .border_color(palette.line_strong)
            .rounded(px(6.))
            .shadow(theme::shadow())
            .text_color(palette.text)
            .text_size(tokens::size::BODY)
            .line_height(relative(1.5))
    }

    fn draw_alone(&self, cx: &Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let problem = self.problem();
        self.surface(cx)
            .id("group-choose")
            .role(Role::Dialog)
            .aria_label(self.name.clone())
            .test_support()
            .w(ALONE)
            .child(div().px(px(10.)).py(px(8.)).child(self.input(cx)))
            .children(problem.map(|problem| {
                div().px(px(10.)).pb(px(8.)).child(note(
                    "group-note",
                    Tone::Error,
                    &problem,
                    palette,
                ))
            }))
            .children(
                self.list(cx)
                    .map(|list| div().border_t_1().border_color(palette.line).child(list)),
            )
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(ChooseEvent::Leave)))
            .into_any_element()
    }

    fn draw_in_form(&self, cx: &Context<Self>) -> AnyElement {
        let list = self.list(cx).map(|list| {
            let list = self
                .surface(cx)
                .absolute()
                .top(px(FIELD + 4.))
                .left_0()
                .right_0()
                .child(list);
            deferred(list.on_mouse_down_out(cx.listener(
                |choose, event: &MouseDownEvent, _, cx| {
                    // Its own button and the field do more than that.
                    if !choose.around.get().contains(&event.position) {
                        choose.open = false;
                        cx.notify();
                    }
                },
            )))
            .with_priority(1)
        });
        let around = self.around.clone();
        let chevron = parts::icon_button("group-open", IconName::ChevronDown, text::SHOW_ALL)
            .tab_stop(false)
            .on_click(cx.listener(|choose, _, window, cx| {
                choose.field.update(cx, |field, cx| field.focus(window, cx));
                match choose.open {
                    true => choose.open = false,
                    false => choose.show_all(cx),
                }
                cx.notify();
            }));
        // What is around it opens the list with the press, and then the button would close it.
        let chevron = div()
            .child(chevron)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        v_flex()
            .w_full()
            .gap(px(5.))
            .child(
                div()
                    .relative()
                    .w_full()
                    .on_prepaint(move |bounds, _, _| around.set(bounds))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|choose, _, _, cx| {
                            if !choose.open {
                                choose.show_all(cx);
                            }
                        }),
                    )
                    .child(self.input(cx).suffix(chevron))
                    .children(list),
            )
            .children(self.about(cx))
            .into_any_element()
    }
}

fn written(group: Option<&GroupName>) -> String {
    group.map_or_else(String::new, |group| group.as_str().to_owned())
}

impl Focusable for Choose {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for Choose {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (number, told) = self.told.clone();
        div()
            .when(self.stands == Stands::InForm, Styled::w_full)
            .capture_action(cx.listener(|choose, _: &MoveUp, _, cx| choose.step(-1, cx)))
            .capture_action(cx.listener(|choose, _: &MoveDown, _, cx| choose.step(1, cx)))
            .capture_action(cx.listener(|choose, _: &Escape, _, cx| choose.escape(cx)))
            .child(match self.stands {
                Stands::Alone => self.draw_alone(cx),
                Stands::InForm => self.draw_in_form(cx),
            })
            .when(number > 0, |element| {
                element.child(
                    div()
                        .id("group-told")
                        .aria_label(told.clone())
                        .test_support()
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                        .child(LiveRegion::new(("group-told", number), told)),
                )
            })
    }
}
