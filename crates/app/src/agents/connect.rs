//! The page on which an agent is connected.
//!
//! The agent exists once its command was copied. Before that, closing the page leaves nothing behind. After that the page
//! waits for the first call, and says after a while what to check.

use super::{
    marked,
    seen::RowButtons,
    setup::{Kind, Token},
};
use crate::{
    desk::Desk,
    errors::foreign,
    parts::{self, Tone, note, quiet, rest::Back, said},
    sources::Choices,
    strings::{
        agents as text,
        form::{self, Words},
        tabs::ago_in_words,
    },
    tabs::ago,
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, App, AppContext, ClipboardItem, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Render,
    Role, SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription, Task,
    TestSupportExt, Window,
    assets::IconName,
    component::{
        ActiveTheme, Sizable,
        button::ButtonVariants,
        h_flex,
        input::{InputEvent, InputState},
        live_region::LiveRegion,
        scroll::ScrollableElement,
        v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, relative,
};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};
use tandem_core::{
    AgentsState, Client, ClientId, Command, Event, Rejection, Reply, SourceId, Workspace,
};
use tandem_runtime::new_token;
use unicode_normalization::UnicodeNormalization;

/// Nobody has called after this time, and something is probably wrong.
const SILENT_AFTER: Duration = Duration::from_secs(2 * 60);
/// How often the page says how long it has been waiting.
const SECOND: Duration = Duration::from_secs(1);
/// How often it looks whether "just now" still holds.
const SLOWLY: Duration = Duration::from_secs(30);

pub(crate) enum ConnectEvent {
    /// The human wants agents to see this source of production, and is asked first.
    LetIn(SourceId, Back),
    Another,
    ToTabs,
}

pub(crate) struct Connect {
    pub(super) desk: Entity<Desk>,
    name: Entity<InputState>,
    kind: Kind,
    copied: Option<Copied>,
    /// Draws the page again when its words about a time may not be right any more. Set by each drawing, so it ends when
    /// nobody sees the page, also if the tabs keep it because its agent has not called.
    clock: Option<Task<()>>,
    pub(super) problem: Option<Problem>,
    /// Agents saw it until now, and the human has just switched it off.
    pub(super) switched_off: Option<SourceId>,
    focus: FocusHandle,
    kinds: FocusHandle,
    /// Of the button that makes another token.
    again: FocusHandle,
    pub(super) copy_grants: FocusHandle,
    /// The buttons of each source. Made when it is drawn first.
    pub(super) rows: RefCell<HashMap<SourceId, RowButtons>>,
    /// Somebody has pressed "Try again" there, and the columns are being read since.
    pub(super) tries: BTreeSet<SourceId>,
    _events: [Subscription; 2],
}

/// In characters. A longer name pushes everything else out of the title bar.
const MOST: usize = 60;

/// The full token is in the clipboard, and nowhere else.
struct Copied {
    client: ClientId,
    kind: Kind,
    since: Instant,
    /// The command takes the place of an entry that can be there.
    replaces: bool,
}

