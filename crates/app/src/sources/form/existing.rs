//! A source that is there already: what is different from it, and what becomes of its password.
//!
//! The password itself never comes here. The form only knows whether there is one, and for which login it is.

use super::{Field, SourceForm, names_production};
use crate::strings::form as text;
use gpui_kit::{App, Context, FocusHandle, Window};
use std::sync::Arc;
use tandem_core::{
    Command, Environment, PasswordChange, PasswordState, PostgresConfig, SessionState, Source,
    SourceConfig, TabId, TlsMode,
};

/// Whom the password of the source is for, if that is somebody else than what stands in the form.
pub(super) struct OtherLogin {
    /// Such as `linh_ro on db.example.com:5432`.
    pub was: String,
    /// The server is the same.
    pub only_role: bool,
}

/// The source that the form was filled from, as far as it says what the environment is.
pub(super) struct Before {
    environment: Environment,
    /// Its name says "prod", and whoever chose the environment knew that.
    label: bool,
    host: bool,
    /// The form does not show which instance of Google it is, and a copy still belongs to that.
    pub config: PostgresConfig,
}

impl Before {
    /// What it was, or production if the label or the host says so now and did not before. Nothing leaves production by
    /// itself.
    pub fn or_production(
        &self,
        label: bool,
        host: bool,
    ) -> (Option<Environment>, Option<&'static str>) {
        let was = self.environment;
        let because = match was {
            Environment::Production => None,
            _ if label && !self.label => Some(text::BY_LABEL),
            _ if host && !self.host => Some(text::BY_HOST),
            _ => None,
        };
        (
            Some(because.map_or(was, |_| Environment::Production)),
            because,
        )
    }
}

/// What there is to know after the changes were saved.
pub(super) struct Aftermath {
    /// Of the password that the keychain did not let go of.
    pub left: Option<String>,
    /// The source has no password any more, and had one before.
    pub forgotten: bool,
    /// The tabs that are still connected as the source was.
    pub old: Vec<TabId>,
}

/// This form is for PostgreSQL. Nothing else gets into it.
pub(super) fn postgres(config: &SourceConfig) -> Option<&PostgresConfig> {
    match config {
        SourceConfig::Postgres(config) => Some(config),
        SourceConfig::BigQuery(_) => None,
    }
}

impl SourceForm {
    /// Fills the form with this source, to change it.
    pub fn edit(&mut self, source: &Source, window: &mut Window, cx: &mut Context<Self>) {
        self.source = Some(source.id);
        self.fill_from(source, window, cx);
    }

    /// Fills the form for a new source that is like this one. Its password is left out.
    pub fn copy(&mut self, source: &Source, window: &mut Window, cx: &mut Context<Self>) {
        self.fill_from(source, window, cx);
        self.is_copy = true;
        self.own.remove(&Field::Label);
        self.propose_label(Some(&text::copy_of(source.name.trim())), window, cx);
        self.own.insert(Field::Label);
        let label = self.inputs[&Field::Label].clone();
        label.update(cx, |label, cx| label.select_all(window, cx));
        self.is_at_first(cx);
    }

    fn fill_from(&mut self, source: &Source, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = postgres(&source.config) else {
            return;
        };
        for (field, value) in [
            (Field::Label, source.name.trim()),
            (Field::Host, &config.host),
            (Field::Port, &config.port.to_string()),
            (Field::Database, &config.database),
            (Field::Schema, config.schema.as_deref().unwrap_or_default()),
            (Field::Role, &config.role),
        ] {
            self.set(field, value, window, cx);
        }
        self.is_all_chosen(source.environment, config, cx);
        self.set_group(source.group.clone(), window, cx);
    }

