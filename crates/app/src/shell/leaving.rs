//! Somebody wants to quit, and something of theirs would be lost: first the forms of sources, which nothing saves by
//! itself, then text that the disk does not have. Each is a question of its own. Nothing is given up before the last one
//! is answered, and the safe answer to any of them ends the quitting.

use super::{
    Shell,
    storage::{Outcome, Storage},
};
use crate::{
    desk::Desk,
    parts::{
        self,
        question::{Focus, Question, safe},
        quiet,
    },
    sources::Unsaved,
    strings::{form::KEEP_EDITING, storage as text},
    tabs::{self, Tabs},
    theme::tokens::Palette,
};
use gpui_kit::{
    App, Entity, FocusHandle, Styled, WeakEntity, Window, base::actions::Cancel,
    component::button::ButtonVariants,
};

/// What the kit calls every menu.
const MENU: &str = "PopupMenu";

pub struct Leaving {
    desk: Entity<Desk>,
    storage: Entity<Storage>,
    tabs: Entity<Tabs>,
    focus: Focus,
    /// With something in them that is not saved.
    forms: Vec<Unsaved>,
    /// Somebody has said that they may go.
    forms_may_go: bool,
    /// The question that stands there now. `None` while nobody was asked.
    asks: Option<About>,
    /// Who had the focus before. With a form it is the form that knows.
    before: Option<FocusHandle>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Forms,
    Text,
}

/// What is to be done about somebody who wants to quit.
pub enum Next {
    /// The disk usually answers before anybody could read a question.
    Wait,
    Ask,
    /// Nothing is lost, or only what may be.
    Go,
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
        if forms.is_empty() && desk.read(cx).unsaved_tabs().is_empty() {
            return None;
        }
        let leaving = Self {
            desk: desk.clone(),
            storage: storage.clone(),
            tabs: tabs.clone(),
            focus: Focus::new(cx),
            forms,
            forms_may_go: false,
            asks: None,
            before: None,
        };
        leaving.save(window, cx);
        Some(leaving)
    }

    fn save(&self, window: &mut Window, cx: &mut App) {
        if !self.desk.read(cx).unsaved_tabs().is_empty() {
            self.storage
                .update(cx, |storage, cx| storage.save_now(false, window, cx));
        }
    }

    pub fn let_forms_go(&mut self, window: &mut Window, cx: &mut App) {
        self.forms_may_go = true;
        // While the human was reading, an agent can have written something.
        self.save(window, cx);
    }

    pub fn next(&self, cx: &App) -> Next {
        if !self.forms.is_empty() && !self.forms_may_go {
            return Next::Ask;
        }
        let storage = self.storage.read(cx);
        if !storage.is_trying() && self.desk.read(cx).unsaved_tabs().is_empty() {
            return Next::Go;
        }
        match storage.outcome() {
            Outcome::Trying => Next::Wait,
            Outcome::Saved => Next::Go,
            Outcome::Slow | Outcome::Failed(..) => Next::Ask,
        }
    }

    pub fn asks(&self) -> bool {
        self.asks.is_some()
    }

    /// Puts the question there that is next, and the focus into it.
    pub fn ask(&mut self, window: &mut Window, cx: &mut App) {
        let about = match self.forms.is_empty() || self.forms_may_go {
            true => About::Text,
            false => About::Forms,
        };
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
                About::Text => self.before = window.focused(cx),
            }
            // Quitting works from the menu too, while the window is behind another one or minimised.
            if !window.is_window_active() {
                cx.activate(true);
                window.activate_window();
            }
        }
        self.take_focus(window, cx);
    }

    /// Nobody gets to what lies below.
    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.first.focus(window, cx);
    }

    /// Everything is as it was before. Only a form that was asked about stays in front.
    pub fn give_back(self, window: &mut Window, cx: &mut App) {
        match self.before {
            Some(before) => before.focus(window, cx),
            None if self.asks() => self
                .tabs
                .update(cx, |tabs, cx| tabs.take_focus_again(window, cx)),
            None => {}
        }
    }

    pub fn draw(&self, shell: &WeakEntity<Shell>, palette: &Palette, cx: &App) -> Option<Question> {
        match self.asks? {
            About::Forms => Some(self.about_forms(shell, palette)),
            About::Text => self.about_text(shell, palette, cx),
        }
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

    fn about_text(
        &self,
        shell: &WeakEntity<Shell>,
        palette: &Palette,
        cx: &App,
    ) -> Option<Question> {
        let desk = self.desk.read(cx);
        let unsaved = desk.unsaved_tabs();
        // What somebody sees before them comes first, if it is among them.
        let workspace = desk.workspace();
        let layout = workspace.layout();
        let on_top = layout.on_top(layout.focused);
        let first = unsaved.iter().find(|tab| Some(tab.id) == on_top);
        let first = first.or(unsaved.first())?;
        let (name, more) = (tabs::in_words(first, workspace), unsaved.len() - 1);

        let storage = self.storage.read(cx);
        let (title, why) = match storage.outcome() {
            Outcome::Failed(why, tried) => {
                (text::not_saved(&name, more, tried), text::why_only(why))
            }
            _ => (text::saving(&name, more), text::DISK_IS_SLOW),
        };
        let why = format!("{why} {}", text::WHAT_IS_LOST);
        let label = match storage.is_slow() {
            true => text::TRYING,
            false => text::TRY_AGAIN,
        };
        let again = self.storage.clone();
        let question = self
            .question(title, format!("{why} {}", text::GOES_BY_ITSELF), shell)
            .child(quiet("quit-why", why, palette).text_color(palette.text))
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