/// What did not work, and where the page says so.
pub(super) struct Problem {
    pub at: At,
    pub words: Words,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum At {
    Name,
    Copy,
    Source(SourceId),
}

/// How far the agent is.
enum Now {
    /// There is none yet, or it is gone again.
    Nobody,
    Waiting(Arc<Client>, Duration),
    Connected(Arc<Client>),
}

impl EventEmitter<ConnectEvent> for Connect {}

impl Connect {
    pub fn new(desk: Entity<Desk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kind = Kind::ClaudeCode;
        let free = free_name(kind, desk.read(cx).workspace());
        let name = cx.new(|cx| {
            let mut name = InputState::new(window, cx).default_value(free);
            // The first key takes the place of a suggestion.
            name.select_all(window, cx);
            name
        });
        let events = [
            cx.subscribe_in(&name, window, |page, name, event, window, cx| match event {
                InputEvent::Change => {
                    page.problem.take_if(|problem| problem.at == At::Name);
                    cx.notify();
                }
                // The input method takes this one, and the next one is for us.
                InputEvent::PressEnter { .. } if name.read(cx).is_composing() => {}
                InputEvent::PressEnter { .. } => page.copy(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
            cx.subscribe_in(&desk, window, |page, _, event, window, cx| {
                match event {
                    Event::AgentsChanged => page.follow(window, cx),
                    Event::SourceAdded(_)
                    | Event::SourceChanged(_)
                    | Event::SourceRemoved(_)
                    | Event::StorageChanged => {
                        page.follow_tries(cx);
                        cx.notify();
                    }
                    _ => {}
                };
            }),
        ];
        Self {
            desk,
            name,
            kind,
            copied: None,
            clock: None,
            problem: None,
            switched_off: None,
            focus: cx.focus_handle(),
            kinds: cx.focus_handle(),
            again: cx.focus_handle(),
            copy_grants: cx.focus_handle(),
            rows: RefCell::default(),
            tries: BTreeSet::new(),
            _events: events,
        }
    }

    /// Somebody has copied a command, and its first call has not come.
    pub fn is_waiting(&self, cx: &App) -> bool {
        matches!(self.now(cx), Now::Waiting(..))
    }

    /// There is an agent, so the folder in which somebody runs the command can have an entry for it.
    fn has_others(&self, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        workspace.clients().next().is_some()
    }

    fn now(&self, cx: &App) -> Now {
        let Some(copied) = &self.copied else {
            return Now::Nobody;
        };
        let workspace = self.desk.read(cx).workspace();
        match workspace.client(copied.client).cloned() {
            None => Now::Nobody,
            Some(client) if workspace.has_called(client.id) => Now::Connected(client),
            Some(client) => {
                let now = cx.background_executor().now();
                Now::Waiting(client, now.saturating_duration_since(copied.since))
            }
        }
    }

    /// Has the focus for what has gone.
    pub fn around(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Its button goes, and nobody would have the focus.
        if !self.is_waiting(cx) && self.again.is_focused(window) {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn choose(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let (ours, next) = (free_name(self.kind, workspace), free_name(kind, workspace));
        // Whoever has given it a name keeps that.
        if self.name.read(cx).value() == ours {
            self.name
                .update(cx, |name, cx| name.set_value(next, window, cx));
        }
        self.kind = kind;
        cx.notify();
    }

    // ------------------------------------------------------------ the token

    /// Makes an agent, or another token for the one that the page waits for, and puts what it needs on the clipboard.
    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, before) = match self.now(cx) {
            Now::Nobody => (self.kind, None),
            Now::Waiting(client, _) => {
                let copied = self.copied.as_ref();
                (copied.map_or(self.kind, |copied| copied.kind), Some(client))
            }
            Now::Connected(_) => return,
        };
        self.problem = self.make_and_copy(kind, before, cx).err();
        match &self.problem {
            None => self.focus.focus(window, cx),
            Some(problem) if problem.at == At::Name => {
                self.name.focus_handle(cx).focus(window, cx);
            }
            Some(_) => {}
        }
        cx.notify();
    }

    fn make_and_copy(
        &mut self,
        kind: Kind,
        before: Option<Arc<Client>>,
        cx: &mut Context<Self>,
    ) -> Result<(), Problem> {
        let name = match &before {
            Some(client) => client.name.clone(),
            None => self.chosen_name(cx)?.into(),
        };
        // Of this agent or of another one.
        let replaces = self.has_others(cx);
        let at_copy = |words| Problem {
            at: At::Copy,
            words,
        };
        let desk = self.desk.read(cx);
        let to = desk.for_agents().cloned();
        let to = to.ok_or_else(|| at_copy(text::no_way()))?;
        let (full, token) = new_token().map_err(|_| at_copy(text::no_random_numbers()))?;
        let words = kind.text(&to, Token::Full(&full), replaces);
        let words = words.ok_or_else(|| at_copy(text::refused()))?;
        let command = match &before {
            Some(client) => Command::ChangeClient {
                client: client.id,
                name,
                token: Some(token),
            },
            None => Command::AddClient { name, token },
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        let client = match (sent, before) {
            (Ok(Reply::ClientAdded(client)), _) => client,
            (Ok(_), Some(client)) => client.id,
            (Err(why), _) => return Err(at_copy(refusal(&why))),
            // Adding one answers with its id.
            (Ok(_), None) => return Err(at_copy(text::refused())),
        };
        // Only now, so that nobody runs a command with a token that Tandem does not know.
        cx.write_to_clipboard(ClipboardItem::new_string(words));
        self.copied = Some(Copied {
            client,
            kind,
            since: cx.background_executor().now(),
            replaces,
        });
        Ok(())
    }

    fn chosen_name(&self, cx: &App) -> Result<String, Problem> {
        let name = tidy(&self.name.read(cx).value());
        let words = match name.is_empty() {
            true => text::nameless(),
            false if name.chars().count() > MOST => text::name_too_long(MOST),
            false if is_taken(&name, self.desk.read(cx).workspace()) => text::name_taken(),
            false => return Ok(name),
        };
        Err(Problem {
            at: At::Name,
            words,
        })
    }

    // ------------------------------------------------------------ drawing

    /// What did not work here.
    pub(super) fn problem_at(&self, at: At, palette: &Palette) -> Option<impl IntoElement + use<>> {
        let problem = self.problem.as_ref().filter(|problem| problem.at == at)?;
        let problem = note("agents-problem", Tone::Error, &problem.words, palette);
        Some(problem.text_size(tokens::size::BODY))
    }

    /// Without its token, which is not made yet or gone for good.
    fn code(&self, kind: Kind, token: Token, cx: &App) -> Option<impl IntoElement> {
        let desk = self.desk.read(cx);
        let copied = self.copied.as_ref();
        let replaces = match token {
            Token::Gone => copied.is_some_and(|copied| copied.replaces),
            Token::NotYet | Token::Full(_) => self.has_others(cx),
        };
        let words = kind.text(desk.for_agents()?, token, replaces)?;
        let hidden = words.rfind(token.words());
        let hidden = hidden.map(|at| at..at + token.words().len());
        Some(code("agents-command", words, hidden, cx))
    }

    /// There is no agent yet.
    fn setup(&self, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let palette = theme::palette(cx);
        let desk = self.desk.read(cx);
        let others: Vec<_> = desk.workspace().clients().collect();
        let others = others.last().map(|last| {
            let words = text::connected_already(&foreign::name(&last.name), others.len());
            v_flex()
                .gap(px(4.))
                .child(quiet("agents-others", words, palette).text_color(palette.text))
                .child(quiet("agents-apart", text::KEEP_APART, palette))
        });
        let has_program = desk.for_agents().is_some_and(|to| {
            let text = Kind::Program.text(to, Token::NotYet, false);
            text.is_some()
        });
        let wrong = self.problem.as_ref();
        let wrong = wrong.filter(|problem| problem.at == At::Name);
        let name = h_flex()
            .max_w(px(420.))
            .gap(px(10.))
            .child(
                div()
                    .flex_none()
                    .w(px(96.))
                    .text_color(palette.text_2)
                    .child(text::NAME),
            )
            .child(
                div().flex_1().min_w_0().child(
                    parts::field(&self.name, cx)
                        .small()
                        .h(px(26.))
                        .id("agents-name")
                        .aria_label(match wrong {
                            Some(problem) => form::wrong(text::NAME, &problem.words),
                            None => text::NAME.to_owned(),
                        })
                        .when(wrong.is_some(), |name| name.border_color(palette.error)),
                ),
            );
        let page = cx.weak_entity();
        let kinds = Choices {
            id: "agents-kind",
            name: text::KINDS.into(),
            all: match has_program {
                true => &KINDS,
                false => &KINDS[..2],
            },
            on: Some(self.kind),
            open: true,
            wrong: false,
        };
        let kinds = kinds.draw(
            &self.kinds,
            move |kind, window, cx| {
                // Otherwise the page is gone.
                let _ = page.update(cx, |page, cx| page.choose(kind, window, cx));
            },
            palette,
            window,
            cx,
        );
        let copy = parts::button("agents-copy", text::copy(self.kind))
            .primary()
            .on_click(cx.listener(|page, _, window, cx| page.copy(window, cx)));
        let command = v_flex()
            .gap(px(6.))
            .child(h_flex().child(kinds).child(div().flex_1()).child(copy))
            .children(self.code(self.kind, Token::NotYet, cx))
            .children(
                (self.kind == Kind::ClaudeCode && self.has_others(cx)).then(|| {
                    quiet("agents-one-in-a-folder", text::ONE_IN_A_FOLDER, palette)
                        .text_color(palette.text)
                }),
            )
            .child(small_print("agents-use", text::use_it(self.kind), palette))
            .child(small_print("agents-leaves", text::LEAVES_NOTHING, palette))
            .children(self.problem_at(At::Copy, palette));
        let name = v_flex()
            .gap(px(5.))
            .child(name)
            .children(self.problem_at(At::Name, palette));
        others
            .map(IntoElement::into_any_element)
            .into_iter()
            .chain([name.into_any_element(), command.into_any_element()])
            .collect()
    }

    fn waiting(&self, client: &Client, waits: Duration, cx: &Context<Self>) -> Vec<AnyElement> {
        let palette = theme::palette(cx);
        let Some(copied) = &self.copied else {
            return Vec::new();
        };
        let workspace = self.desk.read(cx).workspace();
        // One from before the copy says nothing about the copied command.
        let strangers = workspace.strangers();
        let stranger = strangers.filter(|stranger| stranger.last > client.token_since);
        let check = match stranger {
            Some(_) => Some(text::when_strange(copied.kind)),
            None => (waits >= SILENT_AFTER).then(|| text::when_silent(copied.kind)),
        };
        let waiting = match check {
            Some(_) => text::still_waiting(waits.as_secs()),
            None => text::waiting(&foreign::name(&client.name)),
        };
        let code = v_flex()
            .gap(px(6.))
            .children(self.code(copied.kind, Token::Gone, cx))
            .children(
                (copied.replaces && copied.kind == Kind::ClaudeCode).then(|| {
                    marked("agents-removes", text::REMOVES_FIRST, cx)
                        .text_size(tokens::size::BODY)
                        .text_color(palette.text_2)
                }),
            )
            .child(quiet(
                "agents-copied",
                text::copied(&ago_in_words(waits)),
                palette,
            ));
        let stranger = stranger.map(|stranger| {
            let words = text::stranger(&ago_in_words(ago(stranger.last)));
            note("agents-stranger", Tone::Plain, &words, palette)
        });
        let waiting = h_flex()
            .gap(px(8.))
            .child(parts::small(IconName::Clock))
            .child(quiet("agents-waiting", waiting, palette).text_color(palette.text))
            .child(div().flex_1())
            .child(
                parts::button("agents-new-token", text::NEW_TOKEN)
                    .track_focus(&self.again)
                    .on_click(cx.listener(|page, _, window, cx| page.copy(window, cx))),
            );
        let check = check.map(|steps| draw_steps(steps, cx));
        // What to check comes first, because it is why somebody looks at the page again.
        stranger
            .map(IntoElement::into_any_element)
            .into_iter()
            .chain(check.map(IntoElement::into_any_element))
            .chain([code.into_any_element(), waiting.into_any_element()])
            .chain(
                self.problem_at(At::Copy, palette)
                    .map(IntoElement::into_any_element),
            )
            .collect()
    }

    fn connected(&self, client: &Client, cx: &Context<Self>) -> Vec<AnyElement> {
        let palette = theme::palette(cx);
        let call = self.desk.read(cx).workspace().last_call(client.id);
        let last = call.map(|call| {
            h_flex()
                .gap(px(8.))
                .child(parts::small(IconName::Check).text_color(palette.text))
                .child(quiet(
                    "agents-last-call",
                    text::last_call_came(&ago_in_words(ago(call))),
                    palette,
                ))
        });
        let buttons = h_flex()
            .gap(px(8.))
            .child(
                parts::button("agents-to-tabs", text::TO_TABS)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectEvent::ToTabs))),
            )
            .child(
                parts::button("agents-another", text::ANOTHER)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectEvent::Another))),
            );
        last.map(IntoElement::into_any_element)
            .into_iter()
            .chain([buttons.into_any_element()])
            .collect()
    }

    /// Why an agent gets no answer, although all of its own is right.
    fn in_the_way(&self, cx: &App) -> Option<Words> {
        let desk = self.desk.read(cx);
        match desk.workspace().agents_state() {
            AgentsState::Stopped(why) => Some(text::stopped(why)),
            AgentsState::Paused => Some(text::paused()),
            AgentsState::Allowed => desk.for_agents().is_none().then(text::no_way),
        }
    }
}