    /// From now on nothing in here follows something else, such as the label the host. Two things do. TLS, if it is what
    /// Tandem proposes: who goes from this computer to another host with it would send everything in the open. And the
    /// environment, if the source turns into one of production.
    pub(super) fn is_all_chosen(
        &mut self,
        environment: Environment,
        config: &PostgresConfig,
        cx: &App,
    ) {
        self.environment = None;
        self.before = Some(Before {
            environment,
            label: names_production(&self.value(Field::Label, cx)),
            host: names_production(&config.host),
            config: config.clone(),
        });
        self.authority = config.authority.clone();
        let proposed = TlsMode::at_first(&config.host) == config.tls && self.authority.is_none();
        self.tls = (!proposed).then_some(config.tls);
        self.own = [
            Field::Label,
            Field::Host,
            Field::Port,
            Field::Database,
            Field::Schema,
            Field::Role,
        ]
        .into();
        if !proposed {
            self.own.insert(Field::Tls);
        }
    }

    /// The source as it is now. `None` for one that is still to be added.
    pub(super) fn old<'a>(&self, cx: &'a App) -> Option<&'a Arc<Source>> {
        self.desk.read(cx).workspace().source(self.source?)
    }

    /// Whether there is something to save.
    pub fn is_changed(&self, cx: &App) -> bool {
        let Some(old) = self.old(cx) else {
            return true;
        };
        // An address that nobody has read yet fills the fields when Save is pressed.
        let address =
            self.own.contains(&Field::Address) && !self.value(Field::Address, cx).is_empty();
        address
            || self.password(cx).is_some()
            || self.will_forget(cx)
            || self.value(Field::Label, cx) != old.name.trim()
            || self.has_other_group(old.group.as_ref(), cx)
            || self.chosen_environment(cx).0 != Some(old.environment)
            || self.config(cx).map(SourceConfig::Postgres).as_ref() != Some(&old.config)
    }

    /// Also if only the disk refused it the last time.
    pub(super) fn can_save(&self, cx: &App) -> bool {
        self.is_changed(cx) || self.is_not_on_disk(cx)
    }

    pub(super) fn is_not_on_disk(&self, cx: &App) -> bool {
        let workspace = self.desk.read(cx).workspace();
        self.source
            .is_some_and(|source| !workspace.is_saved(source))
    }

    // ------------------------------------------------------------ the password

    /// Who the password of the source is for, if that is not who stands in the form.
    pub(super) fn other_login(&self, cx: &App) -> Option<OtherLogin> {
        let old = self.old(cx)?;
        if !old.password.is_there() {
            return None;
        }
        let was = postgres(&old.config)?;
        let now = PostgresConfig {
            host: self.host(cx),
            // What is no port leads nowhere, and so to another server.
            port: super::port(&self.value(Field::Port, cx)).unwrap_or(0),
            role: self.value(Field::Role, cx),
            ..was.clone()
        };
        let now = was.typed_over(now);
        let is_same = old
            .config
            .is_same_login(&SourceConfig::Postgres(now.clone()));
        (!is_same).then(|| OtherLogin {
            was: text::login(&was.role, &was.host, was.port),
            only_role: (&now.host, now.port) == (&was.host, was.port),
        })
    }

    /// Takes notice of another login. Not while somebody types, because on the way from one host to the next there is
    /// always another one.
    pub(super) fn look_at_login(&mut self, cx: &mut Context<Self>) {
        let needed = [Field::Host, Field::Port, Field::Role];
        // Until they are filled nobody knows where it goes, and it goes nowhere.
        if needed.iter().all(|field| self.wrong(*field, cx).is_none()) {
            self.elsewhere = self.other_login(cx).is_some();
            cx.notify();
        }
    }

    /// The password that the source keeps if it is saved now, as far as the human has been told.
    pub(super) fn kept(&self, cx: &App) -> Option<PasswordState> {
        let state = self.old(cx)?.password;
        let kept = state.is_there() && !self.elsewhere && !self.forgets;
        kept.then_some(state)
    }

    /// Whether the human wants it gone. With another login it goes anyway.
    pub(super) fn will_forget(&self, cx: &App) -> bool {
        let has = |old: &Arc<Source>| old.password.is_there();
        self.forgets && self.old(cx).is_some_and(has)
    }

    pub(super) fn may_forget(&self, cx: &App) -> bool {
        self.kept(cx).is_some() && self.password(cx).is_none()
    }

    pub(super) fn forget(&mut self, forgets: bool, cx: &mut Context<Self>) {
        self.forgets = forgets;
        // The one that is there now has nothing to do with the one that was tested.
        self.changed(cx);
    }

    pub(super) fn password_change(&self, cx: &App) -> PasswordChange {
        match self.password(cx) {
            Some(password) => PasswordChange::New(password),
            None if self.forgets => PasswordChange::Forget,
            None => PasswordChange::Keep,
        }
    }

    /// Whether the keychain refused the password, which is still there until Tandem ends.
    pub(super) fn may_store_again(&self, cx: &App) -> bool {
        self.kept(cx) == Some(PasswordState::OnlyThisSession) && self.password(cx).is_none()
    }

    pub(super) fn store_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(source) = self.source {
            let command = Command::StorePassword { source };
            // Refused only if there is none any more, and then the button is gone too.
            let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        }
        self.keep_focus(window, cx);
        cx.notify();
    }

    // ------------------------------------------------------------ after saving

    /// `None` if there is nothing to say, or if the human has read it.
    pub(super) fn aftermath(&self, cx: &App) -> Option<Aftermath> {
        let source = self.source.filter(|_| !self.was_read)?;
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        // The keychain may have refused after the form in which it was saved had been closed.
        let left = workspace.has_left_password(source);
        let of_source = workspace.tabs().iter();
        let of_source = of_source.filter(|tab| self.was_saved && tab.source == source);
        let old = of_source.filter(|tab| workspace.session(tab.id) == Some(SessionState::Outdated));
        let after = Aftermath {
            left: left.then(|| desk.account(source)),
            forgotten: self.has_forgotten && self.old(cx)?.password == PasswordState::NotGiven,
            old: old.map(|tab| tab.id).collect(),
        };
        let says = after.left.is_some() || after.forgotten || !after.old.is_empty();
        says.then_some(after)
    }

    /// Ends those that are left. One that still runs something ends after it.
    pub(super) fn close_connections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for tab in self.aftermath(cx).into_iter().flat_map(|after| after.old) {
            // Refused only if the tab is closed, and its connection with it.
            let _ = self
                .desk
                .update(cx, |desk, cx| desk.send(Command::EndSession { tab }, cx));
        }
        self.keep_focus(window, cx);
    }

    pub(super) fn hide_aftermath(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.was_read = true;
        self.keep_focus(window, cx);
        cx.notify();
    }

    /// Takes the focus from a button that is not there any more.
    pub(super) fn keep_focus(&self, window: &mut Window, cx: &mut App) {
        let after = self.aftermath(cx);
        let after = after.as_ref();
        let buttons = &self.buttons;
        let there: [(&FocusHandle, bool); 5] = [
            (
                &buttons.account,
                after.is_some_and(|after| after.left.is_some()),
            ),
            (
                &buttons.connections,
                after.is_some_and(|after| !after.old.is_empty()),
            ),
            (&buttons.hide, after.is_some()),
            (&buttons.store, self.may_store_again(cx)),
            (
                &buttons.forget,
                self.may_forget(cx) || self.may_take_back(cx),
            ),
        ];
        let gone = there.into_iter().filter(|(_, there)| !there);
        if gone
            .into_iter()
            .any(|(button, _)| button.is_focused(window))
        {
            self.rest().focus(window, cx);
        }
    }

    /// Whether "Forget the password" was pressed and can still be taken back.
    pub(super) fn may_take_back(&self, cx: &App) -> bool {
        self.will_forget(cx) && !self.elsewhere && self.password(cx).is_none()
    }

    /// Where the focus can always be, and where a key that comes too much does no harm.
    fn rest(&self) -> &FocusHandle {
        match self.was_added {
            true => &self.buttons.open,
            false => &self.buttons.test,
        }
    }
}
