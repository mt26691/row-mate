//! The upper half of a SQL tab: a row with its source, Run and Cancel, and the text below.
//!
//! | File | |
//! | --- | --- |
//! | `text` | keeps the workspace's text equal to the one on the screen |
//! | `statements` | what Run would send now |
//! | `bracket` | shows it beside the line numbers |
//! | `place` | where the error of the newest run is in the text |
//! | `mark` | underlines it |
//! | `colors` | colors the words, strings and comments |
//! | `source` | the button that shows the source of the tab and changes it |
//! | `progress` | how far the newest run has come. Stands in the lower half. |

mod bracket;
mod colors;
mod mark;
mod place;
mod progress;
mod source;
mod statements;
#[cfg(test)]
mod tests;
mod text;
mod typing;

pub(crate) use place::Place;
pub(crate) use progress::{Asked, Progress};

use crate::{
    commands::{self, editor as actions},
    desk::Desk,
    errors::foreign,
    looks::{Looks, Ways},
    parts::{self, menu::OpenMenu},
    shell::fit::Fit,
    strings::{editor as words, errors},
    theme::{self, tokens},
};
use colors::Colors;
use gpui_kit::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, TestSupportExt, Window,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{self, EditorState, GutterStyle, RopeExt},
        v_flex,
    },
    div, px, relative,
};
use place::Trail;
use statements::{Found, Statements};
use std::{mem, sync::Arc, time::Duration};
use tandem_core::{
    Command, Event, Rejection, Removal, Revision, Rope, Run, RunLimits, RunState, RunTarget,
    Selection, SourceId, TabId, TabText, TextRange, Workspace,
};
use tandem_runtime::StatementSpan;
use text::{Agreed, Change};

/// How long the bracket may stand on lines that nobody has confirmed since the last key. An answer usually takes a few
/// milliseconds, so this is over only when something is stuck.
const PATIENCE: Duration = Duration::from_millis(500);

/// The narrowest pane that has the keys behind Run and Cancel.
const ROOM_FOR_HINTS: f32 = 760.;

/// Of the word with the error, a screen reader says this much.
const WORD: usize = 40;

pub struct Editor {
    desk: Entity<Desk>,
    tab: TabId,
    /// The source whose language the text is shown in.
    on: Option<SourceId>,
    /// The kit's editor. It owns the text on the screen, the cursor, the scroll position and the undo history.
    state: Entity<EditorState>,
    agreed: Agreed,
    statements: Statements,
    trail: Trail,
    /// The next frame scrolls to the error. Where it is on the screen is known only then.
    reveal: bool,
    asking: Asking,
    /// See [`Self::look_again`].
    can_run_again: bool,
    /// Why the last Run or Cancel did nothing.
    refused: Option<SharedString>,
    able: Able,
    /// Of the sources.
    menu: Option<OpenMenu>,
    source: FocusHandle,
    /// Around the kit's editor, which has a focus of its own.
    around: FocusHandle,
    looks: Looks<Selected>,
    _watching: [Subscription; 2],
}

/// What is selected in the text, and in which one.
type Selected = Option<(Revision, TextRange)>;

const SELECTED: Ways<Editor, Selected> = Ways {
    slot: |editor| &mut editor.looks,
    now: |editor, _| match editor.statements.target() {
        RunTarget::Selection(range) => Some((editor.agreed.seen(), range)),
        RunTarget::AtCursor(_) | RunTarget::All => None,
    },
    tell: Editor::tell_selected,
};

/// "Go to the error" or "Run again" can do something else than before.
pub(crate) struct PlaceChanged;

impl EventEmitter<PlaceChanged> for Editor {}

/// Questions to the runtime. Dropping one gives it up.
#[derive(Default)]
struct Asking {
    text: Option<Task<()>>,
    selection: Option<Task<()>>,
    patience: Option<Task<()>>,
}

/// What can be pressed now.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Able {
    run: bool,
    cancel: bool,
}