/// Every kind, and last the one that is not always there.
const KINDS: [(Kind, &str); 3] = [
    (Kind::ClaudeCode, text::kind(Kind::ClaudeCode)),
    (Kind::Address, text::kind(Kind::Address)),
    (Kind::Program, text::kind(Kind::Program)),
];

/// A name that no agent has.
fn free_name(kind: Kind, workspace: &Workspace) -> String {
    let first = match kind {
        Kind::ClaudeCode => text::CLAUDE_CODE,
        Kind::Address | Kind::Program => text::SOME_AGENT,
    };
    let more = (2..).map(|number| format!("{first} {number}"));
    let mut names = std::iter::once(first.to_owned()).chain(more);
    let free = names.find(|name| !is_taken(name, workspace));
    free.unwrap_or_default()
}

/// Two ways to write a name that look the same are one name: accents as a part of their letter, and one usual space where
/// somebody has another one or several.
fn tidy(name: &str) -> String {
    let name: String = name.nfc().collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_taken(name: &str, workspace: &Workspace) -> bool {
    let key = |name: &str| tidy(name).to_lowercase();
    let name = key(name);
    let mut names = workspace.clients().map(|client| key(&client.name));
    names.any(|one| one == name)
}

pub(crate) fn refusal(why: &Rejection) -> Words {
    match why {
        Rejection::AgentsNotKnown => text::not_readable(),
        _ => text::refused(),
    }
}

/// What can be copied as it stands there, apart from the part that is dim.
pub(super) fn code(
    id: &'static str,
    words: String,
    dim: Option<std::ops::Range<usize>>,
    cx: &App,
) -> impl IntoElement + use<> {
    let palette = theme::palette(cx);
    let words = SharedString::from(words);
    let faint = HighlightStyle {
        color: Some(palette.text_3.into()),
        ..HighlightStyle::default()
    };
    let shown = StyledText::new(words.clone()).with_highlights(dim.map(|part| (part, faint)));
    said(id, Role::Label, words)
        .px(px(10.))
        .py(px(8.))
        .rounded(tokens::radius::CONTROL)
        .border_1()
        .border_color(palette.line)
        .bg(palette.canvas)
        .font_family(cx.theme().mono_font_family.clone())
        .font_features(theme::no_ligatures())
        .text_size(tokens::size::BODY)
        .line_height(relative(1.6))
        .child(shown)
}

fn draw_steps(steps: [&'static str; 3], cx: &App) -> Div {
    let palette = theme::palette(cx);
    let steps = steps.into_iter().enumerate().map(|(at, step)| {
        h_flex()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex_none()
                    .w(px(14.))
                    .text_color(palette.text_3)
                    .child((at + 1).to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(marked(("agents-check", at), step, cx)),
            )
    });
    v_flex().gap(px(6.)).children(steps)
}

fn small_print(
    id: &'static str,
    words: &'static str,
    palette: &Palette,
) -> impl IntoElement + use<> {
    quiet(id, words, palette)
        .text_size(tokens::size::META)
        .line_height(relative(1.5))
}

pub(super) fn heading(id: &'static str, words: &'static str) -> impl IntoElement {
    said(id, Role::Heading, words)
        .text_size(tokens::size::TITLE)
        .line_height(relative(1.5))
        .font_weight(FontWeight::SEMIBOLD)
        .child(words)
}

impl Focusable for Connect {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.now(cx) {
            Now::Nobody if self.desk.read(cx).for_agents().is_some() => self.name.focus_handle(cx),
            Now::Nobody | Now::Waiting(..) | Now::Connected(_) => self.focus.clone(),
        }
    }
}

impl Render for Connect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let now = self.now(cx);
        self.clock = match &now {
            Now::Nobody => None,
            Now::Waiting(..) => Some(parts::draw_again_in(SECOND, cx)),
            Now::Connected(_) => Some(parts::draw_again_in(SLOWLY, cx)),
        };
        let has_others = self.has_others(cx);
        let (title, says) = match &now {
            Now::Nobody if has_others => (text::CONNECT_ANOTHER.into(), Some(text::WHAT_IT_CAN)),
            Now::Nobody => (text::CONNECT.to_owned(), Some(text::WHAT_IT_CAN)),
            Now::Waiting(client, waits) if *waits >= SILENT_AFTER => {
                (text::no_call_from(&foreign::name(&client.name)), None)
            }
            Now::Waiting(client, _) => (text::connect(&foreign::name(&client.name)), None),
            Now::Connected(client) => (text::is_connected(&foreign::name(&client.name)), None),
        };
        // It does not count the seconds aloud.
        let news = match &now {
            Now::Nobody => String::new(),
            Now::Waiting(client, waits) if *waits < SILENT_AFTER => {
                text::waiting(&foreign::name(&client.name))
            }
            Now::Waiting(..) | Now::Connected(_) => title.clone(),
        };
        let can_call = self.desk.read(cx).for_agents().is_some();
        let agent = match &now {
            // There is nothing that somebody could copy, and the page says why.
            Now::Nobody if !can_call => Vec::new(),
            Now::Nobody => self.setup(window, cx),
            Now::Waiting(client, waits) => self.waiting(client, *waits, cx),
            Now::Connected(client) => self.connected(client, cx),
        };
        let in_the_way = self.in_the_way(cx);
        let in_the_way =
            in_the_way.map(|words| note("agents-in-the-way", Tone::Warning, &words, palette));
        let title = SharedString::from(title);
        let content = v_flex()
            .w_full()
            .max_w(px(760.))
            .gap(px(20.))
            .child(
                v_flex()
                    .child(
                        said("agents-title", Role::Heading, title.clone())
                            .text_size(tokens::size::DISPLAY)
                            .line_height(relative(1.3))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(says.map(|says| quiet("agents-can", says, palette).mt(px(4.)))),
            )
            .children(in_the_way)
            .children(agent)
            .child(self.draw_seen(cx))
            .children(self.draw_log(cx))
            .child(
                LiveRegion::new("agents-news", news)
                    .absolute()
                    .size_0()
                    .overflow_hidden(),
            );
        div()
            .id("agents-connect")
            .role(Role::Form)
            .aria_label(text::CONNECT)
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .child(
                h_flex()
                    .size_full()
                    .items_start()
                    .justify_center()
                    .px(tokens::space::XXL)
                    .pt(px(56.))
                    .pb(tokens::space::XXL)
                    .child(content)
                    .overflow_y_scrollbar(),
            )
    }
}
