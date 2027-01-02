//! A run that failed: what is said about it, and the way to its place in the text.
//!
//! | File | |
//! | --- | --- |
//! | `told` | which words stand there for which error |
//! | `missing` | what the schema knows about a name that does not exist |
//! | `foreign` | makes the text of a server safe to stand between ours |
//!
//! It stands in the lower half of a tab, alone or below the rows that had arrived. Where the error is in the text is
//! known to the editor, see `editor::place`.

pub(crate) mod foreign;
mod missing;
mod told;

use crate::{
    commands::editor as actions,
    desk::Desk,
    editor::{Editor, Place, PlaceChanged},
    parts,
    sources::Edit,
    strings::{errors as text, form::Words, progress, sources},
    theme::{self, tokens},
};
use gpui_kit::{
    Animation, AnimationExt, App, ClipboardItem, Context, Entity, FocusHandle, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription, Task,
    TestSupportExt, Window,
    component::{
        Disableable, button::ButtonVariants, h_flex, live_region::LiveRegion,
        scroll::ScrollableElement, v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, relative,
};
use missing::Looked;
use std::time::Duration;
use tandem_core::{
    ConnectError, Event, PasswordState, Run, RunEnd, RunId, RunLimits, RunState, Source,
    SourceConfig, SourceId, TabId, Workspace,
};
use told::Told;

/// How long the button says that it has copied.
const COPIED_FOR: Duration = Duration::from_secs(2);
/// How long the words for a screen reader are there. After that, coming back to the tab does not read them again.
const SAID_FOR: Duration = Duration::from_secs(3);
/// Of the server's text, a screen reader reads this much by itself.
const SAID_MOST: usize = 300;

pub(crate) struct Failure {
    desk: Entity<Desk>,
    tab: TabId,
    editor: Entity<Editor>,
    shown: Option<Shown>,
    scroll: ScrollHandle,
    /// Around everything. Takes the focus from a button that can no longer be pressed.
    focus: FocusHandle,
    text: FocusHandle,
    again: FocusHandle,
    settings: FocusHandle,
    go: FocusHandle,
    _events: [Subscription; 2],
}

struct Shown {
    run: RunId,
    source: SourceId,
    told: Told,
    /// How long it took to fail, and what had arrived.
    how_far: SharedString,
    /// What the schema knows about a name that does not exist.
    found: Option<Words>,
    said: Said,
    copied: Option<Task<()>>,
}

/// What a screen reader says by itself, once.
enum Said {
    NotYet,
    /// Only what was found in the schema, because it came later than the error.
    NotYetFound,
    Now {
        words: SharedString,
        _over: Task<()>,
    },
    Over,
}

/// Whether rows had arrived before the error. They stay, so the error must leave them room.
pub(crate) fn has_rows_above(run: &Run) -> bool {
    has_failed(run) && run.tally.rows > 0
}

pub(crate) fn has_failed(run: &Run) -> bool {
    matches!(run.state, RunState::Finished(RunEnd::Failed(_)))
}

/// Why there is no connection, for somebody who runs nothing: our words, and the server's own if they say more.
pub(crate) fn not_connected(
    error: &ConnectError,
    source: &Source,
) -> (Words, Option<SharedString>) {
    let SourceConfig::Postgres(config) = &source.config;
    let has_password = source.password != PasswordState::NotGiven;
    let told = Told::not_connected(error, Some((config, has_password)));
    let said = told.said.map(|(_, message)| message);
    (told.plain.unwrap_or_default(), said)
}

impl Failure {
    pub fn new(
        desk: Entity<Desk>,
        editor: Entity<Editor>,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = [
            cx.subscribe_in(&desk, window, |failure, _, event, window, cx| match event {
                Event::RunChanged { tab, .. } if *tab == failure.tab => failure.follow(cx),
                Event::CatalogChanged(source) => failure.look_again(*source, cx),
                // Its settings are gone too.
                Event::SourceRemoved(_) => {
                    failure.keep_focus(window, cx);
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe_in(
                &editor,
                window,
                |failure, _, _: &PlaceChanged, window, cx| {
                    failure.keep_focus(window, cx);
                    cx.notify();
                },
            ),
        ];
        let mut failure = Self {
            desk,
            tab,
            editor,
            shown: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            text: cx.focus_handle(),
            again: cx.focus_handle(),
            settings: cx.focus_handle(),
            go: cx.focus_handle(),
            _events: events,
        };
        failure.follow(cx);
        failure
    }

    /// Whether the next key goes to something in here.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let run = newest_run(workspace, self.tab);
        let known = self.shown.as_ref().map(|shown| shown.run);
        // A failed run changes once more at most, when its rows leave the memory.
        if run.is_some_and(|run| known == Some(run.id) && has_failed(run)) {
            return;
        }
        let shown = run.and_then(|run| {
            let source = workspace.source(run.source);
            let name = source.map(|source| foreign::name(&source.name));
            let name = name.as_deref().unwrap_or(progress::THE_SOURCE);
            Some(Shown {
                run: run.id,
                source: run.source,
                told: Told::of(run, source.map(|source| &**source))?,
                how_far: progress::how_far(run, name).into(),
                found: None,
                said: Said::NotYet,
                copied: None,
            })
        });
        if shown.is_some() || self.shown.is_some() {
            self.shown = shown;
            self.scroll = ScrollHandle::new();
            self.look_for_the_name(cx);
            cx.notify();
        }
    }

    /// The source whose settings can help.
    fn settings_of(&self, cx: &App) -> Option<SourceId> {
        let shown = self.shown.as_ref().filter(|shown| shown.told.settings)?;
        let source = self.desk.read(cx).workspace().source(shown.source)?;
        Some(source.id)
    }

    fn look_again(&mut self, source: SourceId, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let shown = self.shown.as_ref();
        let run = shown.and_then(|shown| workspace.run(shown.run));
        if run.is_some_and(|run| run.source == source && missing::is_about_a_name(run)) {
            self.look_for_the_name(cx);
        }
    }

    /// The server did not find a name, so the schema is read again. What was said stays until that is over.
    fn look_for_the_name(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let desk = self.desk.read(cx);
        let run = desk.workspace().run(shown.run);
        let of = run.and_then(|run| Some((run, desk.workspace().source(run.source)?)));
        let looked = match of {
            Some((run, source)) => missing::look(run, source, desk.runtime()),
            None => Looked::Nothing,
        };
        let found = match looked {
            Looked::NotYet => return,
            Looked::Nothing => None,
            Looked::Said(words) => Some(words),
        };
        if shown.found == found {
            return;
        }
        if found.is_some() && !matches!(shown.said, Said::NotYet) {
            shown.said = Said::NotYetFound;
        }
        shown.found = found;
        cx.notify();
    }

    /// A button that is switched off hears no keys, and then none would work in the tab any more.
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let can_go = matches!(editor.place(), Place::Here { .. });
        let lost = (!can_go && self.go.is_focused(window))
            || (!editor.can_run_again() && self.again.is_focused(window))
            || (self.settings_of(cx).is_none() && self.settings.is_focused(window));
        if lost {
            window.focus(&self.focus, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let Some(copied) = shown.told.copied.clone() else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(copied));
        shown.copied = Some(cx.spawn(async move |failure, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            // The only error is that the tab is gone.
            let _ = failure.update(cx, |failure, cx| {
                if let Some(shown) = &mut failure.shown {
                    shown.copied = None;
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// What a screen reader has to say now. It begins when it is drawn first, because a tab in the background says
    /// nothing, and stays the same whatever is typed in the meantime.
    fn says(&mut self, cx: &mut Context<Self>) -> Option<SharedString> {
        let shown = self.shown.as_mut()?;
        let found = shown.found.as_ref().map(as_one);
        let words = match shown.said {
            Said::NotYet => {
                let told = &shown.told;
                let said = told.said.as_ref().map(|(code, message)| {
                    let code = code.as_ref().map_or("", |code| code.as_str());
                    (code, foreign::short(message, SAID_MOST))
                });
                let said = said
                    .as_ref()
                    .map(|(code, message)| (*code, message.as_str()));
                let place = self.editor.read(cx).error_says();
                Some(text::announced(
                    told.plain.as_ref(),
                    said,
                    place,
                    found.as_deref(),
                ))
            }
            Said::NotYetFound => found,
            Said::Now { .. } | Said::Over => None,
        };
        if let Some(words) = words {
            let over = cx.spawn(async move |failure, cx| {
                cx.background_executor().timer(SAID_FOR).await;
                let _ = failure.update(cx, |failure, cx| {
                    if let Some(shown) = &mut failure.shown {
                        shown.said = Said::Over;
                    }
                    cx.notify();
                });
            });
            shown.said = Said::Now {
                words: words.into(),
                _over: over,
            };
        }
        match &shown.said {
            Said::Now { words, .. } => Some(words.clone()),
            Said::NotYet | Said::NotYetFound | Said::Over => None,
        }
    }

    /// The text has no other element that hears keys, and a long one has to be read without a mouse too.
    fn scroll_by_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let page = self.scroll.bounds().size.height - px(24.);
        let by = match event.keystroke.key.as_str() {
            "up" => px(24.),
            "down" => px(-24.),
            "pageup" => page,
            "pagedown" | "space" => -page,
            "home" => self.scroll.max_offset().y,
            "end" => -self.scroll.max_offset().y,
            _ => return,
        };
        let mut offset = self.scroll.offset();
        offset.y = (offset.y + by).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(offset);
        cx.stop_propagation();
        cx.notify();
    }

    fn words(
        &self,
        shown: &Shown,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let Told {
            plain, said, more, ..
        } = &shown.told;
        let ours = |id: &'static str, words: &Words| {
            let all = SharedString::from(as_one(words));
            let strong = (!words.0.is_empty()).then(|| {
                let strong = HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..HighlightStyle::default()
                };
                (0..words.0.len(), strong)
            });
            parts::said(id, Role::Label, all.clone())
                .flex_none()
                .child(StyledText::new(all).with_highlights(strong))
        };
        let plain = plain.as_ref().map(|words| ours("error-plain", words));
        let found = shown.found.as_ref();
        let found = found.map(|words| ours("error-found", words));
        let said = said.as_ref().map(|(code, message)| {
            let all = match code {
                Some(code) => format!("{code}: {message}"),
                None => message.to_string(),
            };
            let code = code.clone().map(|code| {
                div()
                    .flex_none()
                    .text_color(palette.error)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(code)
            });
            parts::said("error-said", Role::Label, all)
                // Or a long text would be cut instead of scrolled.
                .flex_none()
                .flex()
                .items_start()
                .gap(px(8.))
                .px(px(10.))
                .py(px(8.))
                .rounded(tokens::radius::CONTROL)
                .bg(palette.error_tint)
                .overflow_hidden()
                .children(code)
                .child(div().flex_1().min_w_0().child(message.clone()))
        });
        let more = more.iter().enumerate();
        let more = more.map(|(at, line)| {
            parts::said(("error-more", at), Role::Label, line.clone())
                .flex_none()
                .child(line.clone())
        });
        let scrolls = self.scrolls();
        div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                v_flex()
                    .id("error-text")
                    .test_support()
                    .track_focus(&self.text.clone().tab_stop(scrolls))
                    .on_key_down(cx.listener(|failure, event, _, cx| {
                        failure.scroll_by_key(event, cx);
                    }))
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .min_h_0()
                    .p(px(12.))
                    .gap(px(10.))
                    .children(plain)
                    .children(said)
                    .children(more)
                    .children(found),
            )
            .vertical_scrollbar(&self.scroll)
            .when(self.text.is_focused(window), |area| {
                area.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(palette.human),
                )
            })
    }

    fn scrolls(&self) -> bool {
        self.scroll.max_offset().y > px(0.)
    }

    /// Always to be seen, however long the text above is.
    fn buttons(&self, shown: &Shown, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let editor = self.editor.read(cx);
        let again = shown.told.again.map(|name| {
            parts::button("error-again", name)
                .primary()
                .track_focus(&self.again)
                .disabled(!editor.can_run_again())
                .on_click(cx.listener(|failure, _, window, cx| {
                    failure.editor.update(cx, |editor, cx| {
                        let sent = editor.run_again(RunLimits::default(), window, cx);
                        editor.say(sent, cx);
                    });
                }))
        });
        let settings = self.settings_of(cx).map(|source| {
            parts::button("error-settings", sources::OPEN_SETTINGS)
                .track_focus(&self.settings)
                .on_click(move |_, window, cx| {
                    window.dispatch_action(Box::new(Edit(source)), cx);
                })
        });
        let place = editor.place();
        let go = (place != Place::Unknown).then(|| {
            let command = &actions::GO_TO_ERROR;
            parts::button("error-go", command.title)
                .children(parts::keys(command))
                // It is the best that can be done only where we do not know what the error means.
                .when(shown.told.plain.is_none(), |button| button.primary())
                .track_focus(&self.go)
                .disabled(place == Place::Changed)
                .on_click(cx.listener(|failure, _, window, cx| {
                    failure
                        .editor
                        .update(cx, |editor, cx| editor.go_to_error(window, cx));
                }))
        });
        let copy = shown.told.copied.is_some().then(|| {
            let name = match shown.copied {
                Some(_) => text::COPIED,
                None => text::COPY,
            };
            parts::button("error-copy", name)
                .on_click(cx.listener(|failure, _, _, cx| failure.copy(cx)))
        });
        let changed = match place {
            _ if shown.told.again.is_some() && !editor.can_run_again() => text::STATEMENT_CHANGED,
            Place::Changed => text::LINE_CHANGED,
            Place::Unknown | Place::Here { .. } => "",
        };
        let how_far = format!("{} {changed}", shown.how_far);
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(px(8.))
            .px(px(12.))
            .pb(px(12.))
            .when(self.scrolls(), |row| {
                row.pt(px(8.)).border_t_1().border_color(palette.line)
            })
            .children(again)
            .children(settings)
            .children(go)
            .children(copy)
            // Beside the buttons if it can stand there on one line or two, otherwise below them.
            .child(
                parts::quiet("error-how-far", how_far.trim_end().to_owned(), palette)
                    .flex_1()
                    .min_w(px(240.)),
            )
    }
}

/// The first half may be empty, if nothing in it is more important than the rest.
fn as_one((what, then): &Words) -> String {
    match what.is_empty() {
        true => then.clone(),
        false => format!("{what} {then}"),
    }
}

fn newest_run(workspace: &Workspace, tab: TabId) -> Option<&Run> {
    Some(workspace.run(workspace.tab(tab)?.run?)?)
}

impl Render for Failure {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let says = self.says(cx);
        let Some(shown) = &self.shown else {
            return div().into_any_element();
        };
        let run = shown.run.number();
        v_flex()
            .id("error")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .text_size(tokens::size::BODY)
            .line_height(relative(tokens::line::UI))
            .font_features(theme::no_ligatures())
            .child(self.words(shown, window, cx))
            .child(self.buttons(shown, cx))
            // A new id for each run, so that the same error is read again when it comes again.
            .children(says.map(|says| {
                div()
                    .id("error-announced")
                    .aria_label(says.clone())
                    .test_support()
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .child(LiveRegion::new(("error-announced", run), says))
            }))
            // The same error may come back within a few milliseconds, and then nothing else would move.
            .with_animation(
                ("error", run),
                Animation::new(tokens::motion::PANEL),
                |error, done| error.opacity(done),
            )
            .into_any_element()
    }
}
