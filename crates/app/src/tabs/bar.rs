//! Draws the bar, and turns what the mouse and the arrow keys do in it into [`BarEvent`]s.
//!
//! It is drawn with `cached`, so it says itself when it has changed. It reads [`Tabs`] and never changes it: whoever
//! changes that is usually inside of it already.

use super::{
    Place, Tabs, ago,
    fit::{self, Row, Wish},
    marks::Mark,
    names, newest_run,
    rename::{self, Rename, RenameEvent},
};
use crate::{
    commands::tabs as commands,
    parts,
    strings::{form, tabs as text},
    theme::{
        self,
        tokens::{self, Color, Palette},
    },
};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext, AvailableSpace, Bounds, ClickEvent, Context, Div,
    DragMoveEvent, ElementId, Entity, EventEmitter, FocusHandle, Font, FontWeight, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Point, Render, ScrollEvent, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, TestSupportExt, TextRun, WeakEntity, Window,
    assets::IconName,
    base, canvas,
    component::{
        ActiveTheme, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder,
    px, relative,
};
use std::{collections::HashMap, time::Duration};
use tandem_core::{Side, TabId};

pub const HEIGHT: Pixels = px(34.);

/// A name takes at most this much, and the name of a source behind it that much.
const NAME: f32 = 220.;
const SOURCE: f32 = 96.;
const GAP: f32 = 7.;
const ICON: f32 = 14.;
/// Left and right of the content, and the line at the end.
const AROUND: f32 = 12. + 12. + 1.;
/// The button for a new tab, with the room around it.
const NEW: f32 = 39.;
/// The list button without its number: the line, the room around it, its edge and its padding, the mark, the arrow and
/// two gaps.
const LIST: f32 = 1. + 12. + 14. + ICON + ICON + 10.;
/// While a tab is held near a cut end, the row goes on this often and this far.
const PULL: (Duration, f32) = (Duration::from_millis(16), 9.);

pub enum BarEvent {
    /// To this tab, and into it.
    Go(Place),
    /// To this tab, and the focus stays in the bar.
    Walk(Place),
    Close(Place),
    New,
    Menu(TabId, Point<Pixels>),
    Rename(TabId),
    /// The person has given it this name, or none.
    Named(TabId, Option<String>),
    /// The tab was dropped behind this many others.
    Dropped(TabId, usize),
    List,
}

pub struct Bar {
    tabs: WeakEntity<Tabs>,
    side: Side,
    /// Of every tab that is in the bar.
    focus: HashMap<Place, FocusHandle>,
    /// What was drawn last.
    places: Vec<Place>,
    row: Option<Row>,
    bounds: Bounds<Pixels>,
    /// How far the row has gone to the left.
    gone: f32,
    /// The tab on top and the one with the field, when the row last went to one of them.
    wanted: (Option<Place>, Option<TabId>),
    held: Option<Held>,
    rename: Option<(Entity<Rename>, Subscription)>,
    _tabs: Subscription,
}

impl EventEmitter<BarEvent> for Bar {}

/// What the mouse takes along.
struct Dragged(TabId);

/// Where it would be dropped. Counts only while something is dragged: nobody says when a drag ends elsewhere.
struct Held {
    tab: TabId,
    /// The mouse, from the left end of the bar.
    x: f32,
    /// Between which tabs. `None` outside of the bar.
    gap: Option<usize>,
    _pull: Task<()>,
}

/// One tab as it is drawn.
pub struct Item {
    place: Place,
    id: ElementId,
    name: SharedString,
    /// The end of the name that is never cut, because another tab would read the same without it.
    number: Option<SharedString>,
    source: Option<SharedString>,
    icon: Option<IconName>,
    mark: Option<Mark>,
    on_top: bool,
    /// On the side that the person works on.
    here: bool,
    /// For a screen reader.
    says: SharedString,
}