impl Editor {
    pub fn new(
        desk: Entity<Desk>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let workspace = desk.read(cx).workspace();
        let able = Able::now(workspace, tab);
        let opened = workspace.tab(tab);
        let revision = opened.map_or(Revision::FIRST, |tab| tab.revision);
        let content = opened.map_or_else(String::new, |tab| tab.text.to_string());
        let on = opened.map(|tab| tab.source);
        let source = on.and_then(|source| workspace.source(source));
        let language = source.map(|source| desk.read(cx).runtime().language(&source.config));
        let state = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language("sql")
                .folding(false)
                // One line of the text is one row, as in the mockups, so the numbers and the columns of a query stand.
                .soft_wrap(false)
                // T1107 brings our own find bar.
                .searchable(false)
                .placeholder(words::WRITE_HERE)
                .default_value(content);
            if let Some(language) = language {
                Colors::new(language).show_in(&mut state, cx);
            }
            state
        });
        let watching = [
            // Every key, every step of the cursor and every letter of a composition ends up here, before anything else
            // happens in the app.
            cx.observe_in(&state, window, |editor, _, window, cx| {
                editor.look(window, cx)
            }),
            cx.subscribe_in(&desk, window, Self::on_event),
        ];
        let mut editor = Self {
            agreed: Agreed::new(desk.clone(), tab, revision, state.read(cx).text()),
            statements: Statements::new(target(state.read(cx))),
            trail: Trail::default(),
            reveal: false,
            on,
            desk,
            tab,
            state,
            asking: Asking::default(),
            can_run_again: false,
            refused: None,
            able,
            menu: None,
            source: cx.focus_handle(),
            around: cx.focus_handle(),
            looks: Looks::default(),
            _watching: watching,
        };
        editor.follow_run(cx);
        editor.ask_text(cx);
        editor
    }

    /// These work wherever the focus is in the tab, so `tab` is the element around its editor and its results.
    pub(crate) fn handle_commands(editor: &Entity<Self>, tab: Div) -> Div {
        let (run, cancel, go) = (editor.clone(), editor.clone(), editor.clone());
        tab.key_context(actions::CONTEXT)
            .on_action(move |_: &actions::Run, window, cx| {
                run.update(cx, |editor, cx| editor.run(window, cx));
            })
            .on_action(move |_: &actions::Cancel, _, cx| {
                cancel.update(cx, |editor, cx| editor.cancel(cx));
            })
            .on_action(move |_: &actions::GoToError, window, cx| {
                go.update(cx, |editor, cx| editor.go_to_error(window, cx));
            })
    }

    fn on_event(
        &mut self,
        _: &Entity<Desk>,
        event: &Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::TabEdited { tab, .. } if *tab == self.tab => self.follow(window, cx),
            Event::RunChanged { tab, .. } if *tab == self.tab => {
                let able = Able::now(self.desk.read(cx).workspace(), self.tab);
                let before = mem::replace(&mut self.able, able);
                self.follow_run(cx);
                // Rows arrive many times a second, and nothing in this half changes with them.
                if able != before {
                    self.refused = None;
                    cx.notify();
                }
            }
            Event::TabChanged(tab) if *tab == self.tab => self.follow_tab(cx),
            Event::SourceAdded(_) | Event::SourceChanged(_) | Event::SourceRemoved(_) => {
                let able = Able::now(self.desk.read(cx).workspace(), self.tab);
                if mem::replace(&mut self.able, able) != able {
                    self.look_again(cx);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// The tab may be on another source now: nothing has run there, and it may split a text in another way.
    fn follow_tab(&mut self, cx: &mut Context<Self>) {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        self.able = Able::now(workspace, self.tab);
        let source = workspace.tab(self.tab).map(|tab| tab.source);
        if source != self.on {
            self.on = source;
            let source = source.and_then(|source| workspace.source(source));
            if let Some(source) = source {
                let language = desk.runtime().language(&source.config);
                self.state
                    .update(cx, |state, cx| Colors::new(language).show_in(state, cx));
            }
            self.refused = None;
            self.ask_text(cx);
            self.ask_selection(cx);
        }
        self.follow_run(cx);
        cx.notify();
    }

    /// Looks at what is on the screen now and takes over what has changed since the last time.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let (shown, target) = (state.text().clone(), target(state));
        // Always, because this view is drawn only when it says so, and the kit's editor also tells of its caret.
        cx.notify();
        Looks::moved(self, SELECTED, cx);
        let change = self.agreed.typed(&shown, cx);
        if change.is_none() && target == self.statements.target() {
            // An edit of somebody else may have waited for the end of a composition.
            self.follow(window, cx);
            return;
        }
        self.ask_about(change, target, cx);
        self.refused = None;
    }

    /// Takes over what somebody else did to the text of this tab. Our own edits are reported too, and change nothing.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The kit would end the composition, and what the person types next goes over the edit, see `Agreed::typed`.
        // S4 tells the workspace when somebody composes, so that an agent's edit waits there.
        if self.state.read(cx).is_composing() {
            return;
        }
        let edit = self.agreed.behind(cx);
        if let Some(edit) = &edit {
            let replaced = [(edit.range.into(), edit.text.as_str())];
            let change = Change::of(edit);
            self.state.update(cx, |state, cx| {
                let selected = state.selected_range();
                let backwards = state.cursor() == selected.start;
                state.replace_ranges(replaced, window, cx);
                // The kit puts the cursor behind what it has replaced, and the next Run would send that.
                let selected = change.moves(selected.start)..change.moves(selected.end);
                state.set_selected_range_with_direction(selected, backwards, cx);
            });
        }
        let state = self.state.read(cx);
        let (shown, target) = (state.text().clone(), target(state));
        self.agreed.followed(&shown, cx);
        if let Some(edit) = &edit {
            self.ask_about(Some(Change::of(edit)), target, cx);
            Looks::moved(self, SELECTED, cx);
        }
    }

    fn tell_selected(&mut self, selected: &Selected, cx: &mut Context<Self>) -> bool {
        let selection = Selection::Text {
            revision: self.agreed.seen(),
            range: selected.map(|(_, range)| range),
        };
        let command = Command::SelectionChanged {
            tab: self.tab,
            selection,
        };
        // Refused if the text has changed in this moment, and then the next look tells it.
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        sent.is_ok()
    }

    /// Asks what Run would send after the text or the cursor has changed.
    fn ask_about(&mut self, change: Option<Change>, target: RunTarget, cx: &mut Context<Self>) {
        if let Some(change) = change {
            self.statements.edited(change);
            self.lead(cx, |trail, text| trail.edited(change, text));
            self.ask_text(cx);
        }
        self.statements.aim(target);
        self.ask_selection(cx);
    }

    fn follow_run(&mut self, cx: &mut Context<Self>) {
        let run = newest_run(self.desk.read(cx).workspace(), self.tab).cloned();
        self.lead(cx, |trail, text| trail.follow(run.as_deref(), text));
        self.look_again(cx);
    }

    fn lead(&mut self, cx: &mut Context<Self>, step: impl FnOnce(&mut Trail, &Rope)) {
        let before = self.trail.place();
        step(&mut self.trail, self.agreed.text());
        let after = self.trail.place();
        if before == after {
            return;
        }
        cx.notify();
        // With every line above it the place moves, and nobody but the mark has to know that.
        if mem::discriminant(&before) != mem::discriminant(&after) {
            cx.emit(PlaceChanged);
        }
    }

    fn ask_text(&mut self, cx: &mut Context<Self>) {
        // First, so that the runtime does not finish the old question before it turns to the new one.
        self.asking.text = None;
        self.asking.text = self.ask(self.agreed.text().clone(), cx, |editor, spans, cx| {
            editor.statements.found_in_text(spans);
            editor.look_again(cx);
        });
    }

    fn ask_selection(&mut self, cx: &mut Context<Self>) {
        self.asking.selection = None;
        let RunTarget::Selection(range) = self.statements.target() else {
            return;
        };
        let mut piece = self.agreed.text().clone();
        piece.remove(range.end()..);
        piece.remove(..range.start());
        self.asking.selection = self.ask(piece, cx, move |editor, spans, _| {
            let moved = |at: TextRange| {
                TextRange::new(range.start() + at.start(), range.start() + at.end())
            };
            let spans = spans.into_iter().map(|span| StatementSpan {
                range: moved(span.range),
                reach: moved(span.reach),
            });
            editor.statements.found_in_selection(spans.collect());
        });
    }

    fn ask(
        &mut self,
        text: impl Into<TabText>,
        cx: &mut Context<Self>,
        found: impl FnOnce(&mut Self, Vec<StatementSpan>, &mut Context<Self>) + 'static,
    ) -> Option<Task<()>> {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        let source = workspace.source(workspace.tab(self.tab)?.source)?;
        let answer = desk.runtime().statements(&source.config, &text.into());
        self.asking.patience.get_or_insert_with(|| {
            cx.spawn(async move |editor, cx| {
                cx.background_executor().timer(PATIENCE).await;
                // The only error is that the tab is gone.
                let _ = editor.update(cx, |editor, cx| {
                    editor.statements.forget();
                    editor.look_again(cx);
                    cx.notify();
                });
            })
        });
        Some(cx.spawn(async move |editor, cx| {
            let spans = answer.await;
            let _ = editor.update(cx, |editor, cx| {
                found(editor, spans, cx);
                if editor.statements.found().is_some() {
                    editor.asking.patience = None;
                }
                cx.notify();
            });
        }))
    }

    /// Runs what the person sees. That includes letters that are still being composed, and the composition goes on:
    /// ending it here would leave the input method with letters of its own, which it would send once more.
    pub(crate) fn run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look(window, cx);
        let shown = self.state.read(cx).text().clone();
        self.agreed.make_sure(&shown, cx);
        // If nobody knows yet, the runtime finds the statement itself. Being fast is no reason to be refused.
        let sent = match self.statements.found() {
            Some(Found::Nothing) => Err(words::nothing_to_run(
                self.agreed.text().len() == 0,
                self.statements.target(),
            )),
            Some(Found::Several) => Err(words::SEVERAL_SELECTED),
            Some(Found::One(_)) | None => {
                self.send_run(self.statements.target(), RunLimits::default(), cx)
            }
        };
        self.say(sent, cx);
    }

    fn send_run(
        &mut self,
        target: RunTarget,
        limits: RunLimits,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let command = Command::RunTab {
            tab: self.tab,
            revision: self.agreed.seen(),
            target,
            limits,
            reason: None,
        };
        let sent = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        sent.map(|_| ()).map_err(words::run_refused)
    }

    /// Says beside Run why a button did nothing.
    pub(crate) fn say(&mut self, sent: Result<(), &'static str>, cx: &mut Context<Self>) {
        self.refused = sent.err().map(Into::into);
        cx.notify();
    }

    /// Sends the statement of the newest run once more, wherever the cursor is now. Answers why it did not.
    pub(crate) fn run_again(
        &mut self,
        limits: RunLimits,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        self.look(window, cx);
        self.send_run(self.again(cx)?, limits, cx)
    }

    pub(crate) fn can_run_again(&self) -> bool {
        self.can_run_again
    }

    /// What gets the result of the newest run once more, or why nothing does. In a text that has changed since, only a
    /// whole statement that reads the same: its letters may also stand in a comment or in a longer statement, and who
    /// presses the button must not get anything that Run would not send.
    fn again(&self, cx: &App) -> Result<RunTarget, &'static str> {
        let workspace = self.desk.read(cx).workspace();
        let run = newest_run(workspace, self.tab).ok_or(errors::STATEMENT_CHANGED)?;
        if !has_changed(workspace, self.tab, run) {
            return Ok(run.target);
        }
        let statements = self.statements.of_text().ok_or(words::TEXT_JUST_CHANGED)?;
        let text = self.agreed.text();
        let ran = run.statement.filter(|ran| ran.fits(&run.text));
        let ran = ran
            .map(|ran| run.text.slice(ran))
            .ok_or(errors::STATEMENT_CHANGED)?;
        let same = statements.iter().find(|one| text.slice(one.range) == ran);
        let same = same.map(|one| RunTarget::Selection(one.range));
        same.ok_or(errors::STATEMENT_CHANGED)
    }

    /// Not called before the runtime has read a changed text, or the button would come and go with every letter.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        let can = self.able.run && self.again(cx).is_ok();
        if mem::replace(&mut self.can_run_again, can) != can {
            cx.emit(PlaceChanged);
        }
    }

    pub(crate) fn place(&self) -> Place {
        self.trail.place()
    }

    /// Where the error is, in words.
    pub(crate) fn error_says(&self) -> Option<String> {
        let Place::Here { word, .. } = self.trail.place() else {
            return None;
        };
        let text = self.agreed.text();
        let line = text.offset_to_point(word.start()).row + 1;
        let word = foreign::short(&text.slice(word).to_string(), WORD);
        Some(errors::marked(line, &word))
    }

    pub(crate) fn go_to_error(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.trail.place() {
            Place::Here { at, .. } => {
                window.focus(&self.state.focus_handle(cx), cx);
                self.state
                    .update(cx, |state, cx| state.set_selected_range(at..at, cx));
                self.reveal = true;
                cx.notify();
            }
            Place::Changed => {
                self.refused = Some(errors::LINE_CHANGED.into());
                cx.notify();
            }
            Place::Unknown => {}
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        let refused = cancel(&self.desk, self.tab, cx).err();
        self.refused = refused.map(|_| words::TOO_LATE_TO_CANCEL.into());
        cx.notify();
    }

    /// On one side of a split window there is none.
    fn has_room_for_hints(&self, window: &Window, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        let side = workspace.tab(self.tab).map(|tab| tab.side);
        let fit = Fit::now(window, workspace.layout());
        side.is_none_or(|side| fit.side(side) >= ROOM_FOR_HINTS)
    }

    fn row(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let press = match self.has_room_for_hints(window, cx) {
            true => press,
            false => press_narrow,
        };
        h_flex()
            .flex_none()
            .h(px(36.))
            .px(px(10.))
            .gap(px(8.))
            .border_b_1()
            .border_color(palette.line)
            .text_size(tokens::size::BODY)
            .child(self.source_button(cx))
            .child(div().flex_none().w(px(1.)).h(px(16.)).bg(palette.line))
            .child(
                press("editor-run", &actions::RUN)
                    .primary()
                    .disabled(!self.able.run)
                    .on_click(cx.listener(|editor, _, window, cx| editor.run(window, cx))),
            )
            .child(
                press("editor-cancel", &actions::CANCEL)
                    .ghost()
                    .disabled(!self.able.cancel)
                    .on_click(cx.listener(|editor, _, _, cx| editor.cancel(cx))),
            )
            .children(self.refused.clone().map(|refused| {
                div()
                    .id("editor-refused")
                    .role(Role::Status)
                    .aria_label(refused.clone())
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(refused)
            }))
    }

    fn bracket(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let marked = self.statements.marked()?;
        let text = self.agreed.text();
        let line = |at: usize| text.offset_to_point(at).row;
        let lines = line(marked.start())..=line(marked.end());
        let says = words::will_run(lines.start() + 1, lines.end() + 1);
        Some(bracket::bracket(
            self.state.clone(),
            lines,
            says.into(),
            theme::palette(cx).human.into(),
        ))
    }

    fn mark(&mut self, cx: &App) -> Option<impl IntoElement + use<>> {
        let reveal = mem::take(&mut self.reveal);
        let Place::Here { word, .. } = self.trail.place() else {
            return None;
        };
        let (says, color) = (self.error_says()?, theme::palette(cx).error);
        Some(mark::mark(
            self.state.clone(),
            word,
            says.into(),
            color.into(),
            reveal,
        ))
    }
}

