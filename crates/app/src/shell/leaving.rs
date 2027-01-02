//! Somebody wants to quit, and something of theirs would be lost: first the forms of sources, which nothing saves by
//! itself, then texts, sources and decisions about agents that the disk does not have. Each is a question of its own.
//! Nothing is given up before the last one is answered, and the safe answer to any of them ends the quitting.
//!
//! A source that is being removed is there again after the next start, until its removal has ended. So it is waited for
//! and named like all of these.
//!
//! The window goes only if the disk has everything at that moment. That a save worked says nothing about what was typed
//! after it began.

use super::{Shell, agents, storage::Storage};
use crate::{
    desk::Desk,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet, said,
    },
    sources::Unsaved,
    strings::{form::KEEP_EDITING, storage as text},
    tabs::{self, Tabs},
    theme::tokens::Palette,
};
use gpui_kit::{
    App, Entity, FocusHandle, FontWeight, ParentElement, Role, Styled, Task, WeakEntity, Window,
    base::actions::Cancel, component::button::ButtonVariants, div,
};
use std::{
    collections::BTreeSet,
    sync::Arc,
    time::{Duration, Instant},
};
use tandem_core::{Removal, SourceId, Tab};

/// What the kit calls every menu.
const MENU: &str = "PopupMenu";
/// The disk usually answers sooner, and longer than that nobody waits for a question.
const PATIENCE: Duration = Duration::from_millis(300);
/// While the question stands, this long after each try that did not help.
const AGAIN: Duration = Duration::from_secs(5);
/// So many decisions about agents are said in full.†
const IN_FULL: usize = 4;

pub struct Leaving {
    desk: Entity<Desk>,
    storage: Entity<Storage>,
    tabs: Entity<Tabs>,
    focus: Focus,
    /// With something in them that is not saved.
    forms: Vec<Unsaved>,
    /// Somebody has said that they may go.
    forms_may_go: bool,
    /// The disk was asked since somebody wanted to quit. An older try may not know the newest letters.
    has_tried: bool,
    /// When patience with the disk ends.
    until: Instant,
    _clock: Task<()>,
    /// Those that were being removed since somebody wanted to quit. One that stays after all is no reason to go: who sees
    /// the window go believes that the source did too.
    removed: BTreeSet<SourceId>,
    /// The same for the keychain, which can be asking the human, from the moment in which nothing else was missing.
    keychain: Option<(Instant, Task<()>)>,
    again: Option<Task<()>>,
    /// The question that stands there now. `None` while nobody was asked.
    asks: Option<About>,
    /// Who had the focus before. With a form it is the form that knows.
    before: Option<FocusHandle>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Forms,
    /// What the disk does not have.
    Disk,
    /// Sources that are not removed, and nothing else.
    Removal,
}

/// What is to be done about somebody who wants to quit.
pub enum Next {
    /// The disk usually answers before anybody could read a question.
    Wait,
    Save,
    /// Only a password is still on its way.
    WaitForKeychain,
    Ask,
    /// Nothing is lost, or only what may be.
    Go,
}

fn is_all_saved(desk: &Desk) -> bool {
    desk.unsaved_tabs().is_empty() && desk.unsaved_sources().is_empty() && is_all_decided(desk)
}

/// What was decided about agents is on the disk.
fn is_all_decided(desk: &Desk) -> bool {
    let workspace = desk.workspace();
    workspace.comes_back().is_empty() && workspace.is_forgotten().is_empty()
}

/// When it ends, whoever watches the storage looks again.
fn patience(storage: &Entity<Storage>, cx: &mut App) -> (Instant, Task<()>) {
    let until = cx.background_executor().now() + PATIENCE;
    let timer = cx.background_executor().timer(PATIENCE);
    let storage = storage.downgrade();
    let clock = cx.spawn(async move |cx| {
        timer.await;
        let _ = storage.update(cx, |_, cx| cx.notify());
    });
    (until, clock)
}

impl Leaving {
    /// Tries to save at once. `None` if nothing would be lost, and so there is nothing to ask.
    pub fn of(
        desk: &Entity<Desk>,
        storage: &Entity<Storage>,
        tabs: &Entity<Tabs>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        let forms = tabs.read(cx).unsaved_forms(cx);
        let on_disk = desk.read(cx);
        let is_over = !on_disk.is_storing_passwords() && on_disk.sources_that_go().is_empty();
        if forms.is_empty() && is_all_saved(on_disk) && is_over {
            return None;
        }
        let (until, clock) = patience(storage, cx);
        let mut leaving = Self {
            desk: desk.clone(),
            storage: storage.clone(),
            tabs: tabs.clone(),
            focus: Focus::new(cx),
            forms,
            forms_may_go: false,
            has_tried: false,
            until,
            _clock: clock,
            removed: BTreeSet::new(),
            keychain: None,
            again: None,
            asks: None,
            before: None,
        };
        leaving.save(window, cx);
        Some(leaving)
    }