impl Tabs {
    fn items(&self, side: Side, cx: &App) -> Vec<Item> {
        let workspace = self.desk.read(cx).workspace();
        let (top, here) = (self.top_of(side, cx), side == self.side(cx));
        let item = |place| {
            let on_top = place == top;
            let plain = |id: ElementId, name: SharedString, icon| Item {
                place,
                id,
                says: name.clone(),
                name,
                number: None,
                source: None,
                icon,
                mark: None,
                on_top,
                here,
            };
            match place {
                Place::Start | Place::Nothing => {
                    plain("tab-start".into(), text::START.into(), None)
                }
                Place::Form(id) => {
                    let source = self.source_of(id, cx);
                    let name = source.and_then(|source| names::source_name(workspace, source));
                    let name = name.unwrap_or(form::NEW.into());
                    plain(
                        ("tab-form", id.number()).into(),
                        name,
                        Some(IconName::Database),
                    )
                }
                Place::Tab(tab) => {
                    let name = self.names.get(&tab);
                    let source = workspace.tab(tab).map(|tab| tab.source);
                    let source = source.and_then(|source| names::source(workspace, source));
                    let source = source
                        .as_ref()
                        .map(|(name, environment)| (&**name, *environment));
                    let mark = self.unseen.mark(tab).filter(|_| !on_top);
                    let shown = name.map(|name| name.text.clone()).unwrap_or_default();
                    Item {
                        place,
                        id: ("tab", tab.number()).into(),
                        says: text::read_out(&shown, mark.map(Mark::word), source).into(),
                        name: shown,
                        number: name.and_then(|name| Some(name.number()?.to_owned().into())),
                        source: name.and_then(|name| name.source.clone()),
                        icon: Some(IconName::Table2),
                        mark,
                        on_top,
                        here,
                    }
                }
            }
        };
        self.places(side, cx).into_iter().map(item).collect()
    }

    /// What the tooltip of a tab says: the whole name, where it is, and how its newest run went.
    fn tip(&self, tab: TabId, cx: &App) -> Vec<String> {
        let workspace = self.desk.read(cx).workspace();
        let Some(open) = workspace.tab(tab) else {
            return Vec::new();
        };
        let name = self.names.get(&tab).map(|name| name.text.to_string());
        let source = names::source(workspace, open.source);
        let source = source.map(|(name, environment)| text::source(&name, environment));
        let run = newest_run(workspace, tab).map(|run| {
            let ended = run.finished_at.or(run.started_at);
            text::newest_run(run, ended.map_or(Duration::ZERO, ago))
        });
        name.into_iter().chain(source).chain(run).collect()
    }
}

impl Bar {
    pub fn new(tabs: &Entity<Tabs>, side: Side, cx: &mut Context<Self>) -> Self {
        Self {
            tabs: tabs.downgrade(),
            side,
            focus: HashMap::new(),
            places: Vec::new(),
            row: None,
            bounds: Bounds::default(),
            gone: 0.,
            wanted: (None, None),
            held: None,
            rename: None,
            _tabs: cx.observe(tabs, |_, _, cx| cx.notify()),
        }
    }

    // ------------------------------------------------------------ the focus

    /// The tab that has the focus here.
    pub fn focused(&self, window: &Window) -> Option<Place> {
        let mut all = self.focus.iter();
        let found = all.find(|(_, focus)| focus.is_focused(window));
        found.map(|(place, _)| *place)
    }

    pub fn take_focus(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_of(place, cx).focus(window, cx);
        cx.notify();
    }

