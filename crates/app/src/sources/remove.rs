//! The question before a source is removed, and the one that comes back if it did not work.
//!
//! It only asks. Who opens it sends the command and knows what became of it.

use crate::{
    desk::Desk,
    errors::foreign,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet, said,
    },
    strings::{
        form::Words,
        removing::{self as text, Gone, Password},
    },
    tabs,
    theme::{self, tokens::Palette},
};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FontWeight, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Window,
    component::{ActiveTheme, v_flex},
    div,
    prelude::FluentBuilder,
    px,
};
use tandem_core::{
    Environment, Event, PasswordState, RunState, SourceConfig, SourceId, StoreError, Workspace,
};

/// As wide as the longest of the names.
const NAMES: f32 = 122.;

pub(crate) struct Remove {
    desk: Entity<Desk>,
    source: SourceId,
    /// Somebody has tried.
    failed: Option<Failed>,
    focus: Focus,
    _events: Subscription,
}

/// It did not work.
#[derive(Clone, Copy)]
pub(crate) struct Failed {
    pub why: StoreError,
    pub password: Gone,
    /// Agents saw it before, and do not any more.
    pub is_closed: bool,
}

pub(crate) enum RemoveEvent {
    Keep,
    Remove {
        leave_password: bool,
        /// Where its password was until now.
        password: Password,
    },
}

impl EventEmitter<RemoveEvent> for Remove {}

/// What can be said of a source, also if this version does not understand it.
struct About {
    name: String,
    environment: Option<Environment>,
    role: Option<String>,
    password: Password,
}

impl About {
    fn of(source: SourceId, workspace: &Workspace) -> Option<Self> {
        if let Some(one) = workspace.source(source) {
            let role = match &one.config {
                SourceConfig::Postgres(config) => Some(foreign::name(&config.role)),
                SourceConfig::BigQuery(_) => None,
            };
            return Some(Self {
                name: foreign::name(&one.name),
                environment: Some(one.environment),
                role,
                password: match one.password {
                    _ if workspace.has_left_password(source) => Password::InKeychain,
                    PasswordState::InKeychain | PasswordState::Saving => Password::InKeychain,
                    PasswordState::OnlyThisSession | PasswordState::OnlyThisSessionByChoice => {
                        Password::OnlyThisSession
                    }
                    PasswordState::NotGiven | PasswordState::NotNeeded => Password::None,
                },
            });
        }
        let mut others = workspace.unreadable_sources().iter();
        let one = others.find(|one| one.id == source)?;
        Some(Self {
            name: foreign::name(&one.name),
            environment: one.environment,
            role: None,
            password: Password::Unknown,
        })
    }

    fn can_be_in_keychain(&self) -> bool {
        matches!(self.password, Password::InKeychain | Password::Unknown)
    }
}

impl Remove {
    pub fn new(
        desk: Entity<Desk>,
        source: SourceId,
        failed: Option<Failed>,
        cx: &mut Context<Self>,
    ) -> Self {
        // What uses the source can change while somebody thinks.
        let events = cx.subscribe(&desk, |_, _, event, cx| {
            if !matches!(event, Event::TabEdited { .. }) {
                cx.notify();
            }
        });
        Self {
            desk,
            source,
            failed,
            focus: Focus::new(cx),
            _events: events,
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus.clone()
    }

    fn why(&self) -> Option<StoreError> {
        self.failed.map(|failed| failed.why)
    }

    fn facts(&self, about: &About, cx: &App) -> Vec<text::Fact> {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        match self.why() {
            None => uses(self.source, workspace)
                .into_iter()
                .chain([text::password(about.password)])
                .collect(),
            Some(StoreError::KeychainRefused) if about.can_be_in_keychain() => {
                vec![
                    text::if_removed_all_the_same(about.role.as_deref()),
                    text::by_hand(),
                    (text::ACCOUNT.into(), desk.account(self.source)),
                ]
            }
            Some(_) => Vec::new(),
        }
        .into_iter()
        .chain(
            self.failed
                .is_some_and(|failed| failed.is_closed)
                .then(text::closed),
        )
        .collect()
    }

    fn answer(
        &self,
        id: &'static str,
        label: &'static str,
        leave_password: bool,
        about: &About,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let password = about.password;
        // Not blue, because it destroys something.
        parts::big_button(id, label)
            .outline()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(RemoveEvent::Remove {
                    leave_password,
                    password,
                });
            }))
    }
}

