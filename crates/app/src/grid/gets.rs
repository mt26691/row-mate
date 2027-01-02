//! What agents get of the rows below: one word at the end of the bar, and behind it a card that says why.
//!
//! The word is green while something can leave and grey while nothing does. It is not there while agents do not see the
//! source. Nothing here decides anything: it says what the workspace will answer them.

use super::newest_run;
use crate::{
    desk::Desk,
    editor::Editor,
    errors::foreign,
    masks::{self, Known},
    parts::{self, hidden::written_out},
    strings::{agents, errors::RUN_AGAIN, form::Words, gets as text, masks as masks_text},
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels, Point,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, TestSupportExt,
    Window, anchored,
    assets::IconName,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::Escape,
        v_flex,
    },
    deferred, div,
    prelude::FluentBuilder,
    px, relative,
};
use std::{collections::BTreeSet, sync::Arc};
use tandem_core::{
    AgentMode, AgentsState, Checked, ColumnMask, ColumnRef, Command, MaskPlan, Origin, Origins,
    Reason, Run, RunId, SourceId, StoreError, TabId, UnknownPart, Workspace,
};

/// Of so many columns the card speaks at most, first of those that agents do not get.
const LISTED: usize = 8;
/// And of so many things that Tandem does not know.
const UNKNOWN: usize = 3;
const WIDTH: Pixels = px(440.);

pub(super) struct Gets {
    desk: Entity<Desk>,
    /// Knows whether the statement can run again, and runs it.
    editor: Entity<Editor>,
    tab: TabId,
    /// The one whose rows stand below.
    run: Option<RunId>,
    /// How the columns of its result are called.
    names: Vec<String>,
    now: Option<Now>,
    /// Made once for each change, and not with every picture of the bar.
    card: Option<Card>,
    /// Where a press has closed it. If that was on the word, the same press must not open it again.
    pressed: Option<Point<Pixels>>,
    /// Why the last press did nothing.
    refused: Option<&'static str>,
    button: FocusHandle,
    around: FocusHandle,
    _leaves: Subscription,
}

pub(super) enum GetsEvent {
    /// The card is closed, and its focus has to go somewhere.
    Closed,
    ShowMasked(SourceId),
}

impl EventEmitter<GetsEvent> for Gets {}

/// What a column of the result says about agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// As the human sees it.
    None,
    /// Only some of its values are replaced.
    Part,
    All,
}

impl From<&ColumnMask> for Mark {
    fn from(mask: &ColumnMask) -> Self {
        match mask {
            ColumnMask::Open => Self::None,
            mask if mask.hides_all() => Self::All,
            _ => Self::Part,
        }
    }
}

/// How it is now, in the order in which an agent would hear of it. What keeps back more comes first.
#[derive(Clone, PartialEq)]
enum Now {
    Stopped(StoreError),
    Paused,
    /// The list of the columns was not read, and whether somebody reads it now. Then agents do not get the schema either.
    NoList {
        is_being_read: bool,
    },
    /// By the human, for all of this source.
    Hidden,
    /// The tab has run something else since.
    Earlier,
    LoadedBefore,
    BeingChecked,
    CheckFailed,
    /// Something can leave, if it is only the names of the columns.
    Gets(Arc<Checked>),
}

impl Now {
    /// `None` while agents do not see the source, or if there are no rows to speak of.
    fn of(workspace: &Workspace, run: &Run, tab: TabId) -> Option<Self> {
        if workspace.agent_mode(run.source) == AgentMode::Off {
            return None;
        }
        match workspace.agents_state() {
            AgentsState::Stopped(why) => return Some(Self::Stopped(why)),
            AgentsState::Paused => return Some(Self::Paused),
            AgentsState::Allowed => {}
        }
        let masked = workspace.masked_columns(run.source);
        if masked.is_none_or(|masked| masked.known().is_none()) {
            return Some(Self::NoList {
                is_being_read: masked.is_some_and(|masked| masked.is_being_read()),
            });
        }
        if !workspace.policy(run.source).shares_work {
            return Some(Self::Hidden);
        }
        if newest_run(workspace, tab).map(|newest| newest.id) != Some(run.id) {
            return Some(Self::Earlier);
        }
        match run.for_agents() {
            Ok(checked) => Some(Self::Gets(checked.clone())),
            Err(Reason::LoadedBefore) => Some(Self::LoadedBefore),
            Err(Reason::BeingChecked) => Some(Self::BeingChecked),
            Err(Reason::CheckFailed) => Some(Self::CheckFailed),
            // Then there are no rows here either.
            Err(_) => None,
        }
    }