    fn focus_of(&mut self, place: Place, cx: &mut Context<Self>) -> FocusHandle {
        let focus = self.focus.entry(place);
        focus.or_insert_with(|| cx.focus_handle()).clone()
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(focused) = self.focused(window) else {
            return;
        };
        let at = self.places.iter().position(|place| *place == focused);
        let last = self.places.len().saturating_sub(1);
        let to = match (event.keystroke.key.as_str(), at) {
            ("left", Some(at)) => at.checked_sub(1).unwrap_or(last),
            ("right", Some(at)) if at < last => at + 1,
            ("right", _) | ("home", _) => 0,
            ("end", _) => last,
            _ => return,
        };
        if let Some(to) = self.places.get(to) {
            cx.emit(BarEvent::Walk(*to));
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------ giving a name

    pub fn rename(
        &mut self,
        tab: TabId,
        name: String,
        own: String,
        before: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((open, _)) = &self.rename
            && open.read(cx).tab == tab
        {
            return;
        }
        let field = cx.new(|cx| Rename::new(tab, name, own, before, window, cx));
        let events = cx.subscribe_in(&field, window, |bar, field, event, window, cx| {
            // Otherwise a command was faster, and has taken the name along.
            let open = bar.rename.as_ref().map(|(open, _)| open.entity_id());
            if open != Some(field.entity_id()) {
                return;
            }
            let named = bar.end_rename(window, cx);
            if let (RenameEvent::Keep, Some((tab, name))) = (event, named) {
                cx.emit(BarEvent::Named(tab, name));
            }
        });
        self.rename = Some((field, events));
        cx.notify();
    }

    /// Takes the field away. Answers the name in it, unless it is still the old one.
    pub fn end_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(TabId, Option<String>)> {
        let (field, _) = self.rename.take()?;
        cx.notify();
        let (tab, named) = field.read_with(cx, |field, cx| (field.tab, field.named(cx)));
        field.update(cx, |field, cx| field.give_back(window, cx));
        Some((tab, named?))
    }

    // ------------------------------------------------------------ where everything is

    /// The lower left corner of a tab, for its menu. At the end of the bar if nobody sees the tab.
    pub fn below(&self, place: Place) -> Point<Pixels> {
        let at = self.places.iter().position(|one| *one == place);
        let row = self.row.as_ref();
        let x = row
            .zip(at)
            .and_then(|(row, at)| Some((row, row.tabs.get(at)?.start)));
        let x = x.map_or(0., |(row, start)| (start - self.gone).clamp(0., row.room));
        point(self.bounds.left() + px(x), self.bounds.bottom())
    }

    pub fn is_list_button(&self, at: Point<Pixels>) -> bool {
        let Some(row) = self.row.as_ref().filter(|row| row.crowded) else {
            return false;
        };
        self.bounds.contains(&at) && at.x > self.bounds.left() + px(row.room + NEW)
    }

    fn lay_out(&mut self, items: &[Item], room: Bounds<Pixels>, window: &Window, cx: &App) -> Row {
        let renamed = self.renamed(cx);
        let wishes = items.iter().map(|item| match item.place {
            Place::Tab(tab) if Some(tab) == renamed => {
                let width = AROUND + ICON + GAP + rename::WIDTH;
                Wish {
                    full: width,
                    bare: width,
                    least: width,
                }
            }
            _ => item.wish(window),
        });
        let wishes: Vec<_> = wishes.collect();
        let button = LIST
            + wide(
                &button_says(items),
                FontWeight::NORMAL,
                tokens::size::BODY,
                window,
            );
        let width = f32::from(room.size.width) - NEW;
        let row = fit::row(&wishes, width.max(0.), button);
        self.bounds = room;
        let top = items.iter().position(|item| item.on_top);
        // If nobody has turned the wheel since. Its name can grow with every letter of the text.
        let stays = self.row.as_ref().is_some_and(|before| {
            let place = top.map(|top| items[top].place);
            let was_at = self.places.iter().position(|one| Some(*one) == place);
            was_at.is_some_and(|at| (before.shows(at, self.gone) - self.gone).abs() < f32::EPSILON)
        });
        self.places = items.iter().map(|item| item.place).collect();
        let wanted = (top.map(|top| items[top].place), renamed);
        let same_room = self.row.as_ref().is_some_and(|before| {
            (before.room - row.room).abs() < f32::EPSILON && before.tabs.len() == row.tabs.len()
        });
        let field = renamed.and_then(|tab| {
            let places = &mut self.places.iter();
            places.position(|place| *place == Place::Tab(tab))
        });
        // Afterwards the wheel can take it out of sight again.
        self.gone = match field.filter(|_| self.wanted.1 != renamed).or(top) {
            Some(at) if self.wanted != wanted || !same_room || stays => row.shows(at, self.gone),
            _ => row.held(self.gone),
        };
        self.wanted = wanted;
        self.row = Some(row.clone());
        row
    }

    fn renamed(&self, cx: &App) -> Option<TabId> {
        let (field, _) = self.rename.as_ref()?;
        Some(field.read(cx).tab)
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = &self.row else {
            return;
        };
        let by = event.delta.pixel_delta(px(20.));
        // A mouse has one wheel, and the row goes only one way.
        let by = if by.x.abs() > by.y.abs() { by.x } else { by.y };
        let gone = row.held(self.gone - f32::from(by));
        if (gone - self.gone).abs() > f32::EPSILON {
            self.gone = gone;
            cx.notify();
        }
        cx.stop_propagation();
    }

    // ------------------------------------------------------------ dragging

    fn drag_to(&mut self, tab: TabId, at: Point<Pixels>, cx: &mut Context<Self>) {
        let x = f32::from(at.x - self.bounds.left());
        let inside = self.bounds.contains(&at);
        if self.held.as_ref().is_none_or(|held| held.tab != tab) {
            self.held = Some(Held {
                tab,
                x,
                gap: None,
                _pull: self.pull(cx),
            });
        }
        let gap = self.row.as_ref().filter(|_| inside).map(|row| {
            let tabs = self
                .places
                .iter()
                .filter(|place| matches!(place, Place::Tab(_)));
            row.gap(x.min(row.room) + self.gone).min(tabs.count())
        });
        if let Some(held) = &mut self.held {
            held.x = x;
            if held.gap != gap {
                held.gap = gap;
                cx.notify();
            }
        }
    }

    /// The mouse does not move while it waits at the end for the row to come, so nobody else would ask.
    fn pull(&self, cx: &mut Context<Self>) -> Task<()> {
        let (every, far) = PULL;
        cx.spawn(async move |bar, cx| {
            loop {
                cx.background_executor().timer(every).await;
                let goes_on = bar.update(cx, |bar, cx| {
                    let (Some(held), Some(row)) = (&mut bar.held, &bar.row) else {
                        return false;
                    };
                    if !cx.has_active_drag() {
                        bar.held = None;
                        cx.notify();
                        return false;
                    }
                    let (left, right) = row.cut(bar.gone);
                    let by = match held.x {
                        _ if held.gap.is_none() => 0.,
                        x if left && x < fit::FADE => -far,
                        x if right && x > row.room - fit::FADE => far,
                        _ => 0.,
                    };
                    if by != 0. {
                        bar.gone = row.held(bar.gone + by);
                        held.gap = Some(row.gap(held.x.min(row.room) + bar.gone));
                        cx.notify();
                    }
                    true
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
    }

    fn drop_here(&mut self, tab: TabId, cx: &mut Context<Self>) {
        cx.notify();
        let Some(gap) = self.held.take().and_then(|held| held.gap) else {
            return;
        };
        let from = self
            .places
            .iter()
            .position(|place| *place == Place::Tab(tab));
        // The tab itself is one of those before the gap.
        let before = gap - usize::from(from.is_some_and(|from| from < gap));
        cx.emit(BarEvent::Dropped(tab, before));
    }

    // ------------------------------------------------------------ drawing

    fn content(
        &mut self,
        room: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(tabs) = self.tabs.upgrade() else {
            return div().into_any_element();
        };
        let palette = theme::palette(cx);
        let items = tabs.read(cx).items(self.side, cx);
        let split = tabs.read(cx).sides(cx).len() > 1;
        let listed = tabs.read(cx).lists(self.side, cx);
        let can_open = tabs.read(cx).next_source(cx).is_some();
        let row = self.lay_out(&items, room, window, cx);
        self.focus.retain(|place, _| self.places.contains(place));
        let gone = self.gone;
        // Without one on top, the first one is where Tab gets into the bar.
        let stop = items.iter().position(|item| item.on_top).unwrap_or(0);
        let hidden = row.hidden(gone).filter_map(|at| items[at].mark).max();
        let count = items.len();
        let says = button_says(&items);
        let drawn: Vec<_> = items
            .into_iter()
            .enumerate()
            .map(|(at, item)| {
                let place = &row.tabs[at];
                let focus = self.focus_of(item.place, cx).tab_stop(at == stop);
                let width = px(place.end - place.start);
                self.tab(item, row.words, &focus, width, window, cx)
                    .set_position(at + 1, count)
                    .absolute()
                    .top_0()
                    .left(px(place.start - gone))
                    .w(width)
            })
            .collect();
        let held = self.held.as_ref().filter(|_| cx.has_active_drag());
        let line = held.and_then(|held| held.gap).map(|gap| {
            div()
                .id("tab-drop")
                .test_support()
                .absolute()
                .top(px(3.))
                .bottom(px(3.))
                .left(px(row.line(gap) - gone - 1.))
                .w(px(2.))
                .bg(palette.human)
        });
        let (left, right) = row.cut(gone);
        let (none, all) = (clear(palette.chrome), Hsla::from(palette.chrome));
        let fade = |angle| {
            let colors = [linear_color_stop(none, 0.), linear_color_stop(all, 1.)];
            let [from, to] = colors;
            div()
                .absolute()
                .top_0()
                .bottom(px(1.))
                .w(px(fit::FADE))
                .bg(linear_gradient(angle, from, to))
        };
        let width = row.length().min(row.room);
        h_flex()
            .size_full()
            .relative()
            .child(
                div()
                    .id("tabs")
                    .role(gpui_kit::Role::TabList)
                    .aria_label(text::tabs(split.then_some(self.side)))
                    .test_support()
                    .relative()
                    .flex_none()
                    .h_full()
                    .w(px(width))
                    .overflow_hidden()
                    .children(drawn)
                    .children(line)
                    .when(left, |row| row.child(fade(270.).left_0()))
                    .when(right, |row| row.child(fade(90.).right_0())),
            )
            .when(can_open, |bar| {
                let new = parts::icon_button("tabs-new", IconName::Plus, text::NEW)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(BarEvent::New)));
                let place = h_flex().flex_none().h_full().w(px(NEW)).justify_center();
                let place = place.when(!row.crowded, |place| place.border_r_1());
                bar.child(place.border_color(palette.line).child(new))
            })
            .when(row.crowded, |bar| {
                // Takes what is left, which has room for a mark too. So nothing moves when one comes.
                bar.child(list_button(says, count, hidden, listed, palette, cx))
            })
            .into_any_element()
    }

    fn tab(
        &self,
        item: Item,
        words: bool,
        focus: &FocusHandle,
        width: Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> base::Tab {
        let palette = theme::palette(cx);
        let Item { place, on_top, .. } = item;
        let group: SharedString = format!("{:?}", item.id).into();
        let tab = match place {
            Place::Tab(tab) => Some(tab),
            Place::Start | Place::Nothing | Place::Form(_) => None,
        };
        let field = tab.and_then(|tab| {
            let (field, _) = self.rename.as_ref()?;
            (field.read(cx).tab == tab).then(|| field.clone())
        });
        let held = cx.has_active_drag() && self.held.as_ref().map(|held| held.tab) == tab;
        let held = held && tab.is_some();
        let keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
        let source = item.source.clone();
        let mark = item.mark;
        let icon = match mark {
            Some(mark) => Some(mark.draw("works", palette)),
            None => item.icon.map(|icon| {
                // In the colour of the name.
                parts::small(icon).into_any_element()
            }),
        };
        let drawn = base::Tab::new(item.id.clone())
            .selected(on_top)
            .accessibility_label(item.says.clone())
            .track_focus(focus)
            .group(group.clone())
            .h_full()
            .justify_start()
            .gap(px(GAP))
            .px(px(10.))
            .border_2()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|style| style.border_color(palette.human))
            .text_size(tokens::size::BODY)
            // The kit's tabs have 1, which cuts off `g` and everything above and below a Vietnamese vowel.
            .line_height(relative(1.5))
            .text_color(palette.text_2)
            .when(!on_top, |tab| {
                // Covers the line under the tabs, as the one on top does.
                tab.hover(|style| style.bg(palette.hover))
            })
            .when(on_top, |tab| {
                tab.bg(palette.canvas)
                    .text_color(palette.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        edge()
                            .left(px(-2.))
                            .h(px(2.))
                            .bottom_auto()
                            .bg(match item.here {
                                true => palette.human,
                                false => palette.line_strong,
                            }),
                    )
            })
            .when(held, |tab| tab.opacity(0.5))
            .child(edge().left_auto().w(px(1.)).bg(palette.line))
            .children(icon);
        if let Some(field) = field {
            return drawn.font_weight(FontWeight::NORMAL).child(field);
        }
        let name = item.name.clone();
        let word = mark.filter(|_| words).map(|mark| {
            div()
                .flex_none()
                .text_size(tokens::size::META)
                .text_color(match mark {
                    Mark::Failed => palette.error,
                    Mark::Done | Mark::Running | Mark::NoAnswer => palette.text_2,
                })
                .child(mark.word())
        });
        let number = item.number.clone();
        let end = number.as_ref().map_or(0, |number| number.len());
        let cut = SharedString::from(name[..name.len() - end].to_owned());
        drawn
            .child(
                h_flex()
                    .min_w_0()
                    .max_w(px(NAME))
                    .child(div().min_w_0().truncate().child(cut))
                    .children(number.map(|number| {
                        div()
                            .id("tab-number")
                            .test_support()
                            .flex_none()
                            .whitespace_nowrap()
                            .child(number)
                    })),
            )
            .children(source.clone().map(|source| {
                div()
                    .flex_none()
                    .max_w(px(SOURCE))
                    .truncate()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(palette.text_3)
                    .child(source)
            }))
            .children(word)
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                match tab.filter(|_| event.click_count() == 2) {
                    Some(tab) => cx.emit(BarEvent::Rename(tab)),
                    None => cx.emit(BarEvent::Go(place)),
                }
            }))
            // Otherwise the tab takes the focus, and the press was not for going there.
            .on_mouse_down(MouseButton::Middle, |_, window, _| window.prevent_default())
            .on_aux_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.is_middle_click() {
                    cx.emit(BarEvent::Close(place));
                }
            }))
            .when_some(tab, |drawn, tab| {
                let tabs = self.tabs.clone();
                let ghost = (name, item.icon, width);
                let menu = tabs.upgrade().map(|tabs| tabs.read(cx).menu.is_some());
                let has_menu = menu.unwrap_or_default();
                drawn
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |_, event: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.emit(BarEvent::Menu(tab, event.position));
                        }),
                    )
                    // It would lie over the menu, which opens where the mouse is.
                    .when(!has_menu, |drawn| {
                        drawn.tooltip(move |window, cx| tip(&tabs, tab, window, cx))
                    })
                    .on_drag(Dragged(tab), move |_, offset, _, cx| {
                        let (name, icon, width) = ghost.clone();
                        cx.new(|_| Ghost {
                            name,
                            icon,
                            width,
                            offset,
                        })
                    })
            })
            .when(!matches!(place, Place::Start | Place::Nothing), |drawn| {
                let ground = if on_top {
                    palette.canvas
                } else {
                    palette.hover
                };
                drawn.child(cross(&item, &group, ground, keyboard, cx))
            })
    }
}