    /// As soon as that is possible: a try that hangs has to end first.
    pub fn save(&mut self, window: &mut Window, cx: &mut App) {
        self.has_tried = !self.storage.read(cx).is_trying();
        if self.has_tried && !is_all_saved(self.desk.read(cx)) {
            self.storage
                .update(cx, |storage, cx| storage.save_now(false, window, cx));
        }
    }

    pub fn let_forms_go(&mut self, window: &mut Window, cx: &mut App) {
        self.forms_may_go = true;
        (self.until, self._clock) = patience(&self.storage, cx);
        // While the human was reading, an agent can have written something.
        self.save(window, cx);
    }

    /// When it has the password, the disk still has to hear of that. Without, the next start would ask for it again.
    pub fn wait_for_keychain(&mut self, cx: &mut App) {
        self.keychain = Some(patience(&self.storage, cx));
    }

    pub fn next(&mut self, cx: &App) -> Next {
        let desk = self.desk.read(cx);
        let going = desk.sources_that_go();
        self.removed.extend(&going);
        if !self.forms.is_empty() && !self.forms_may_go {
            return Next::Ask;
        }
        let now = cx.background_executor().now();
        if is_all_saved(desk) {
            if self.stays_after_all(desk).next().is_some() {
                return Next::Ask;
            }
            if !going.is_empty() {
                return match now >= self.until {
                    true => Next::Ask,
                    false => Next::Wait,
                };
            }
            return match &self.keychain {
                _ if !desk.is_storing_passwords() => Next::Go,
                None => Next::WaitForKeychain,
                Some((until, _)) if now < *until => Next::Wait,
                Some(_) => Next::Go,
            };
        }
        let storage = self.storage.read(cx);
        if storage.is_trying() {
            return match now >= self.until || storage.is_slow() {
                true => Next::Ask,
                false => Next::Wait,
            };
        }
        // It worked, and an agent has gone on writing.
        let is_behind = || {
            let works = storage.trouble_with_tabs().is_none()
                && storage.trouble_with_agents().is_none()
                && !storage.do_sources_hang();
            let is_behind = !desk.unsaved_tabs().is_empty() || desk.is_saving_sources();
            works && (is_behind || !is_all_decided(desk))
        };
        match !self.has_tried || is_behind() {
            true => Next::Save,
            false => Next::Ask,
        }
    }

    /// Their removal has failed since somebody wanted to quit.
    fn stays_after_all<'a>(&'a self, desk: &'a Desk) -> impl Iterator<Item = SourceId> + 'a {
        let removed = self.removed.iter().copied();
        removed.filter(|source| {
            let removal = desk.workspace().removal(*source);
            matches!(removal, Some(Removal::Failed(_)))
        })
    }

    pub fn asks(&self) -> bool {
        self.asks.is_some()
    }

    /// Puts the question there that is next, and the focus into it.
    pub fn ask(&mut self, window: &mut Window, cx: &mut App) {
        let about = match self.forms.is_empty() || self.forms_may_go {
            true if is_all_saved(self.desk.read(cx)) => About::Removal,
            true => About::Disk,
            false => About::Forms,
        };
        if about == About::Disk {
            self.try_later(window, cx);
        }
        let asked = self.asks.replace(about);
        if asked == Some(about) {
            return;
        }
        if asked.is_none() {
            // A menu would lie above the question. Closed in its own way, it gives the focus back.
            let in_menu = window.context_stack();
            let in_menu = in_menu.iter().any(|context| context.contains(MENU));
            if let Some(menu) = window.focused(cx).filter(|_| in_menu) {
                menu.dispatch_action(&Cancel, window, cx);
            }
            match about {
                About::Forms => self
                    .tabs
                    .update(cx, |tabs, cx| tabs.show_unsaved_form(window, cx)),
                About::Disk | About::Removal => self.before = window.focused(cx),
            }
            // Quitting works from the menu too, while the window is behind another one or minimised.
            if !window.is_window_active() {
                cx.activate(true);
                window.activate_window();
            }
        }
        self.take_focus(window, cx);
    }