    fn word(&self, of: usize) -> String {
        match self {
            Self::Stopped(_) => text::STOPPED.to_owned(),
            Self::Paused => text::PAUSED.to_owned(),
            Self::BeingChecked => text::CHECKING.to_owned(),
            Self::Hidden
            | Self::NoList { .. }
            | Self::Earlier
            | Self::LoadedBefore
            | Self::CheckFailed => text::NOT_SHARED.to_owned(),
            Self::Gets(checked) => {
                let marks = marks(&checked.masks, of);
                let masked = marks.iter().filter(|mark| **mark != Mark::None).count();
                let hides_all = marks.iter().all(|mark| *mark == Mark::All);
                text::masked(masked, hides_all)
            }
        }
    }
}

fn marks(masks: &MaskPlan, of: usize) -> Vec<Mark> {
    (0..of).map(|at| masks.column(at, of).into()).collect()
}

/// What the button of the card does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    Share,
    RunAgain,
    CheckAgain,
    OpenMasked,
}

impl Act {
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Share => ("gets-share", text::SHARE),
            Self::RunAgain => ("gets-run-again", RUN_AGAIN),
            Self::CheckAgain => ("gets-check-again", text::CHECK_AGAIN),
            Self::OpenMasked => ("gets-open-masked", text::OPEN_MASKED),
        }
    }
}

#[derive(Default)]
struct Card {
    title: String,
    columns: Vec<(String, String)>,
    /// Below the list, in this order.
    says: Vec<String>,
    act: Option<Act>,
}

impl Card {
    fn plain((title, says): Words, act: Option<Act>) -> Self {
        Self {
            title,
            columns: Vec::new(),
            says: vec![says],
            act,
        }
    }
}

impl Gets {
    pub fn new(
        desk: Entity<Desk>,
        editor: Entity<Editor>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let around = cx.focus_handle();
        Self {
            desk,
            editor,
            tab,
            run: None,
            names: Vec::new(),
            now: None,
            card: None,
            pressed: None,
            refused: None,
            button: cx.focus_handle(),
            // Whoever goes on somewhere else has seen enough.
            _leaves: cx.on_focus_out(&around, window, |gets, _, _, cx| {
                gets.card = None;
                cx.notify();
            }),
            around,
        }
    }

    /// Looks again. `run` is the one whose rows stand below, and `names` how their columns are called. Answers whether
    /// something here had the focus and is gone.
    pub fn follow(
        &mut self,
        run: Option<RunId>,
        names: impl FnOnce(&App) -> Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if run != self.run || self.names.is_empty() {
            self.run = run;
            self.names = names(cx);
        }
        let workspace = self.desk.read(cx).workspace();
        let now = run.and_then(|run| workspace.run(run));
        let now = now.and_then(|run| Now::of(workspace, run, self.tab));
        let is_same = now == self.now;
        self.now = now;
        if !is_same {
            self.refused = None;
        }
        let in_card = self.around.contains_focused(window, cx);
        let has_it = in_card || self.button.is_focused(window);
        // The rows go on being counted below an open card.
        if let Some(before) = self.card.take() {
            self.card = self.make_card(cx);
            let act = self.card.as_ref().map(|card| card.act);
            // Its button goes, and the card stays and says what holds now.
            if in_card && act.is_some_and(|act| act != before.act) {
                self.around.focus(window, cx);
            }
        }
        cx.notify();
        has_it && self.now.is_none()
    }

    /// For the header of each column. Empty if agents get nothing of these rows, whatever is in them.
    pub fn marks(&self) -> Vec<Mark> {
        match &self.now {
            Some(Now::Gets(checked)) => marks(&checked.masks, self.names.len()),
            _ => Vec::new(),
        }
    }

    fn source(&self, cx: &App) -> Option<SourceId> {
        let workspace = self.desk.read(cx).workspace();
        Some(workspace.run(self.run?)?.source)
    }

    // ------------------------------------------------------------ the card