/// What is open on this source, and what runs there.
fn uses(source: SourceId, workspace: &Workspace) -> Vec<text::Fact> {
    let open = workspace.tabs().iter().filter(|tab| tab.source == source);
    let open = open.count();
    let runs = workspace.tabs().iter().filter(|tab| {
        let run = tab.run.and_then(|run| workspace.run(run));
        run.is_some_and(|run| {
            let runs = matches!(
                run.state,
                RunState::Queued | RunState::Running | RunState::Streaming
            );
            runs && run.source == source
        })
    });
    let runs: Vec<_> = runs
        .filter_map(|tab| tabs::name(tab.id, workspace))
        .collect();
    let open = (open > 0).then(|| text::open_tabs(open));
    let runs = (!runs.is_empty()).then(|| text::running(&runs));
    open.into_iter().chain(runs).collect()
}

impl Render for Remove {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let Some(about) = About::of(self.source, workspace) else {
            // This goes in the same moment.
            return div().into_any_element();
        };
        let facts = self.facts(&about, cx);
        let can_be_left = about.can_be_in_keychain();
        let (title, trouble) = match self.failed {
            None => (text::question(&about.name), None),
            Some(failed) => (
                text::not_removed(&about.name),
                Some(match failed.why {
                    StoreError::KeychainRefused => text::keychain_refused(can_be_left),
                    why => text::disk_refused(why == StoreError::DiskFull, failed.password),
                }),
            ),
        };
        let is_unusable = about.password == Password::Unknown;
        let more = (is_unusable && self.failed.is_none()).then_some(text::ALSO_ELSEWHERE);
        let says = trouble
            .iter()
            .map(|(what, then)| format!("{what}. {then}"))
            .chain(more.map(str::to_owned))
            .chain(facts.iter().map(|(what, then)| format!("{what}: {then}.")));
        let says = says.collect::<Vec<_>>().join(" ");

        let this = cx.weak_entity();
        let keep = move |_: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |_, cx| cx.emit(RemoveEvent::Keep));
        };
        let question = Question::new(
            "remove-question",
            title,
            says,
            self.focus.clone(),
            keep.clone(),
        )
        .environment(about.environment)
        .children(trouble.map(|words| warning("remove-trouble", &words, palette)))
        .children(more.map(|more| quiet("remove-more", more, palette)))
        .children((!facts.is_empty()).then(|| draw_facts(facts, palette, cx)));
        let question = match self.why() {
            None => question.answer(self.answer("remove-do-it", text::DO_IT, false, &about, cx)),
            Some(StoreError::KeychainRefused) => {
                let all_the_same = match can_be_left {
                    true => text::LEAVE_PASSWORD,
                    false => text::DO_IT,
                };
                question
                    .answer(self.answer("remove-again", text::TRY_AGAIN, false, &about, cx))
                    .answer(self.answer("remove-all-the-same", all_the_same, true, &about, cx))
            }
            Some(_) => {
                question.answer(self.answer("remove-again", text::TRY_AGAIN, false, &about, cx))
            }
        };
        let label = match self.failed {
            None => text::DO_NOT,
            Some(_) => text::KEEP,
        };
        question
            .answer(
                safe("remove-keep", label, move |_, window, cx| keep(window, cx))
                    .track_focus(&self.focus.first),
            )
            .into_any_element()
    }
}

/// What is so stands out, on the ground of a warning.
fn warning(id: &'static str, (what, then): &Words, palette: &Palette) -> impl IntoElement + use<> {
    said(id, Role::Label, format!("{what}. {then}"))
        .flex()
        .gap(px(8.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(4.))
        .bg(palette.warning_tint)
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.warning)
                .child(what.clone()),
        )
        .child(div().flex_1().min_w_0().child(then.clone()))
}

/// Two columns. A screen reader reads each line as one.
fn draw_facts(facts: Vec<text::Fact>, palette: &Palette, cx: &App) -> impl IntoElement + use<> {
    let mono = cx.theme().mono_font_family.clone();
    let lines = facts.into_iter().enumerate().map(|(at, (what, then))| {
        let is_mono = what == text::ACCOUNT;
        said(
            ("remove-fact", at),
            Role::Label,
            SharedString::from(format!("{what}: {then}")),
        )
        .flex()
        .gap(px(16.))
        .child(
            div()
                .flex_none()
                .w(px(NAMES))
                .text_color(palette.text_3)
                .child(what),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .when(is_mono, |then| then.font_family(mono.clone()))
                .child(then),
        )
    });
    v_flex().gap(px(5.)).children(lines)
}