/// What the cursor or the selection means. Of several cursors, it is the one that the kit calls the active one.
fn target(state: &EditorState) -> RunTarget {
    let selected = state.selected_range();
    match selected.is_empty() {
        true => RunTarget::AtCursor(state.cursor()),
        false => RunTarget::Selection(TextRange::new(selected.start, selected.end)),
    }
}

/// A button for a command, with its keys behind the name.
fn press(id: &'static str, command: &commands::Command) -> Button {
    parts::button(id, command.title).children(parts::keys(command))
}

/// The same where there is no room for the keys. They are in its tooltip.
fn press_narrow(id: &'static str, command: &commands::Command) -> Button {
    let button = parts::button(id, command.title);
    button.tooltip_with_action(command.title, &*(command.action)(), None)
}

/// Cancels the newest run of this tab, if there is something to cancel.
fn cancel(desk: &Entity<Desk>, tab: TabId, cx: &mut App) -> Result<(), Rejection> {
    let workspace = desk.read(cx).workspace();
    let Some(run) = newest_run(workspace, tab).filter(|run| can_cancel(&run.state)) else {
        return Ok(());
    };
    let command = Command::CancelRun { run: run.id };
    desk.update(cx, |desk, cx| desk.send(command, cx))?;
    Ok(())
}