    fn turn(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let pressed = self.pressed.take();
        if let ClickEvent::Mouse(press) = event
            && pressed == Some(press.down.position)
        {
            return;
        }
        if self.card.is_some() {
            return self.close(cx);
        }
        self.refused = None;
        self.card = self.make_card(cx);
        if self.card.is_some() {
            self.around.focus(window, cx);
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.card.take().is_some() {
            cx.emit(GetsEvent::Closed);
            cx.notify();
        }
    }

    fn make_card(&self, cx: &App) -> Option<Card> {
        let workspace = self.desk.read(cx).workspace();
        let run = workspace.run(self.run?)?;
        let name = workspace
            .source(run.source)
            .map(|source| foreign::name(&source.name).to_string());
        let name = name.unwrap_or_default();
        let can_run = self.editor.read(cx).can_run_again();
        let card = match self.now.as_ref()? {
            Now::Stopped(why) => Card::plain(agents::stopped(*why), None),
            Now::Paused => Card::plain(agents::paused(), None),
            Now::Hidden => {
                let mut card = Card::plain(text::hidden(&name), Some(Act::Share));
                let mut tabs = workspace.tabs().iter();
                if tabs.any(|tab| tab.source == run.source && tab.opened_by.is_some()) {
                    card.says.push(agents::THEIR_TABS.to_owned());
                }
                card
            }
            Now::NoList { is_being_read } => Card::plain(
                match is_being_read {
                    true => masks_text::being_read(),
                    false => masks_text::not_read(&name),
                },
                Some(Act::OpenMasked),
            ),
            Now::Earlier => Card::plain(text::earlier_run(), None),
            Now::LoadedBefore => Card::plain(
                text::loaded_before(&name, can_run),
                can_run.then_some(Act::RunAgain),
            ),
            Now::BeingChecked => Card::plain(text::being_checked(), None),
            Now::CheckFailed => Card::plain(text::check_failed(), Some(Act::CheckAgain)),
            Now::Gets(checked) => {
                let known = Known::of(run.source, workspace);
                what_they_get(checked, &self.names, run.tally.rows, &known)
            }
        };
        Some(card)
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(run), Some(source)) = (self.run, self.source(cx)) else {
            return self.close(cx);
        };
        let send = |command, cx: &mut Context<Self>| {
            let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
            sent.map(|_| ()).map_err(|_| text::TOO_LATE)
        };
        let done = match act {
            Act::Share => send(
                Command::SetSharing {
                    source,
                    shares_work: true,
                },
                cx,
            ),
            Act::CheckAgain => send(Command::CheckResult { run }, cx),
            Act::RunAgain => {
                let limits = self
                    .desk
                    .read(cx)
                    .workspace()
                    .run(run)
                    .map(|run| run.limits);
                let editor = self.editor.clone();
                limits.map_or(Err(text::TOO_LATE), |limits| {
                    editor.update(cx, |editor, cx| editor.run_again(limits, window, cx))
                })
            }
            Act::OpenMasked => {
                self.card = None;
                cx.emit(GetsEvent::ShowMasked(source));
                Ok(())
            }
        };
        match done {
            // A new run brings other rows.
            Ok(()) if act == Act::RunAgain => self.close(cx),
            Ok(()) if act == Act::OpenMasked => {}
            // What comes of it is said in this card, and the button that had the focus can be gone.
            Ok(()) => self.around.focus(window, cx),
            Err(why) => self.refused = Some(why),
        }
        cx.notify();
    }
}

