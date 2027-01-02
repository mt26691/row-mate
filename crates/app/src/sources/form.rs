//! The form in which a source is filled in, tested and added, and changed after that. How it looks is in `view`, and
//! what is special about a source that is there already is in `existing`.

mod existing;
mod group;
mod view;

use super::{
    address,
    field::{Field, Problem, Tried, blame},
    found::Found,
    rows::paste_password,
};
use crate::{desk::Desk, groups, strings::form as text};
use existing::{Before, postgres};
use gpui_kit::{
    App, AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    PathPromptOptions, Subscription, Task, Window,
    component::input::{InputEvent, InputState},
};
use group::GroupField;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Duration,
};
use tandem_core::{
    Command, ConnectCause, ConnectError, Environment, Event, GroupName, PasswordChange,
    PasswordState, PostgresConfig, Reply, Secret, SourceConfig, SourceId, TlsMode,
};
use tandem_runtime::{
    AddressError, DatabaseReport, Findings, FoundSource, SourceDraft, SourceReport,
};

/// How long a test may take before it counts as failed. A connector gives up earlier by itself. This is for one that
/// does not, and for a worker that broke, which never answers.
pub const TEST_ENDS_AFTER: Duration = Duration::from_secs(30);
/// The keychain may ask the human whether Tandem may have the password, and a person needs time to read that.
const KEYCHAIN_ASKS_FOR: Duration = Duration::from_secs(60);
/// An address can name a file, and the disk of that file can be away.
pub const READING_ENDS_AFTER: Duration = Duration::from_secs(5);

/// What the tab bar has to do for the form.
pub enum FormEvent {
    /// The source is there, and its name is the name of the tab now.
    Added,
    /// The human wants to work with the source. The form is done if nothing in it is left to save.
    OpenTab(SourceId),
    Close,
}

pub struct SourceForm {
    desk: Entity<Desk>,
    found: Entity<Found>,
    inputs: BTreeMap<Field, Entity<InputState>>,
    /// What the human typed. All others follow the address, and an address that names nothing empties them.
    own: BTreeSet<Field>,
    /// Chosen by the human in this form. Until then it follows host and label.
    environment: Option<Environment>,
    /// What it was filled from, if that is a source.
    before: Option<Before>,
    /// Of a source that is not added yet: what was in the form before the human did anything.
    at_first: Option<Filled>,
    /// Chosen by the human or named by an address. Until then it follows the host.
    tls: Option<TlsMode>,
    authority: Option<PathBuf>,
    /// What is missing or wrong, told when the human left the field or wanted to go on.
    problems: BTreeMap<Field, Problem>,
    address: Address,
    test: Test,
    /// The one that this form changes. `None` until it is added.
    source: Option<SourceId>,
    /// It was added with this form, so the next thing is to use it.
    was_added: bool,
    /// Changes were saved with this form.
    was_saved: bool,
    /// Not added yet, and filled from another source.
    is_copy: bool,
    group: GroupField,
    /// The human has been told that the password is for another login than the one in the form.
    elsewhere: bool,
    /// Saving forgets the password.
    forgets: bool,
    /// The last save forgot a password.
    has_forgotten: bool,
    /// The human has hidden what was told after the last save.
    was_read: bool,
    /// The mouse is down on the form. What is said then would move the button away from under it.
    pressed: bool,
    left: Vec<Field>,
    picking: Option<Task<()>>,
    buttons: Buttons,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<FormEvent> for SourceForm {}

/// Places that the focus is given to when the one that had it disappears, or that show it.
struct Buttons {
    /// Around everything. Like the two below, it has the focus when a button there has gone: the next key can be a second
    /// Enter, and nothing happens on it.
    form: FocusHandle,
    password_row: FocusHandle,
    tls_row: FocusHandle,
    /// Around all environments.
    environment: FocusHandle,
    tls: FocusHandle,
    test: FocusHandle,
    /// The blue one.
    main: FocusHandle,
    /// Opens a tab on the source.
    open: FocusHandle,
    store: FocusHandle,
    forget: FocusHandle,
    account: FocusHandle,
    connections: FocusHandle,
    hide: FocusHandle,
}

enum Address {
    Quiet,
    Reading { _tasks: [Task<()>; 2] },
    Filled { had_a_password: bool },
}

enum Test {
    None,
    Running {
        seconds: u64,
        _tasks: [Task<()>; 2],
    },
    /// After this time.
    Passed(Duration, DatabaseReport),
    /// No field, if it could be anything.
    Failed(Option<Field>, Problem),
}

/// All that the human can have put into the form, apart from the password.
#[derive(PartialEq)]
struct Filled {
    fields: Vec<String>,
    environment: Option<Environment>,
    tls: TlsMode,
    authority: Option<PathBuf>,
    /// `None` if the name cannot be one.
    group: Option<Option<GroupName>>,
}

/// What a test was about, and where the focus was when it began.
struct Asked {
    config: PostgresConfig,
    tried: Tried,
    focus: Option<FocusHandle>,
}

/// Where the text of an address comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Typed,
    /// It is not in the field, and nobody has seen it.
    Pasted,
}