    /// Or it would not be true that the window goes as soon as everything is saved.
    fn try_later(&mut self, window: &mut Window, cx: &mut App) {
        if self.storage.read(cx).is_trying() {
            self.again = None;
            return;
        }
        let storage = self.storage.downgrade();
        self.again.get_or_insert_with(|| {
            window.spawn(cx, async move |cx| {
                cx.background_executor().timer(AGAIN).await;
                let _ = storage.update_in(cx, |storage, window, cx| {
                    storage.save_now(false, window, cx);
                });
            })
        });
    }

    /// Nobody gets to what lies below.
    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.first.focus(window, cx);
    }

    /// Everything is as it was before. Only a form that was asked about stays in front.
    pub fn give_back(self, window: &mut Window, cx: &mut App) {
        match self.before {
            Some(before) if before.is_rendered(window) => before.focus(window, cx),
            // It has gone while the question lay over it.
            Some(_) => self.tabs.update(cx, |tabs, cx| tabs.rest(window, cx)),
            None if self.asks() => self
                .tabs
                .update(cx, |tabs, cx| tabs.take_focus_again(window, cx)),
            None => {}
        }
    }

    pub fn draw(&self, shell: &WeakEntity<Shell>, palette: &Palette, cx: &App) -> Option<Question> {
        match self.asks? {
            About::Forms => Some(self.about_forms(shell, palette)),
            About::Disk => self.about_disk(shell, palette, cx),
            About::Removal => self.about_removal(shell, palette, cx),
        }
    }

    /// The sources that are not removed, in quotes. First those of which nobody waits for anything any more.
    fn not_removed(&self, desk: &Desk) -> (Vec<String>, Vec<String>) {
        let workspace = desk.workspace();
        let name = |source| tabs::source_in_words(source, workspace);
        let stay = self.stays_after_all(desk).filter_map(name).collect();
        let going = desk.sources_that_go().into_iter().filter_map(name);
        (stay, going.collect())
    }

    /// There is no second try before this one has ended.
    fn about_removal(
        &self,
        shell: &WeakEntity<Shell>,
        palette: &Palette,
        cx: &App,
    ) -> Option<Question> {
        let (stay, going) = self.not_removed(self.desk.read(cx));
        let more = (stay.len() + going.len()).checked_sub(1)?;
        let (title, why, then) = match stay.first() {
            Some(name) => (
                text::stays_after_all(name, more),
                text::STAYS_AFTER_ALL,
                None,
            ),
            None => (
                text::not_removed_yet(going.first()?, more),
                text::NOT_REMOVED_YET,
                Some(text::GOES_WHEN_REMOVED),
            ),
        };
        let says = [Some(why), then].into_iter().flatten();
        let says = says.collect::<Vec<_>>().join(" ");
        let question = self
            .question(title, says, shell)
            .child(quiet("quit-why", why, palette).text_color(palette.text))
            .children(then.map(|then| quiet("quit-then", then, palette)))
            .answer(
                parts::big_button("quit-all-the-same", text::QUIT_ALL_THE_SAME)
                    .outline()
                    .on_click(|_, window, _| window.remove_window()),
            )
            .answer(self.stays(text::STAY, shell));
        Some(question)
    }

    /// Nothing saves a form by itself, so here is nothing to wait for.
    fn about_forms(&self, shell: &WeakEntity<Shell>, palette: &Palette) -> Question {
        let (title, what) = match &*self.forms {
            [form] => text::form_not_saved(&form.name, form.is_new),
            forms => {
                let names: Vec<_> = forms.iter().map(|form| &*form.name).collect();
                text::forms_not_saved(&names)
            }
        };
        let go = shell.clone();
        self.question(title, what.clone(), shell)
            .child(quiet("quit-why", what, palette).text_color(palette.text))
            .answer(
                // Not blue, because it destroys something.
                parts::big_button("quit-all-the-same", text::QUIT_WITHOUT_SAVING)
                    .outline()
                    .on_click(move |_, window, cx| {
                        let _ = go.update(cx, |shell, cx| shell.let_forms_go(window, cx));
                    }),
            )
            .answer(self.stays(KEEP_EDITING, shell))
    }

    fn about_disk(
        &self,
        shell: &WeakEntity<Shell>,
        palette: &Palette,
        cx: &App,
    ) -> Option<Question> {
        let desk = self.desk.read(cx);
        let (tabs, sources) = (desk.unsaved_tabs(), desk.unsaved_sources());
        let workspace = desk.workspace();
        let decided = agents::not_saved(workspace);
        let typed = tabs.len() + sources.len();
        let seen = self.tabs.read(cx).seen(cx);
        let on_top = tabs.iter().find(|tab| Some(tab.id) == seen);
        let source = || tabs::source_in_words(*sources.first()?, workspace);
        let tab = |tab: &Arc<Tab>| tabs::in_words(tab, workspace);
        // What somebody sees before them comes first, if it is among them. Then a source, because it is more work.
        let typed_first = on_top.map(tab).or_else(source);
        let typed_first = typed_first.or_else(|| tabs.first().map(tab));
        // Before all of it what would open something to agents again, because that is not only work.
        let decision = decided.first().map(|decision| decision.about.clone());
        let opens = decided.first().is_some_and(|decision| decision.opens);
        let is_about_agents = opens || typed_first.is_none();
        let name = match is_about_agents {
            true => decision?,
            false => typed_first.clone()?,
        };
        let (stay, going) = self.not_removed(desk);
        let stay = stay.iter().map(|name| text::stays(name));
        let removals = stay.chain(going.iter().map(|name| text::goes(name)));
        let removals: Vec<_> = removals.collect();
        let more = (typed + decided.len() + removals.len()).saturating_sub(1);
        let lost = typed_first.map(|first| match is_about_agents {
            true => text::is_lost_too(&first, typed - 1),
            false => text::WHAT_IS_LOST.to_owned(),
        });

        let storage = self.storage.read(cx);
        // What is known stays there during the next try.
        let refused = sources.iter().any(|one| !workspace.is_saved(*one));
        let refused = refused.then_some(text::SOURCE_REFUSED);
        let hangs = storage.do_sources_hang().then_some(text::DISK_IS_SLOW);
        // For what the title is about. What is not known of it is not said of it.
        let why = match is_about_agents {
            true => storage.trouble_with_agents(),
            false => storage.trouble_with_tabs(),
        };
        let why = why.map(text::why_only);
        let why = why.or(refused.filter(|_| !is_about_agents)).or(hangs);
        let (title, why) = match why {
            Some(why) => {
                let still = storage.is_still_not_saved();
                (text::not_saved(&name, more, still), why)
            }
            None => (text::saving(&name, more), text::DISK_IS_SLOW),
        };
        let why = [Some(why.to_owned()), lost];
        let why = why.into_iter().flatten().collect::<Vec<_>>().join(" ");
        let left = decided.len().saturating_sub(IN_FULL);
        let left = (left > 0).then(|| text::more_decisions(left));
        let decided = decided.iter().take(IN_FULL).map(|decision| &decision.says);
        let decided = || decided.clone().chain(&removals);
        let says = [why.clone()]
            .into_iter()
            .chain(decided().map(|(what, then)| format!("{what}. {then}")))
            .chain(left.clone())
            .chain([text::GOES_BY_ITSELF.to_owned()]);
        let says = says.collect::<Vec<_>>().join(" ");
        let rows = decided().enumerate().map(|(at, (what, then))| {
            said(("quit-decided", at), Role::Label, format!("{what}. {then}"))
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(what.clone()))
                .child(div().text_color(palette.text_2).child(then.clone()))
        });
        let label = match storage.is_slow() {
            true => text::TRYING,
            false => text::TRY_AGAIN,
        };
        let again = self.storage.clone();
        let question = self
            .question(title, says, shell)
            .child(quiet("quit-why", why, palette).text_color(palette.text))
            .children(rows)
            .children(left.map(|left| quiet("quit-more", left, palette)))
            .child(quiet("quit-then", text::GOES_BY_ITSELF, palette))
            .answer(
                parts::big_button("quit-try-again", label)
                    .primary()
                    .on_click(move |_, window, cx| {
                        again.update(cx, |storage, cx| storage.try_again(window, cx));
                    }),
            )
            .answer(
                parts::big_button("quit-all-the-same", text::QUIT_WITHOUT_SAVING)
                    .outline()
                    // It is the last one, and the app ends with it.
                    .on_click(|_, window, _| window.remove_window()),
            )
            .answer(self.stays(text::STAY, shell));
        Some(question)
    }

    fn question(&self, title: String, says: String, shell: &WeakEntity<Shell>) -> Question {
        let shell = shell.clone();
        let stay = move |window: &mut Window, cx: &mut App| {
            let _ = shell.update(cx, |shell, cx| shell.stay(window, cx));
        };
        Question::new("quit-question", title, says, self.focus.clone(), stay).over_the_window()
    }

    /// The safe answer.
    fn stays(&self, label: &'static str, shell: &WeakEntity<Shell>) -> impl gpui_kit::IntoElement {
        let shell = shell.clone();
        safe("quit-stay", label, move |_, window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.stay(window, cx));
        })
        .track_focus(&self.focus.first)
    }
}