/// The card of a result that agents can read.
fn what_they_get(checked: &Checked, names: &[String], rows: u64, known: &Known) -> Card {
    let of = names.len();
    let masks: Vec<_> = (0..of).map(|at| checked.masks.column(at, of)).collect();
    let unknown = &checked.facts.unknown;
    let has_unknown = masks.iter().any(|mask| **mask == ColumnMask::NotKnown);
    if has_unknown && masks.iter().all(|mask| **mask == ColumnMask::NotKnown) {
        let (title, says) = text::nothing_known();
        let why = (!unknown.is_empty()).then(|| format!("{}.", does_not_know(unknown)));
        return Card {
            title,
            columns: Vec::new(),
            says: [Some(says), why, Some(text::SIMPLER.to_owned())]
                .into_iter()
                .flatten()
                .collect(),
            act: None,
        };
    }
    // If there is only one thing, every such column has to do with it.
    let only = (unknown.len() == 1).then(|| does_not_know(unknown));
    let masked: Vec<_> = (names.iter().zip(&masks))
        .filter(|(_, mask)| ***mask != ColumnMask::Open)
        .collect();
    let others = of - masked.len();
    // One line less if there is one for those that are left out.
    let room = match masked.len() > LISTED {
        true => LISTED - 1,
        false => LISTED,
    };
    let mut columns: Vec<_> = (masked.iter().take(room))
        .map(|(name, mask)| {
            let why = match mask {
                ColumnMask::NotKnown => only.as_deref().unwrap_or(text::NOT_FOLLOWED).to_owned(),
                mask => why(name, mask, known),
            };
            (written_out(name), why)
        })
        .collect();
    if masked.len() > room {
        columns.push((text::other_masked(masked.len() - room), String::new()));
    }
    if others > 0 && !masked.is_empty() {
        let (name, how) = text::others(others);
        columns.push((name, how.to_owned()));
    }
    let mut says = Vec::new();
    if has_unknown {
        if only.is_none() && !unknown.is_empty() {
            says.push(format!("{}.", does_not_know(unknown)));
        }
        says.push(text::OTHERWISE_COMPLETE.to_owned());
    }
    if masked.is_empty() {
        says.push(text::NONE_MASKED.to_owned());
    }
    if others > 0 {
        says.push(text::ALWAYS.to_owned());
    }
    Card {
        title: text::result(rows, masked.len(), of),
        columns,
        says,
        act: Some(Act::OpenMasked),
    }
}

fn does_not_know(parts: &BTreeSet<UnknownPart>) -> String {
    let named: Vec<_> = (parts.iter().take(UNKNOWN))
        .map(|part| text::unknown(part, written_out))
        .collect();
    text::does_not_know(&named, parts.len() - named.len())
}

fn why(name: &str, mask: &ColumnMask, known: &Known) -> String {
    let named = |origins: &Origins| -> Vec<String> { origins.iter().map(origin).collect() };
    match mask {
        ColumnMask::Masked(origins) => {
            let mut all = origins.iter();
            match (all.next(), all.next()) {
                // Under its own name the reason says more than where it comes from.
                (Some(Origin::Column(column)), None) if column.name.eq_ignore_ascii_case(name) => {
                    reason(column, known)
                }
                _ => text::is(&named(origins)),
            }
        }
        ColumnMask::Made(origins) => text::made_from(&named(origins)),
        ColumnMask::Json(origins) => {
            let keys = origins.iter().filter_map(|origin| match origin {
                Origin::JsonKey { key, .. } => key.as_deref().map(written_out),
                Origin::Column(_) => None,
            });
            let keys: BTreeSet<_> = keys.collect();
            text::keys(&keys.into_iter().collect::<Vec<_>>())
        }
        ColumnMask::Open | ColumnMask::NotKnown => text::NOT_FOLLOWED.to_owned(),
    }
}

fn reason(column: &ColumnRef, known: &Known) -> String {
    match known.why(column) {
        Some(why) => why,
        // One of the server itself, which no list has.
        None => text::is(&[masks::column(column)]),
    }
}

fn origin(origin: &Origin) -> String {
    match origin {
        Origin::Column(column) => masks::column(column),
        Origin::JsonKey { column, key } => {
            let column = column.as_ref().map(masks::column);
            text::from_json(
                key.as_deref().map(written_out).as_deref(),
                column.as_deref(),
            )
        }
    }
}

// ------------------------------------------------------------ drawing