impl Item {
    /// What the tab asks for, from the real widths of its words.
    fn wish(&self, window: &Window) -> Wish {
        let weight = match self.on_top {
            true => FontWeight::SEMIBOLD,
            false => FontWeight::NORMAL,
        };
        let icon = self.icon.map_or(0., |_| ICON + GAP);
        let size = tokens::size::BODY;
        let name = wide(&self.name, weight, size, window).min(NAME);
        let source = self.source.as_ref().map_or(0., |source| {
            GAP + wide(source, FontWeight::NORMAL, size, window).min(SOURCE)
        });
        let word = self.mark.map_or(0., |mark| {
            let (word, size) = (mark.word().into(), tokens::size::META);
            GAP + wide(&word, FontWeight::NORMAL, size, window)
        });
        let bare = AROUND + icon + name + source;
        let least = match (self.on_top, &self.source) {
            (true, _) => bare,
            (false, Some(_)) => fit::LEAST_WITH_SOURCE,
            (false, None) => fit::LEAST,
        };
        Wish {
            full: bare + word,
            bare,
            least: least.min(bare),
        }
    }
}

/// How wide this is on one line.
fn wide(words: &SharedString, weight: FontWeight, size: Pixels, window: &Window) -> f32 {
    let run = TextRun {
        len: words.len(),
        font: Font {
            weight,
            ..window.text_style().font()
        },
        ..TextRun::default()
    };
    let text = window.text_system();
    let line = text.shape_line(words.clone(), size, &[run], None);
    // Rounded up, or the last letter becomes an ellipsis.
    f32::from(line.width).ceil() + 1.
}

