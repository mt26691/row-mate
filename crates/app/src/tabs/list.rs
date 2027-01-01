//! All open and closed tabs under each other, with a field that finds one of them.

use super::{
    Mark, Tabs, ago,
    find::{self, Findable},
    how, names, newest_run,
};
use crate::{
    commands::tabs as commands,
    parts,
    strings::{
        ENTER, ESC,
        progress::Said,
        sources,
        tabs::{self as text, ListKey},
    },
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, HighlightStyle, InteractiveElement, IntoElement, MouseDownEvent, ParentElement,
    Pixels, Point, Render, Role, ScrollStrategy, SharedString, StatefulInteractiveElement, Styled,
    StyledText, Subscription, Task, TestSupportExt, UniformListScrollHandle, Window,
    assets::IconName,
    component::{
        h_flex,
        input::{
            Escape, Input, InputEvent, InputState, MoveDown, MovePageDown, MovePageUp, MoveUp,
        },
        live_region::LiveRegion,
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, relative, uniform_list,
};
use std::{ops::Range, time::Duration};
use tandem_core::{Environment, Side, Tab, TabId, Timestamp};

const WIDTH: Pixels = px(440.);
const ROW: f32 = 26.;
/// So many tabs are there without scrolling, and the heading above them.
const ROWS: usize = 14;
/// How long nobody types before a screen reader says what was found.
const PAUSE: Duration = Duration::from_millis(700);

pub enum ListEvent {
    Go(TabId),
    Reopen(TabId),
    Close(TabId),
    /// By key.
    Leave,
    /// The person has pressed here, which is somewhere else.
    PressedOutside(Point<Pixels>),
}

/// A tab, and everything that can be found of it.
pub struct Entry {
    tab: TabId,
    name: SharedString,
    source: Option<(SharedString, Environment)>,
    state: State,
    find: [Findable; 3],
}

enum State {
    /// Open, and there is nothing to say about it.
    Quiet,
    OnTop,
    /// What it says in the bar, and the same with the number of rows.
    Marked(Mark, String),
    Closed(Timestamp),
}

impl State {
    /// As it is looked for.
    fn word(&self) -> &str {
        match self {
            Self::Quiet => "",
            Self::OnTop => text::THIS_TAB,
            Self::Marked(mark, _) => mark.word(),
            Self::Closed(_) => text::CLOSED,
        }
    }

    fn says(&self) -> SharedString {
        match self {
            Self::Quiet => SharedString::default(),
            Self::OnTop => text::THIS_TAB.into(),
            Self::Marked(_, how) => how.clone().into(),
            Self::Closed(at) => text::closed(ago(*at)).into(),
        }
    }

    fn is_closed(&self) -> bool {
        matches!(self, Self::Closed(_))
    }
}

impl Tabs {
    /// The open tabs in the order of the bars, then the closed ones, the last one first.
    pub(super) fn entries(&self, cx: &App) -> Vec<Entry> {
        let workspace = self.desk.read(cx).workspace();
        let top = self.on_top(cx);
        let entry = |tab: &Tab, name: SharedString, state: State| {
            let source = names::source(workspace, tab.source);
            let source_name = source.as_ref().map_or("", |(name, _)| name);
            let find = [&name, source_name, state.word()];
            Entry {
                tab: tab.id,
                find: find.map(Findable::new),
                name,
                source,
                state,
            }
        };
        let side = |side| workspace.tabs().iter().filter(move |tab| tab.side == side);
        let open = side(Side::Left).chain(side(Side::Right)).map(|tab| {
            let name = self.names.get(&tab.id).map(|name| name.text.clone());
            let run = newest_run(workspace, tab.id);
            let state = match (self.unseen.mark(tab.id), run) {
                _ if top == Some(tab.id) => State::OnTop,
                (Some(mark), Some(run)) => State::Marked(mark, how(mark, run)),
                _ => State::Quiet,
            };
            entry(tab, name.unwrap_or_default(), state)
        });
        let closed = workspace.closed_tabs().iter().map(|closed| {
            let name = names::of(&closed.tab, workspace).into();
            entry(&closed.tab, name, State::Closed(closed.closed_at))
        });
        open.chain(closed).collect()
    }
}

/// One line of the list.
enum Line {
    Open,
    Closed,
    /// An entry, and where its name and its source have what was typed.
    Tab(usize, [Vec<Range<usize>>; 2]),
}

pub struct List {
    field: Entity<InputState>,
    typed: SharedString,
    entries: Vec<Entry>,
    lines: Vec<Line>,
    /// The tab that Enter goes to.
    chosen: Option<TabId>,
    scroll: UniformListScrollHandle,
    /// What a screen reader says, and its number: an id that is new makes it read.
    told: (usize, SharedString),
    pause: Option<Task<()>>,
    _events: [Subscription; 3],
}

impl EventEmitter<ListEvent> for List {}

impl List {
    pub fn new(
        tabs: &Entity<Tabs>,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(text::LOOK_FOR));
        let events = [
            cx.subscribe(&field, |list: &mut Self, field, event, cx| match event {
                // The input method takes this one, and the next one is for us.
                InputEvent::PressEnter { .. } if field.read(cx).is_composing() => {}
                InputEvent::PressEnter { .. } => list.go(list.chosen, cx),
                InputEvent::Change | InputEvent::Focus | InputEvent::Blur => {}
            }),
            // The field tells of no change while a word is being composed, and Unikey composes until the word ends.
            cx.observe(&field, |list: &mut Self, field, cx| {
                let typed = field.read(cx).value();
                if typed != list.typed {
                    list.typed = typed;
                    list.look(true, cx);
                }
            }),
            cx.observe(tabs, |list, tabs, cx| {
                list.entries = tabs.read(cx).entries(cx);
                list.look(false, cx);
            }),
        ];
        let on_top = entries
            .iter()
            .find(|entry| matches!(entry.state, State::OnTop));
        let mut list = Self {
            chosen: on_top.map(|entry| entry.tab),
            field,
            typed: SharedString::default(),
            entries,
            lines: Vec::new(),
            scroll: UniformListScrollHandle::new(),
            told: (0, SharedString::default()),
            pause: None,
            _events: events,
        };
        list.look(false, cx);
        list
    }

    /// Looks again at what there is. After typing, the first one that was found is chosen.
    fn look(&mut self, typed: bool, cx: &mut Context<Self>) {
        let words = find::words(&self.typed);
        let at_before = self.at(self.chosen);
        let mut lines = Vec::new();
        for closed in [false, true] {
            let entries = self.entries.iter().enumerate();
            let entries = entries.filter(|(_, entry)| entry.state.is_closed() == closed);
            let found = entries.filter_map(|(at, entry)| Some(Line::Tab(at, entry.hits(&words)?)));
            let heading = if closed { Line::Closed } else { Line::Open };
            let before = lines.len();
            lines.push(heading);
            lines.extend(found);
            if lines.len() == before + 1 {
                lines.pop();
            }
        }
        self.lines = lines;
        let on_top = |list: &Self| {
            let mut entries = list.entries.iter();
            let on_top = entries.find(|entry| matches!(entry.state, State::OnTop));
            on_top.map(|entry| entry.tab)
        };
        self.chosen = match typed {
            true if words.is_empty() => on_top(self).or_else(|| self.near(0)),
            true => self.near(0),
            false => match self.at(self.chosen) {
                Some(_) => self.chosen,
                None => self.near(at_before.unwrap_or(0)),
            },
        };
        self.reveal();
        if typed {
            self.announce_later(cx);
        }
        cx.notify();
    }

    fn at(&self, tab: Option<TabId>) -> Option<usize> {
        let tab = tab?;
        self.lines
            .iter()
            .position(|line| self.tab_of(line) == Some(tab))
    }

    fn tab_of(&self, line: &Line) -> Option<TabId> {
        match line {
            Line::Open | Line::Closed => None,
            Line::Tab(at, _) => self.entries.get(*at).map(|entry| entry.tab),
        }
    }

    /// The tab in this line, or the next one that has one, or the last one.
    fn near(&self, line: usize) -> Option<TabId> {
        let line = line.min(self.lines.len());
        let (before, behind) = self.lines.split_at(line);
        let mut all = behind.iter().chain(before.iter().rev());
        all.find_map(|line| self.tab_of(line))
    }

    fn reveal(&self) {
        if let Some(at) = self.at(self.chosen) {
            // With the heading above it, or nobody would know that there is one.
            let at = if at == 1 { 0 } else { at };
            self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let tabs: Vec<_> = self
            .lines
            .iter()
            .filter_map(|line| self.tab_of(line))
            .collect();
        let Some(last) = tabs.len().checked_sub(1) else {
            return;
        };
        let at = tabs.iter().position(|tab| Some(*tab) == self.chosen);
        let to = at.map_or(0, |at| at.saturating_add_signed(by).min(last));
        self.chosen = tabs.get(to).copied();
        self.reveal();
        let chosen = self
            .entries
            .iter()
            .find(|entry| Some(entry.tab) == self.chosen);
        if let Some(says) = chosen.map(Entry::read_out) {
            self.announce(says, cx);
        }
        cx.notify();
    }

    fn step_by_key(&mut self, by: isize, cx: &mut Context<Self>) {
        // While something is composed, the keys belong to the input method.
        if !self.field.read(cx).is_composing() {
            cx.stop_propagation();
            self.step(by, cx);
        }
    }

    fn go(&mut self, tab: Option<TabId>, cx: &mut Context<Self>) {
        let entry = self.entries.iter().find(|entry| Some(entry.tab) == tab);
        if let Some(entry) = entry {
            cx.emit(match entry.state.is_closed() {
                true => ListEvent::Reopen(entry.tab),
                false => ListEvent::Go(entry.tab),
            });
        }
    }

    /// Closes the chosen tab, and the next one is chosen.
    fn close(&mut self, cx: &mut Context<Self>) {
        let Some(chosen) = self.chosen else {
            return;
        };
        let open: Vec<_> = self
            .lines
            .iter()
            .filter_map(|line| match line {
                Line::Tab(at, _) => self.entries.get(*at),
                Line::Open | Line::Closed => None,
            })
            .filter(|entry| !entry.state.is_closed())
            .map(|entry| entry.tab)
            .collect();
        let Some(at) = open.iter().position(|tab| *tab == chosen) else {
            return;
        };
        let next = open.get(at + 1).or_else(|| open.get(at.checked_sub(1)?));
        // Without another open one, the one that is closed now is the first of the closed ones.
        self.chosen = next.copied().or(self.chosen);
        cx.emit(ListEvent::Close(chosen));
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
        // A value that was set is no change for the kit.
        self.look(true, cx);
    }

    fn announce(&mut self, words: String, cx: &mut Context<Self>) {
        self.pause = None;
        self.told = (self.told.0 + 1, words.into());
        cx.notify();
    }

    fn announce_later(&mut self, cx: &mut Context<Self>) {
        self.pause = Some(cx.spawn(async move |list, cx| {
            cx.background_executor().timer(PAUSE).await;
            // The only error is that the list is gone.
            let _ = list.update(cx, |list, cx| {
                let words = match list.nothing() {
                    Some(Said { title, more }) => format!("{title}. {more}"),
                    None => list.headings().join(", "),
                };
                list.announce(words, cx);
            });
        }));
    }

    // ------------------------------------------------------------ drawing

    /// How many were found of how many, for the open and the closed ones.
    fn headings(&self) -> [String; 2] {
        let typed = !find::words(&self.typed).is_empty();
        [false, true].map(|closed| {
            let all = self.entries.iter();
            let all = all
                .filter(|entry| entry.state.is_closed() == closed)
                .count();
            let found = self.lines.iter().filter(|line| match line {
                Line::Open | Line::Closed => false,
                Line::Tab(at, _) => self.entries[*at].state.is_closed() == closed,
            });
            let found = typed.then(|| found.count());
            match closed {
                true => text::closed_tabs(found, all),
                false => text::open_tabs(found, all),
            }
        })
    }

    /// The words in the place of the rows, if nothing was found.
    fn nothing(&self) -> Option<Said> {
        if !self.lines.is_empty() {
            return None;
        }
        let closed = self.entries.iter().filter(|entry| entry.state.is_closed());
        let closed = closed.count();
        let typed = self.typed.clone();
        Some(text::none_called(
            typed.trim(),
            self.entries.len() - closed,
            closed,
        ))
    }

    fn line(&self, at: usize, palette: &'static Palette, cx: &Context<Self>) -> AnyElement {
        let [open, closed] = self.headings();
        let heading = |id: &'static str, words: String| {
            h_flex()
                .id(id)
                .role(Role::Label)
                .aria_label(words.clone())
                .test_support()
                .w_full()
                .h(px(ROW))
                .px(px(10.))
                .text_size(tokens::size::META)
                .text_color(palette.text_2)
                .child(words)
        };
        match &self.lines[at] {
            Line::Open => heading("tabs-open", open).into_any_element(),
            Line::Closed => heading("tabs-closed", closed)
                .when(at > 0, |line| line.border_t_1().border_color(palette.line))
                .into_any_element(),
            Line::Tab(entry, hits) => self.row(*entry, hits, palette, cx).into_any_element(),
        }
    }

    fn row(
        &self,
        at: usize,
        [in_name, in_source]: &[Vec<Range<usize>>; 2],
        palette: &'static Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let entry = &self.entries[at];
        let (tab, chosen) = (entry.tab, self.chosen == Some(entry.tab));
        let (mark, failed) = match &entry.state {
            State::Marked(mark, _) => (Some(*mark), *mark == Mark::Failed),
            State::Quiet | State::OnTop | State::Closed(_) => (None, false),
        };
        let icon = match mark {
            Some(mark) => mark.draw("works", palette),
            None => parts::small(IconName::Table2).into_any_element(),
        };
        let environment = entry.source.as_ref().map(|(_, environment)| *environment);
        let production = environment == Some(Environment::Production);
        h_flex()
            .id(("tabs-row", tab.number()))
            .role(Role::ListBoxOption)
            .aria_label(entry.read_out())
            .aria_selected(chosen)
            .test_support()
            .w_full()
            .h(px(ROW))
            .px(px(10.))
            .gap(px(8.))
            .when(chosen, |row| row.bg(palette.human_tint))
            .child(icon)
            .child(div().min_w_0().truncate().child(bold(&entry.name, in_name)))
            .children(entry.source.as_ref().map(|(source, _)| {
                div()
                    .flex_none()
                    .max_w(px(140.))
                    .truncate()
                    .text_color(palette.text_2)
                    .child(bold(source, in_source))
            }))
            .children(production.then(|| {
                parts::environment(
                    ("tabs-row-environment", tab.number()).into(),
                    Environment::Production,
                    sources::PROD,
                    palette,
                )
            }))
            .child(
                div()
                    .flex_none()
                    .ml_auto()
                    .pl(px(12.))
                    .text_color(palette.text_3)
                    .when(failed, |end| {
                        end.text_color(palette.error)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(entry.state.says()),
            )
            .on_mouse_move(cx.listener(move |list, _, _, cx| {
                if list.chosen != Some(tab) {
                    list.chosen = Some(tab);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |list, _, _, cx| list.go(Some(tab), cx)))
    }

    fn rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.lines.len();
        let palette = theme::palette(cx);
        let draw = cx.processor(move |list: &mut Self, range: Range<usize>, _, cx| {
            let lines = range.filter(|at| *at < list.lines.len());
            lines.map(|at| list.line(at, palette, cx)).collect()
        });
        uniform_list("tabs-rows", count, draw)
            .track_scroll(&self.scroll)
            .h(px(ROW * count.min(ROWS + 1) as f32))
    }

    fn none_found(
        &self,
        Said { title, more }: Said,
        palette: &'static Palette,
        cx: &Context<Self>,
    ) -> Div {
        v_flex()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .py(px(24.))
            .child(
                parts::said("tabs-none", Role::Label, title.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                parts::said("tabs-none-more", Role::Label, more.clone())
                    .text_color(palette.text_2)
                    .child(more),
            )
            .child(
                parts::button("tabs-clear", text::CLEAR)
                    .child(key(ESC))
                    .on_click(cx.listener(|list, _, window, cx| list.clear(window, cx))),
            )
    }
}

impl Entry {
    /// Where the name and the source have these words. `None` if one of them is nowhere.
    fn hits(&self, words: &[String]) -> Option<[Vec<Range<usize>>; 2]> {
        let mut hits = [Vec::new(), Vec::new()];
        for word in words {
            let [name, source, state] = &self.find;
            let (in_name, in_source) = (name.find(word), source.find(word));
            if in_name.is_none() && in_source.is_none() && state.find(word).is_none() {
                return None;
            }
            hits[0].extend(in_name);
            hits[1].extend(in_source);
        }
        Some(hits)
    }

    fn read_out(&self) -> String {
        let state = self.state.says();
        let state = Some(&*state).filter(|state| !state.is_empty());
        let source = self.source.as_ref();
        let source = source.map(|(name, environment)| (&**name, *environment));
        text::read_out(&self.name, state, source)
    }
}

/// With these parts bold. Two words can have found the same place.
fn bold(words: &SharedString, parts: &[Range<usize>]) -> StyledText {
    let mut parts = parts.to_vec();
    parts.sort_by_key(|part| part.start);
    let mut apart: Vec<Range<usize>> = Vec::new();
    for part in parts {
        match apart.last_mut() {
            Some(last) if part.start <= last.end => last.end = last.end.max(part.end),
            _ => apart.push(part),
        }
    }
    let strong = HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };
    StyledText::new(words.clone()).with_highlights(apart.into_iter().map(|part| (part, strong)))
}

/// A key as it is written behind words.
fn key(key: &'static str) -> Div {
    div().text_size(tokens::size::META).opacity(0.75).child(key)
}

impl Focusable for List {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for List {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let nothing = self.nothing();
        let foot = match nothing {
            Some(_) => div().child(text::LOOKS_AT),
            None => h_flex().children(text::LIST_KEYS.iter().flat_map(|(which, what)| {
                let keys = match which {
                    ListKey::Enter => key(ENTER).into_any_element(),
                    ListKey::Leave => key(ESC).into_any_element(),
                    ListKey::Close => div()
                        .children(parts::keys(&commands::CLOSE))
                        .into_any_element(),
                };
                [keys, div().child(*what).into_any_element()]
            })),
        };
        let (number, told) = self.told.clone();
        v_flex()
            .id("tabs-list")
            .role(Role::Dialog)
            .aria_label(text::command::LIST)
            .test_support()
            .occlude()
            .w(WIDTH)
            .overflow_hidden()
            .bg(palette.raised)
            .border_1()
            .border_color(palette.line_strong)
            .rounded(px(6.))
            .shadow(theme::shadow())
            .text_color(palette.text)
            .text_size(tokens::size::BODY)
            .line_height(relative(1.5))
            .capture_action(cx.listener(|list, _: &MoveUp, _, cx| list.step_by_key(-1, cx)))
            .capture_action(cx.listener(|list, _: &MoveDown, _, cx| list.step_by_key(1, cx)))
            .capture_action(cx.listener(|list, _: &MovePageUp, _, cx| {
                list.step_by_key(1 - ROWS as isize, cx);
            }))
            .capture_action(cx.listener(|list, _: &MovePageDown, _, cx| {
                list.step_by_key(ROWS as isize - 1, cx);
            }))
            .capture_action(cx.listener(|list, _: &Escape, window, cx| {
                // The kit ends the composition with it, and nothing else should happen.
                if list.field.read(cx).is_composing() {
                    return;
                }
                cx.stop_propagation();
                match list.lines.is_empty() && !list.entries.is_empty() {
                    true => list.clear(window, cx),
                    false => cx.emit(ListEvent::Leave),
                }
            }))
            // Deeper than the window, which would close the tab on top.
            .on_action(cx.listener(|list, _: &commands::Close, _, cx| list.close(cx)))
            .on_mouse_down_out(cx.listener(|_, event: &MouseDownEvent, _, cx| {
                cx.emit(ListEvent::PressedOutside(event.position));
            }))
            .child(
                div()
                    .px(px(10.))
                    .py(px(8.))
                    .border_b_1()
                    .border_color(palette.line)
                    .child(Styled::h(
                        Input::new(&self.field)
                            .id("tabs-filter")
                            .aria_label(text::LOOK_FOR)
                            .prefix(parts::small(IconName::Search).text_color(palette.text_3))
                            .px(px(8.))
                            .text_size(tokens::size::BODY),
                        px(26.),
                    )),
            )
            .map(|list| match nothing {
                Some(said) => list.child(self.none_found(said, palette, cx)),
                None => list.child(
                    div()
                        .id("tabs-all-rows")
                        .role(Role::ListBox)
                        .aria_label(text::command::LIST)
                        .child(self.rows(cx)),
                ),
            })
            .child(
                h_flex()
                    .px(px(10.))
                    .py(px(5.))
                    .border_t_1()
                    .border_color(palette.line)
                    .bg(palette.chrome)
                    .text_size(tokens::size::META)
                    .text_color(palette.text_2)
                    .child(foot),
            )
            .when(number > 0, |list| {
                list.child(
                    div()
                        .id("tabs-list-announced")
                        .aria_label(told.clone())
                        .test_support()
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                        .child(LiveRegion::new(("tabs-list-announced", number), told)),
                )
            })
    }
}