impl Gets {
    fn draw_card(&self, palette: &Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let card = self.card.as_ref()?;
        let title = SharedString::from(card.title.clone());
        let lines = card.columns.iter().enumerate();
        let lines = lines.map(|(at, line)| draw_line(at, line, palette));
        let list = (!card.columns.is_empty()).then(|| {
            v_flex()
                .border_1()
                .border_color(palette.line)
                .rounded(px(4.))
                .bg(palette.canvas)
                .overflow_hidden()
                .child(
                    line()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name_part().child(text::COLUMN))
                        .child(text::WHY),
                )
                .children(lines)
        });
        let says = card.says.iter().enumerate();
        let says = says.map(|(at, words)| parts::quiet(("gets-says", at), words.clone(), palette));
        let refused = self.refused.map(|why| {
            parts::said("gets-refused", Role::Alert, why)
                .text_color(palette.error)
                .child(why)
        });
        let button =
            card.act.map(|act| {
                let (id, label) = act.words();
                h_flex()
                    .flex_none()
                    .justify_end()
                    .px(px(10.))
                    .py(px(6.))
                    .border_t_1()
                    .border_color(palette.line)
                    .bg(palette.chrome)
                    .child(parts::button(id, label).on_click(
                        cx.listener(move |gets, _, window, cx| gets.act(act, window, cx)),
                    ))
            });
        let card = v_flex()
            .id("gets-card")
            .role(Role::Dialog)
            .aria_label(format!("{}: {title}", text::TITLE))
            .test_support()
            .track_focus(&self.around)
            .occlude()
            .w(WIDTH)
            .max_h(relative(1.))
            .overflow_hidden()
            .bg(palette.raised)
            .border_1()
            .border_color(palette.line_strong)
            .rounded(tokens::radius::CARD)
            .shadow(theme::shadow())
            .text_color(palette.text)
            .text_size(tokens::size::BODY)
            .line_height(relative(1.5))
            .capture_action(cx.listener(|gets, _: &Escape, _, cx| {
                cx.stop_propagation();
                gets.close(cx);
            }))
            .on_key_down(cx.listener(|gets, event: &gpui_kit::KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.key == "escape" && !key.modifiers.modified() {
                    cx.stop_propagation();
                    gets.close(cx);
                }
            }))
            // Whatever else takes the focus with this press does so after us.
            .on_mouse_down_out(cx.listener(|gets, event: &MouseDownEvent, _, cx| {
                gets.pressed = Some(event.position);
                gets.close(cx);
            }))
            // A press on words would give the focus to the rows, and close it.
            .on_mouse_down(MouseButton::Left, |_: &MouseDownEvent, window, _| {
                window.prevent_default();
            })
            .child(
                v_flex()
                    .id("gets-content")
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(14.))
                    .gap(px(8.))
                    .child(
                        parts::said("gets-title", Role::Heading, title.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(list)
                    .children(says)
                    .children(refused),
            )
            .children(button);
        let place = anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(8.))
            .child(card);
        Some(deferred(place).with_priority(1).into_any_element())
    }
}

fn line() -> gpui_kit::Div {
    h_flex().items_start().gap(px(12.)).px(px(10.)).py(px(4.))
}

fn name_part() -> gpui_kit::Div {
    div().flex_none().w(px(136.)).truncate()
}

fn draw_line(at: usize, (name, why): &(String, String), palette: &Palette) -> AnyElement {
    let says = match why.is_empty() {
        true => name.clone(),
        false => format!("{name}: {why}"),
    };
    let row = parts::said(("gets-column", at), Role::Label, says)
        .border_t_1()
        .border_color(palette.line);
    let row = match why.is_empty() {
        true => row.child(line().text_color(palette.text_2).child(name.clone())),
        false => row.child(
            line()
                .child(name_part().child(name.clone()))
                .child(div().flex_1().min_w_0().child(why.clone())),
        ),
    };
    row.into_any_element()
}

impl Render for Gets {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let place = div().relative().flex_none();
        let Some(now) = &self.now else {
            return place;
        };
        let word = SharedString::from(now.word(self.names.len()));
        let ink = match now {
            Now::Gets(_) => palette.agent,
            _ => palette.text_2,
        };
        let is_open = self.card.is_some();
        place
            .child(
                Button::new("gets")
                    .ghost()
                    .small()
                    .px(px(6.))
                    .accessibility_label(word.clone())
                    .track_focus(&self.button)
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .text_size(tokens::size::BODY)
                            .text_color(ink)
                            .child(word)
                            .child(parts::small(IconName::ChevronDown)),
                    )
                    .on_click(cx.listener(|gets, event, window, cx| gets.turn(event, window, cx))),
            )
            .when(is_open, |place| {
                place.child(
                    div()
                        .absolute()
                        .top(relative(1.))
                        .right_0()
                        .children(self.draw_card(palette, cx)),
                )
            })
    }
}