/// The same colour, and nothing of it is seen. With black at this end, the other colour would look dirty.
fn clear(color: Color) -> Hsla {
    Hsla::from(color).opacity(0.)
}

/// A line along one side, over the edge of the tab.
fn edge() -> Div {
    div()
        .absolute()
        .top(px(-2.))
        .bottom(px(-2.))
        .left(px(-2.))
        .right(px(-2.))
}

/// Closes the tab. Lies over its end, so that nothing moves when it comes.
fn cross(
    item: &Item,
    group: &SharedString,
    ground: Color,
    shown: bool,
    cx: &Context<Bar>,
) -> impl IntoElement + use<> {
    let place = item.place;
    let id = match place {
        Place::Tab(tab) => ElementId::from(("tab-close", tab.number())),
        Place::Form(form) => ElementId::from(("tab-form-close", form.number())),
        // These have none.
        Place::Start | Place::Nothing => ElementId::from("tab-start-close"),
    };
    let button = Button::new(id)
        .ghost()
        .small()
        .h(px(20.))
        .px(px(3.))
        .icon(parts::small(IconName::Close))
        .accessibility_label(text::close(&item.name))
        .tab_stop(false)
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.stop_propagation();
            cx.emit(BarEvent::Close(place));
        }));
    let (from, to) = (
        linear_color_stop(clear(ground), 0.),
        linear_color_stop(Hsla::from(ground), 0.33),
    );
    h_flex()
        .absolute()
        .top(px(if item.on_top { 0. } else { -2. }))
        .bottom(px(-1.))
        .right(px(-1.))
        .pl(px(18.))
        .pr(px(5.))
        .bg(linear_gradient(90., from, to))
        .when(!shown, |cross| {
            cross
                .invisible()
                .group_hover(group.clone(), |style| style.visible())
        })
        .child(button)
}