impl SourceForm {
    pub fn new(
        desk: Entity<Desk>,
        found: Entity<Found>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![
            cx.observe(&found, |_, _, cx| cx.notify()),
            cx.subscribe_in(&desk, window, |form, _, event, window, cx| {
                let about = match event {
                    Event::SourceChanged(id) => form.source == Some(*id),
                    // Their connections are counted.
                    Event::TabChanged(_) | Event::TabClosed(_) => form.was_saved,
                    _ => false,
                };
                if about {
                    form.keep_focus(window, cx);
                    form.follow_group(window, cx);
                    cx.notify();
                }
            }),
        ];
        let inputs: BTreeMap<_, _> = Field::TYPED
            .into_iter()
            .map(|field| {
                let input = cx.new(|cx| {
                    let input = InputState::new(window, cx);
                    match field {
                        Field::Address => input.placeholder(text::ADDRESS_LIKE),
                        Field::Port => input.default_value("5432"),
                        Field::Schema => input.placeholder(text::SCHEMA_IF_EMPTY),
                        Field::Password => input.placeholder(text::PASSWORD_IF_EMPTY).masked(true),
                        _ => input,
                    }
                });
                (field, input)
            })
            .collect();
        for (field, input) in &inputs {
            let field = *field;
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                move |form, _, event, window, cx| match event {
                    InputEvent::Change => form.typed(field, window, cx),
                    InputEvent::Blur => form.left(field, window, cx),
                    InputEvent::PressEnter { .. } if field == Field::Address => {
                        form.read_typed(window, cx);
                    }
                    InputEvent::PressEnter { .. } => form.save(window, cx),
                    InputEvent::Focus => {}
                },
            ));
        }
        let group = GroupField::new(&desk, window, cx);
        let mut form = Self {
            desk,
            found,
            inputs,
            own: BTreeSet::new(),
            environment: None,
            before: None,
            at_first: None,
            tls: None,
            authority: None,
            problems: BTreeMap::new(),
            address: Address::Quiet,
            test: Test::None,
            source: None,
            was_added: false,
            was_saved: false,
            is_copy: false,
            group,
            elsewhere: false,
            forgets: false,
            has_forgotten: false,
            was_read: false,
            pressed: false,
            left: Vec::new(),
            picking: None,
            buttons: Buttons {
                form: cx.focus_handle(),
                password_row: cx.focus_handle(),
                tls_row: cx.focus_handle(),
                environment: cx.focus_handle(),
                tls: cx.focus_handle(),
                test: cx.focus_handle(),
                main: cx.focus_handle(),
                open: cx.focus_handle(),
                store: cx.focus_handle(),
                forget: cx.focus_handle(),
                account: cx.focus_handle(),
                connections: cx.focus_handle(),
                hide: cx.focus_handle(),
            },
            _subscriptions: subscriptions,
        };
        form.is_at_first(cx);
        form
    }

    /// The source that this form changes. `None` until it is added.
    pub fn source(&self) -> Option<SourceId> {
        self.source
    }

    /// Fills the form with a source that another program knows.
    pub fn take(&mut self, found: &FoundSource, window: &mut Window, cx: &mut Context<Self>) {
        self.set(Field::Address, "", window, cx);
        self.address = Address::Filled {
            had_a_password: found.draft.password.is_some(),
        };
        self.fill(found.draft.clone(), Some(&found.name), false, window, cx);
        // Files often leave something out, and the human has to add it.
        let needed = [Field::Host, Field::Port, Field::Database, Field::Role];
        let missing = needed
            .into_iter()
            .find(|field| self.wrong(*field, cx).is_some());
        self.focus_on(missing.unwrap_or(Field::Label), window, cx);
    }

    // What is in the fields.

    /// What is in the form now came from Tandem, and nobody would miss it. Call it after you have filled something in.
    fn is_at_first(&mut self, cx: &App) {
        self.at_first = Some(self.filled(cx));
    }

    fn filled(&self, cx: &App) -> Filled {
        let typed = Field::TYPED.into_iter();
        let typed = typed.filter(|field| *field != Field::Password);
        Filled {
            fields: typed.map(|field| self.value(field, cx)).collect(),
            environment: self.chosen_environment(cx).0,
            tls: self.tls_mode(cx),
            authority: self.authority.clone(),
            group: self.chosen_group(cx),
        }
    }

    /// Whether something that the human did is lost if the form goes now.
    pub fn would_lose(&self, cx: &App) -> bool {
        // An address with a password in it is in no field until it is read.
        let reads = matches!(self.address, Address::Reading { .. });
        let differs = match self.source {
            Some(_) => self.is_changed(cx),
            None => self.password(cx).is_some() || self.at_first.as_ref() != Some(&self.filled(cx)),
        };
        reads || differs
    }

    /// As it stands there, without spaces around it, which nobody sees. Not for the password, where they count.
    fn value(&self, field: Field, cx: &App) -> String {
        self.inputs
            .get(&field)
            .map(|input| input.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }

    /// As it was before, if only the letters are larger or smaller: for a server that is the same name.
    fn host(&self, cx: &App) -> String {
        let host = self.value(Field::Host, cx);
        let Some(before) = self.old(cx).and_then(|old| postgres(&old.config)) else {
            return host;
        };
        let is_folder = host.starts_with('/');
        match !is_folder && before.host.eq_ignore_ascii_case(&host) {
            true => before.host.clone(),
            false => host,
        }
    }

    fn password(&self, cx: &App) -> Option<Secret> {
        let password = self.inputs[&Field::Password].read(cx).value();
        (!password.is_empty()).then(|| Secret::new(password.as_str()))
    }

    fn config(&self, cx: &App) -> Option<PostgresConfig> {
        let schema = self.value(Field::Schema, cx);
        let typed = PostgresConfig {
            host: self.host(cx),
            port: port(&self.value(Field::Port, cx))?,
            database: self.value(Field::Database, cx),
            role: self.value(Field::Role, cx),
            schema: (!schema.is_empty()).then_some(schema),
            tls: self.tls_mode(cx),
            authority: self.authority.clone(),
            instance: None,
        };
        let from = match self.old(cx) {
            Some(old) => postgres(&old.config),
            None => self.before.as_ref().map(|before| &before.config),
        };
        Some(match from {
            Some(from) => from.typed_over(typed),
            None => typed,
        })
    }

    fn tls_mode(&self, cx: &App) -> TlsMode {
        self.tls
            .unwrap_or_else(|| TlsMode::at_first(&self.host(cx)))
    }

    /// The environment, and which field says so if nobody has chosen it.
    fn chosen_environment(&self, cx: &App) -> (Option<Environment>, Option<&'static str>) {
        if self.environment.is_some() {
            return (self.environment, None);
        }
        let host = self.value(Field::Host, cx);
        let label = names_production(&self.value(Field::Label, cx));
        if let Some(before) = &self.before {
            return before.or_production(label, names_production(&host));
        }
        if label && self.is_own(Field::Label, cx) {
            (Some(Environment::Production), Some(text::BY_LABEL))
        } else if names_production(&host) {
            (Some(Environment::Production), Some(text::BY_HOST))
        } else if label {
            (Some(Environment::Production), Some(text::BY_LABEL))
        } else if !host.is_empty() && TlsMode::at_first(&host) == TlsMode::Off {
            (Some(Environment::Local), None)
        } else {
            (None, None)
        }
    }

    /// Text that is still being composed is the human's too, and the kit says nothing about it until it is done.
    fn is_own(&self, field: Field, cx: &App) -> bool {
        self.own.contains(&field) || self.inputs[&field].read(cx).is_composing()
    }

    fn set(&mut self, field: Field, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.own.remove(&field);
        self.problems.remove(&field);
        // Empties the field's undo history too, and tells nobody.
        self.inputs[&field].update(cx, |input, cx| {
            input.set_value(value.to_owned(), window, cx);
        });
    }

    fn fill(
        &mut self,
        draft: SourceDraft,
        name: Option<&str>,
        same_password: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SourceConfig::Postgres(config) = draft.config else {
            return;
        };
        let host = self.value(Field::Host, cx);
        let other_host = !host.is_empty() && host != config.host;
        let named = [
            (Field::Host, config.host.clone()),
            (Field::Port, config.port.to_string()),
            (Field::Database, config.database),
            (Field::Role, config.role),
            (Field::Schema, config.schema.unwrap_or_default()),
        ];
        for (field, value) in named {
            if !value.is_empty() || !self.is_own(field, cx) {
                self.set(field, &value, window, cx);
            }
        }
        match &draft.password {
            Some(password) => self.set(Field::Password, password.expose(), window, cx),
            None if same_password => {}
            // A password must not go to another server than the one it was typed for.
            None if other_host || !self.is_own(Field::Password, cx) => {
                self.set(Field::Password, "", window, cx);
            }
            None => {}
        }
        let at_first = TlsMode::at_first(&config.host);
        let stays = self.own.contains(&Field::Tls)
            && self
                .tls
                .is_some_and(|mode| strictness(mode) >= strictness(at_first));
        if config.tls != at_first || config.authority.is_some() {
            self.own.remove(&Field::Tls);
            self.tls = Some(config.tls);
            self.authority = config.authority;
        } else if !stays {
            self.own.remove(&Field::Tls);
            self.tls = None;
            self.authority = None;
        }
        self.propose_label(name, window, cx);
        self.changed(cx);
        self.look_at_login(cx);
    }

    /// A label is needed, and most people take the first one. So there is one until they type their own.
    fn propose_label(&mut self, name: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let label = self.inputs[&Field::Label].read(cx);
        let is_empty = label.value().trim().is_empty() && !label.is_composing();
        if self.is_own(Field::Label, cx) && !is_empty {
            return;
        }
        let parts = [self.value(Field::Host, cx), self.value(Field::Database, cx)];
        let parts: Vec<_> = parts.iter().filter(|part| !part.is_empty()).collect();
        let label = match name {
            Some(name) => name.to_owned(),
            None => parts
                .iter()
                .map(|part| part.as_str())
                .collect::<Vec<_>>()
                .join(" / "),
        };
        let free = (2..)
            .map(|number| format!("{label} {number}"))
            .find(|label| !self.is_taken(label, cx));
        let label = match free {
            Some(free) if !label.is_empty() && self.is_taken(&label, cx) => free,
            _ => label,
        };
        self.set(Field::Label, &label, window, cx);
    }

    /// Two labels that look the same to most people count as the same.
    fn is_taken(&self, label: &str, cx: &App) -> bool {
        let label = label.to_lowercase();
        let mut sources = self.desk.read(cx).workspace().sources();
        sources.any(|source| {
            Some(source.id) != self.source && source.name.trim().to_lowercase() == label
        })
    }

    // What the human does.

    fn typed(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        self.own.insert(field);
        self.problems.remove(&field);
        match field {
            Field::Address => self.address = Address::Quiet,
            Field::Host | Field::Database => self.propose_label(None, window, cx),
            _ => {}
        }
        if field != Field::Address && matches!(self.address, Address::Filled { .. }) {
            self.address = Address::Quiet;
        }
        self.changed(cx);
    }

    /// What a test said is about the values as they were.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.test = Test::None;
        if self.chosen_environment(cx).0.is_some() {
            self.problems.remove(&Field::Environment);
        }
        // Who has changed it back is told at once.
        self.elsewhere &= self.other_login(cx).is_some();
        cx.notify();
    }

    fn choose_environment(&mut self, environment: Environment, cx: &mut Context<Self>) {
        self.environment = Some(environment);
        self.changed(cx);
    }

    fn choose_tls(&mut self, mode: TlsMode, cx: &mut Context<Self>) {
        self.own.insert(Field::Tls);
        self.tls = Some(mode);
        self.problems.remove(&Field::Tls);
        self.changed(cx);
    }

    fn left(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        // Somebody who looks something up in another program has not left the field, and it keeps the focus.
        let still_there = self.inputs[&field].focus_handle(cx).is_focused(window);
        if still_there {
            return;
        }
        if self.pressed {
            self.left.push(field);
        } else {
            self.tell(field, window, cx);
        }
    }

    fn released(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pressed = false;
        for field in std::mem::take(&mut self.left) {
            self.tell(field, window, cx);
        }
    }

    /// Says what is wrong with a field that the human is done with.
    fn tell(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if [Field::Host, Field::Port, Field::Role].contains(&field) {
            self.look_at_login(cx);
        }
        if field == Field::Address {
            self.read_typed(window, cx);
        } else if let Some(words) = self.wrong(field, cx) {
            self.problems.insert(field, words.into());
            cx.notify();
        }
    }

    fn wrong(&self, field: Field, cx: &App) -> Option<text::Words> {
        let value = self.value(field, cx);
        match field {
            Field::Label if value.is_empty() => Some(text::no_label()),
            Field::Label if self.is_taken(&value, cx) => Some(text::label_taken(&value)),
            Field::Environment if self.chosen_environment(cx).0.is_none() => {
                Some(text::no_environment())
            }
            Field::Host if value.is_empty() => Some(text::no_host()),
            Field::Port if port(&value).is_none() => Some(text::bad_port()),
            Field::Database if value.is_empty() => Some(text::no_database()),
            Field::Role if value.is_empty() => Some(text::no_role()),
            _ => None,
        }
    }

    /// Whether these fields are fine. If not, says so at each of them and puts the cursor into the first.
    fn are_fine(&mut self, fields: &[Field], window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut first = None;
        for field in fields {
            if let Some(words) = self.wrong(*field, cx) {
                self.problems.insert(*field, words.into());
                first = first.or(Some(*field));
            }
        }
        if let Some(first) = first {
            self.focus_on(first, window, cx);
            cx.notify();
        }
        first.is_none()
    }

    fn focus_on(&self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.inputs.get(&field) {
            input.focus_handle(cx).focus(window, cx);
        }
    }

    // The address.

    /// `true` if the paste is dealt with and nothing of it may reach the field.
    fn paste_address(
        &mut self,
        pasted: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pasted) = pasted.text() else {
            return false;
        };
        let input = self.inputs[&Field::Address].read(cx);
        let (before, at) = (input.value(), input.selected_range());
        let (head, tail) = (before.get(..at.start), before.get(at.end..));
        let whole = [head, Some(pasted.trim()), tail];
        let whole = whole.into_iter().flatten().collect();
        self.read(whole, Origin::Pasted, window, cx);
        true
    }

    fn paste_password(
        &mut self,
        pasted: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let dealt_with = paste_password(&self.inputs[&Field::Password], pasted, window, cx);
        if dealt_with {
            self.typed(Field::Password, window, cx);
        }
        dealt_with
    }

    fn read_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What we put there ourselves is no news, and neither is what we have said something about.
        let typed = self.value(Field::Address, cx);
        if self.own.contains(&Field::Address) && !typed.is_empty() {
            self.read(typed, Origin::Typed, window, cx);
        }
    }

    /// Whether the form holds what the human gave it. A press on a button does not take the focus from the address,
    /// so one that was typed can still wait to be read.
    fn has_read_address(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.read_typed(window, cx);
        !matches!(self.address, Address::Reading { .. })
    }

    fn read(&mut self, text: String, from: Origin, window: &mut Window, cx: &mut Context<Self>) {
        self.problems.remove(&Field::Address);
        self.own.remove(&Field::Address);
        let (address, same_password) = address::without_sign(&text);
        let answer = self.desk.read(cx).runtime().read_address(&address);
        let raw = Secret::new(text);
        let late = raw.clone();
        let reading = cx.spawn_in(window, async move |form, cx| {
            let answer = answer.await;
            // Otherwise the form is gone, and so is the reason to read.
            let _ = form.update_in(cx, |form, window, cx| match answer {
                Ok(draft) => form.was_read(draft, same_password, window, cx),
                Err(error) => {
                    let part = match error {
                        AddressError::NotUnderstood => None,
                        AddressError::NotSupported(part) => Some(part),
                    };
                    let kept = form.keep_safe_part(&raw, from, window, cx);
                    form.address_failed(text::address_not_usable(part, kept), cx);
                }
            });
        });
        let end = cx.background_executor().timer(READING_ENDS_AFTER);
        let waiting = cx.spawn_in(window, async move |form, cx| {
            end.await;
            let _ = form.update_in(cx, |form, window, cx| {
                form.keep_safe_part(&late, from, window, cx);
                form.address_failed(text::address_took_too_long(), cx);
            });
        });
        self.address = Address::Reading {
            _tasks: [reading, waiting],
        };
        cx.notify();
    }

    fn was_read(
        &mut self,
        draft: SourceDraft,
        same_password: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(config) = postgres(&draft.config) else {
            return;
        };
        let had_a_password = draft.password.is_some();
        let shown = address::of(config, had_a_password || same_password);
        self.set(Field::Address, &shown, window, cx);
        self.address = Address::Filled { had_a_password };
        self.fill(draft, None, same_password, window, cx);
    }

    fn address_failed(&mut self, words: text::Words, cx: &mut Context<Self>) {
        self.address = Address::Quiet;
        self.problems.insert(Field::Address, words.into());
        cx.notify();
    }

    /// Leaves in the field what can be shown of an address that did not help, so that it can be corrected.
    fn keep_safe_part(
        &mut self,
        raw: &Secret,
        from: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> text::AddressKept {
        let raw = raw.expose();
        // What was typed has been on the screen, so it may stay if it only lacks the beginning of an address.
        let harmless = from == Origin::Typed && !raw.contains([':', '@', '=', '%', ' ']);
        let shown = match address::safe_to_show(raw) {
            Some(shown) => shown,
            None if harmless => raw.to_owned(),
            None => String::new(),
        };
        self.set(Field::Address, &shown, window, cx);
        if shown.is_empty() {
            text::AddressKept::Nothing
        } else if shown == raw {
            text::AddressKept::Whole
        } else {
            text::AddressKept::WithoutPassword
        }
    }

    // The certificate.

    fn choose_certificate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(text::CHOOSE_CERTIFICATE.into()),
        });
        self.picking = Some(cx.spawn_in(window, async move |form, cx| {
            let chosen = chosen.await;
            let _ = form.update_in(cx, |form, window, cx| {
                match chosen {
                    Ok(Ok(Some(files))) => {
                        if let Some(file) = files.into_iter().next() {
                            form.trust(Some(file), window, cx);
                        }
                    }
                    // The human closed the dialog.
                    Ok(Ok(None)) => {}
                    Ok(Err(_)) | Err(_) => {
                        form.changed(cx);
                        form.problems
                            .insert(Field::Tls, text::no_file_dialog().into());
                    }
                }
            });
        }));
    }

    fn trust(&mut self, authority: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        // The button that was pressed is gone now, or opens the dialog once more.
        self.buttons.tls_row.focus(window, cx);
        self.authority = authority;
        let mode = self.tls_mode(cx);
        self.choose_tls(mode, cx);
    }

    // The test.

    fn test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.test, Test::Running { .. }) {
            // Dropping the tasks gives the connection up.
            self.test = Test::None;
            cx.notify();
            return;
        }
        self.test = Test::None;
        cx.notify();
        let needed = [Field::Host, Field::Port, Field::Database, Field::Role];
        if !self.has_read_address(window, cx) || !self.are_fine(&needed, window, cx) {
            return;
        }
        let Some(config) = self.config(cx) else {
            return;
        };
        self.look_at_login(cx);
        let password = self.password(cx);
        let to = SourceConfig::Postgres(config.clone());
        let runtime = self.desk.read(cx).runtime();
        let (answer, tried, patience) = match (password, self.kept(cx), self.old(cx)) {
            (None, Some(kept), Some(old)) => {
                let more = match kept {
                    PasswordState::InKeychain => KEYCHAIN_ASKS_FOR,
                    _ => Duration::ZERO,
                };
                let answer = runtime.test_change(old.clone(), to);
                (answer, Tried::Kept, TEST_ENDS_AFTER + more)
            }
            (password, _, _) => {
                let tried = match (&password, self.other_login(cx)) {
                    (Some(_), _) => Tried::Typed,
                    (None, Some(other)) => Tried::NotSent(other.was, other.only_role),
                    (None, None) => Tried::Nothing,
                };
                (runtime.test_source(to, password), tried, TEST_ENDS_AFTER)
            }
        };
        let asked = Asked {
            config,
            tried,
            focus: window.focused(cx),
        };
        let testing = cx.spawn_in(window, async move |form, cx| {
            let answer = answer.await;
            let _ = form.update_in(cx, |form, window, cx| {
                form.was_tested(answer, &asked, window, cx);
            });
        });
        let clock = cx.spawn(async move |form, cx| {
            for passed in 1..=patience.as_secs() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = form.update(cx, |form, cx| {
                    if let Test::Running { seconds, .. } = &mut form.test {
                        *seconds = passed;
                        cx.notify();
                    }
                });
            }
            let _ = form.update(cx, |form, cx| {
                form.test = Test::Failed(None, text::no_answer(patience).into());
                cx.notify();
            });
        });
        self.test = Test::Running {
            seconds: 0,
            _tasks: [testing, clock],
        };
    }

    fn was_tested(
        &mut self,
        answer: Result<SourceReport, ConnectError>,
        asked: &Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = answer.and_then(|report| match report.found {
            Findings::Database(found) => Ok((report.took, found)),
            // What BigQuery answers belongs into a form of its own (T2113). This one asks for a PostgreSQL server.
            Findings::BigQuery(_) => Err(ConnectError {
                cause: ConnectCause::Other,
                code: None,
                message: text::ANOTHER_KIND.into(),
            }),
        });
        self.test = match answer {
            Ok((took, found)) => Test::Passed(took, found),
            Err(error) => {
                let (field, problem) = blame(&error, &asked.config, &asked.tried);
                // Who has gone somewhere else in the meantime would write into the wrong field.
                let waited = window.focused(cx) == asked.focus;
                if let Some(field) = field.filter(|_| waited) {
                    self.focus_on(field, window, cx);
                }
                Test::Failed(field, problem)
            }
        };
        cx.notify();
    }

    // Saving.

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let needed = [
            Field::Label,
            Field::Environment,
            Field::Host,
            Field::Port,
            Field::Database,
            Field::Role,
        ];
        if !self.can_save(cx)
            || !self.has_read_address(window, cx)
            || !self.are_fine(&needed, window, cx)
        {
            return;
        }
        let Ok(group) = self.written_group(window, cx) else {
            return;
        };
        let knew = self.elsewhere || self.password(cx).is_some();
        self.look_at_login(cx);
        if self.elsewhere && !knew {
            // Saving forgets the password, and that is said before it happens. The next Save does it.
            self.focus_on(Field::Password, window, cx);
            return;
        }
        let (Some(config), (Some(environment), _)) = (self.config(cx), self.chosen_environment(cx))
        else {
            return;
        };
        let name = self.value(Field::Label, cx).into();
        let saved = config.clone();
        let config = SourceConfig::Postgres(config);
        let password = self.password_change(cx);
        let had = self.old(cx).map(|old| old.password);
        let had = had.is_some_and(PasswordState::is_there);
        let forgets = had && self.kept(cx).is_none() && !matches!(password, PasswordChange::New(_));
        let command = match self.source {
            Some(source) => Command::ChangeSource {
                source,
                name,
                environment,
                config,
                password,
            },
            None => Command::AddSource {
                name,
                environment,
                config,
                password: self.password(cx),
                group: group.clone(),
            },
        };
        match self.desk.update(cx, |desk, cx| desk.send(command, cx)) {
            Ok(reply) => {
                if let Reply::SourceAdded(id) = reply {
                    if let Some(group) = &group {
                        self.desk
                            .update(cx, |desk, cx| groups::unfold(desk, group, cx));
                    }
                    self.source = Some(id);
                    self.was_added = true;
                    cx.emit(FormEvent::Added);
                } else {
                    self.was_saved = true;
                    self.has_forgotten = forgets;
                    self.was_read = false;
                }
                if let Some(source) = self.source {
                    self.save_group(source, group, window, cx);
                }
                self.is_saved_as_it_is(environment, &saved, window, cx);
            }
            Err(_) => {
                let words = match self.source {
                    Some(_) => text::not_changed(),
                    None => text::not_added(),
                };
                self.test = Test::Failed(None, words.into());
            }
        }
        cx.notify();
    }

    fn is_saved_as_it_is(
        &mut self,
        environment: Environment,
        config: &PostgresConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The field never holds a password that the source has.
        for field in [Field::Password, Field::Address] {
            self.set(field, "", window, cx);
        }
        self.is_all_chosen(environment, config, cx);
        self.is_copy = false;
        (self.elsewhere, self.forgets) = (false, false);
        self.left.clear();
        self.problems.clear();
        self.address = Address::Quiet;
        self.picking = None;
        if matches!(self.test, Test::Failed(..)) {
            self.test = Test::None;
        }
    }

    /// The problem that stands at this field now.
    fn problem(&self, field: Field) -> Option<&Problem> {
        match &self.test {
            Test::Failed(Some(at), problem) if *at == field => Some(problem),
            _ => self.problems.get(&field),
        }
    }
}

impl SourceForm {
    /// Has the focus for what has gone.
    pub fn around(&self) -> FocusHandle {
        self.buttons.form.clone()
    }
}

impl Focusable for SourceForm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.was_added && !self.is_changed(cx) {
            return self.buttons.open.clone();
        }
        // Everybody who changes or copies a source begins with the label. A new one begins with an address.
        let first = match self.source.is_some() || self.is_copy {
            true => Field::Label,
            false => Field::Address,
        };
        self.inputs[&first].focus_handle(cx)
    }
}

fn names_production(name: &str) -> bool {
    name.to_lowercase().contains("prod")
}

fn port(text: &str) -> Option<u16> {
    text.parse().ok().filter(|port| *port != 0)
}

/// More is safer.
fn strictness(mode: TlsMode) -> u8 {
    match mode {
        TlsMode::Off => 0,
        TlsMode::Encrypt => 1,
        TlsMode::VerifyAuthority => 2,
        TlsMode::VerifyFull => 3,
    }
}