/// Whether the person sees another text now than the one that ran.
pub(crate) fn has_changed(workspace: &Workspace, tab: TabId, run: &Run) -> bool {
    // Comparing takes longer the longer the text is, and most of the time nothing has changed.
    workspace
        .tab(tab)
        .is_some_and(|tab| tab.revision != run.revision && tab.text != run.text)
}

fn newest_run(workspace: &Workspace, tab: TabId) -> Option<&Arc<Run>> {
    workspace.run(workspace.tab(tab)?.run?)
}

/// Also at the limit: the server keeps the statement open there.
fn can_cancel(state: &RunState) -> bool {
    match state {
        RunState::Queued | RunState::Running | RunState::Streaming | RunState::Paused { .. } => {
            true
        }
        RunState::Cancelling(_) | RunState::Finished(_) => false,
    }
}

impl Able {
    fn now(workspace: &Workspace, tab: TabId) -> Self {
        let state = newest_run(workspace, tab).map(|run| &run.state);
        let source = workspace
            .tab(tab)
            .and_then(|tab| workspace.source(tab.source));
        let has_source =
            source.is_some_and(|source| workspace.removal(source.id) != Some(Removal::UnderWay));
        // At the limit too. The new run then ends the one that waits there.
        let is_over = matches!(
            state,
            None | Some(RunState::Finished(_) | RunState::Paused { .. })
        );
        Self {
            run: has_source && is_over,
            cancel: state.is_some_and(can_cancel),
        }
    }
}

impl Focusable for Editor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.agreed.is_shown();
        let palette = theme::palette(cx);
        let gutter = GutterStyle::default()
            .with_gap(bracket::ROOM)
            .with_line_number_color(palette.text_3.into())
            .with_active_line_number_color(palette.text_3.into());
        v_flex().size_full().child(self.row(window, cx)).child(
            div()
                .id("editor")
                .test_support()
                .track_focus(&self.around)
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    input::Editor::new(&self.state)
                        .aria_label(words::SQL)
                        .appearance(false)
                        .gutter_style(gutter)
                        .h(relative(1.))
                        .line_height(relative(tokens::line::EDITOR))
                        .font_features(theme::no_ligatures()),
                )
                .child(typing::typing(self.state.clone()))
                .children(self.bracket(cx))
                .children(self.mark(cx)),
        )
    }
}