fn button_says(items: &[Item]) -> SharedString {
    items.len().to_string().into()
}

/// Opens the list of all tabs, with the strongest mark of those out of sight.
fn list_button(
    says: SharedString,
    count: usize,
    hidden: Option<Mark>,
    open: bool,
    palette: &Palette,
    cx: &Context<Bar>,
) -> impl IntoElement + use<> {
    let button = Button::new("tabs-all")
        .ghost()
        .accessibility_label(text::all(count))
        .h(px(24.))
        .px(px(6.))
        .when(open, |button| button.bg(palette.hover))
        .tooltip_with_action(text::command::LIST, &commands::List, None)
        .child(
            h_flex()
                .gap(px(5.))
                .text_size(tokens::size::BODY)
                .children(hidden.map(|mark| mark.draw("works-hidden", palette)))
                .child(says)
                .child(parts::small(IconName::ChevronDown).text_color(palette.text_3)),
        )
        .on_click(cx.listener(|_, _, _, cx| cx.emit(BarEvent::List)));
    h_flex()
        .flex_1()
        .h_full()
        .justify_center()
        .border_l_1()
        .border_color(palette.line)
        .child(button)
}

fn tip(tabs: &WeakEntity<Tabs>, tab: TabId, window: &mut Window, cx: &mut App) -> AnyView {
    let lines = tabs.upgrade().map(|tabs| tabs.read(cx).tip(tab, cx));
    parts::tip("tab-tip", lines.unwrap_or_default(), window, cx)
}

/// The tab that the mouse takes along.
struct Ghost {
    name: SharedString,
    icon: Option<IconName>,
    width: Pixels,
    offset: Point<Pixels>,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let icon = self
            .icon
            .map(|icon| parts::small(icon).text_color(palette.text_3));
        // It is drawn where the whole tab would be, and it is smaller. Below the bar it does not hide the line that says
        // where the tab goes.
        let aside = (self.offset.x - px(20.)).clamp(px(0.), self.width);
        // Outside of the window's own view nothing passes the font on.
        let font = cx.theme().font_family.clone();
        div().font_family(font).pl(aside).pt(HEIGHT + px(6.)).child(
            h_flex()
                .h(px(30.))
                .max_w(px(NAME + 2. * 12. + ICON + GAP))
                .px(px(12.))
                .gap(px(GAP))
                .border_1()
                .border_color(palette.line_strong)
                .rounded(tokens::radius::CONTROL)
                .bg(palette.raised)
                .shadow(theme::shadow())
                .text_color(palette.text)
                .text_size(tokens::size::BODY)
                .line_height(relative(1.5))
                .children(icon)
                .child(div().min_w_0().truncate().child(self.name.clone())),
        )
    }
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let bar = cx.entity();
        h_flex()
            .id("tab-bar")
            .test_support()
            .relative()
            .size_full()
            .bg(palette.chrome)
            .on_key_down(cx.listener(Self::on_key))
            .on_scroll(cx.listener(Self::on_wheel))
            .on_drag_move(cx.listener(|bar, event: &DragMoveEvent<Dragged>, _, cx| {
                let Dragged(tab) = event.drag(cx);
                bar.drag_to(*tab, event.event.position, cx);
            }))
            .on_drop(cx.listener(|bar, dragged: &Dragged, _, cx| bar.drop_here(dragged.0, cx)))
            // Lies under the tabs, so that the one on top covers it and is one piece with what is below.
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .w_full()
                    .h(px(1.))
                    .bg(palette.line),
            )
            // How wide the tabs are depends on the room, and the room is known only now. Measured in one frame and used
            // in the next one, they would jump whenever something changes.
            .child(
                canvas(
                    move |room, window, cx| {
                        let content = bar.update(cx, |bar, cx| bar.content(room, window, cx));
                        let mut content = content;
                        let size = room.size.map(AvailableSpace::Definite);
                        content.prepaint_as_root(room.origin, size, window, cx);
                        content
                    },
                    |_, mut content, window, cx| content.paint(window, cx),
                )
                .size_full(),
            )
    }
}
