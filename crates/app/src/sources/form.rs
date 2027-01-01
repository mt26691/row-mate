//! The form in which a source is filled in, tested and added. How it looks is in `view`.

mod view;

use super::{
    address,
    field::{Field, Problem, blame},
    found::Found,
};
use crate::{desk::Desk, strings::form as text};
use gpui_kit::{
    App, AppContext, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    PathPromptOptions, Subscription, Task, Window,
    component::input::{InputEvent, InputState},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Duration,
};
use tandem_core::{
    Command, ConnectError, Environment, Event, PasswordState, PostgresConfig, Reply, Secret,
    SourceConfig, SourceId, TlsMode,
};
use tandem_runtime::{AddressError, FoundSource, SourceDraft, SourceReport};

/// How long a test may take before it counts as failed. A connector gives up earlier by itself. This is for one that
/// does not, and for a worker that broke, which never answers.
pub const TEST_ENDS_AFTER: Duration = Duration::from_secs(30);
/// An address can name a file, and the disk of that file can be away.
pub const READING_ENDS_AFTER: Duration = Duration::from_secs(5);

/// What the tab bar has to do for the form.
pub enum FormEvent {
    /// The source is there, and its name is the name of the tab now.
    Added,
    /// The human wants to work with the source, and is done here.
    OpenTab(SourceId),
    Close,
}

pub struct SourceForm {
    desk: Entity<Desk>,
    found: Entity<Found>,
    inputs: BTreeMap<Field, Entity<InputState>>,
    /// What the human typed. All others follow the address, and an address that names nothing empties them.
    own: BTreeSet<Field>,
    /// Chosen by the human. Until then it follows host and label.
    environment: Option<Environment>,
    /// Chosen by the human or named by an address. Until then it follows the host.
    tls: Option<TlsMode>,
    authority: Option<PathBuf>,
    /// What is missing or wrong, told when the human left the field or wanted to go on.
    problems: BTreeMap<Field, Problem>,
    address: Address,
    test: Test,
    saved: Option<SourceId>,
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
    /// Around all of them.
    environment: FocusHandle,
    tls: FocusHandle,
    test: FocusHandle,
    /// The blue one.
    main: FocusHandle,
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
    Passed(SourceReport),
    /// No field, if it could be anything.
    Failed(Option<Field>, Problem),
}

/// What a test was about, and where the focus was when it began.
struct Asked {
    config: PostgresConfig,
    with_password: bool,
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
            cx.subscribe(&desk, |form: &mut Self, _, event, cx| match event {
                Event::SourceChanged(id) if form.saved == Some(*id) => cx.notify(),
                _ => {}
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
        Self {
            desk,
            found,
            inputs,
            own: BTreeSet::new(),
            environment: None,
            tls: None,
            authority: None,
            problems: BTreeMap::new(),
            address: Address::Quiet,
            test: Test::None,
            saved: None,
            pressed: false,
            left: Vec::new(),
            picking: None,
            buttons: Buttons {
                environment: cx.focus_handle(),
                tls: cx.focus_handle(),
                test: cx.focus_handle(),
                main: cx.focus_handle(),
            },
            _subscriptions: subscriptions,
        }
    }

    /// The source that came of it. `None` while the form is not saved.
    pub fn saved(&self) -> Option<SourceId> {
        self.saved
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

    /// As it stands there, without spaces around it, which nobody sees. Not for the password, where they count.
    fn value(&self, field: Field, cx: &App) -> String {
        self.inputs
            .get(&field)
            .map(|input| input.read(cx).value().trim().to_owned())
            .unwrap_or_default()
    }

    fn password(&self, cx: &App) -> Option<Secret> {
        let password = self.inputs[&Field::Password].read(cx).value();
        (!password.is_empty()).then(|| Secret::new(password.as_str()))
    }

    fn config(&self, cx: &App) -> Option<PostgresConfig> {
        let schema = self.value(Field::Schema, cx);
        Some(PostgresConfig {
            host: self.value(Field::Host, cx),
            port: port(&self.value(Field::Port, cx))?,
            database: self.value(Field::Database, cx),
            role: self.value(Field::Role, cx),
            schema: (!schema.is_empty()).then_some(schema),
            tls: self.tls_mode(cx),
            authority: self.authority.clone(),
        })
    }

    fn tls_mode(&self, cx: &App) -> TlsMode {
        self.tls
            .unwrap_or_else(|| TlsMode::at_first(&self.value(Field::Host, cx)))
    }

    /// The environment, and which field says so if nobody has chosen it.
    fn chosen_environment(&self, cx: &App) -> (Option<Environment>, Option<&'static str>) {
        if self.environment.is_some() {
            return (self.environment, None);
        }
        let host = self.value(Field::Host, cx);
        let names_production = |name: &str| name.to_lowercase().contains("prod");
        let label = names_production(&self.value(Field::Label, cx));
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
        let SourceConfig::Postgres(config) = draft.config;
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
            Some(source.id) != self.saved && source.name.trim().to_lowercase() == label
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
        if still_there || self.saved.is_some() {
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

    /// Passwords are often copied together with the end of their line, which would become a space.
    fn paste_password(
        &mut self,
        pasted: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pasted) = pasted.text() else {
            return false;
        };
        let password = pasted.trim_end_matches(['\n', '\r']).to_owned();
        if password.len() == pasted.len() {
            return false;
        }
        self.inputs[&Field::Password].update(cx, |input, cx| input.replace(password, window, cx));
        self.typed(Field::Password, window, cx);
        true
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
        let SourceConfig::Postgres(config) = &draft.config;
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
        // The button that was pressed is gone now.
        match authority {
            Some(_) => self.buttons.test.focus(window, cx),
            None => self.buttons.tls.focus(window, cx),
        }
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
        let password = self.password(cx);
        let to = SourceConfig::Postgres(config.clone());
        let asked = Asked {
            config,
            with_password: password.is_some(),
            focus: window.focused(cx),
        };
        let answer = self.desk.read(cx).runtime().test_source(to, password);
        let testing = cx.spawn_in(window, async move |form, cx| {
            let answer = answer.await;
            let _ = form.update_in(cx, |form, window, cx| {
                form.was_tested(answer, &asked, window, cx);
            });
        });
        let clock = cx.spawn(async move |form, cx| {
            for passed in 1..=TEST_ENDS_AFTER.as_secs() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let _ = form.update(cx, |form, cx| {
                    if let Test::Running { seconds, .. } = &mut form.test {
                        *seconds = passed;
                        cx.notify();
                    }
                });
            }
            let _ = form.update(cx, |form, cx| {
                form.test = Test::Failed(None, text::no_answer(TEST_ENDS_AFTER).into());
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
        self.test = match answer {
            Ok(report) => Test::Passed(report),
            Err(error) => {
                let (field, problem) = blame(&error, &asked.config, asked.with_password);
                // Who has gone somewhere else in the meantime would write into the wrong field.
                let waited = self.saved.is_none() && window.focused(cx) == asked.focus;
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
        if self.saved.is_some()
            || !self.has_read_address(window, cx)
            || !self.are_fine(&needed, window, cx)
        {
            return;
        }
        let (Some(config), (Some(environment), _)) = (self.config(cx), self.chosen_environment(cx))
        else {
            return;
        };
        let command = Command::AddSource {
            name: self.value(Field::Label, cx).into(),
            environment,
            config: SourceConfig::Postgres(config),
            password: self.password(cx),
            group: None,
        };
        let reply = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        match reply {
            Ok(Reply::SourceAdded(id)) => {
                self.saved = Some(id);
                self.left.clear();
                self.problems.clear();
                self.address = Address::Quiet;
                self.picking = None;
                // What was pressed or typed into is gone or can no longer be changed.
                self.buttons.main.focus(window, cx);
                cx.emit(FormEvent::Added);
            }
            _ => {
                self.test = Test::Failed(None, text::not_added().into());
            }
        }
        cx.notify();
    }

    /// Where the password of the added source is.
    fn password_state(&self, cx: &App) -> Option<PasswordState> {
        let source = self.desk.read(cx).workspace().source(self.saved?)?;
        Some(source.password)
    }

    fn store_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(source), Some(password)) = (self.saved, self.password(cx)) else {
            self.focus_on(Field::Password, window, cx);
            return;
        };
        let command = Command::SetPassword { source, password };
        // The only refusal is that the source is gone, and then there is nothing to store.
        let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
        self.buttons.main.focus(window, cx);
        cx.notify();
    }

    /// The problem that stands at this field now.
    fn problem(&self, field: Field) -> Option<&Problem> {
        match &self.test {
            Test::Failed(Some(at), problem) if *at == field => Some(problem),
            _ => self.problems.get(&field),
        }
    }
}

impl Focusable for SourceForm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.saved {
            Some(_) => self.buttons.main.clone(),
            None => self.inputs[&Field::Address].focus_handle(cx),
        }
    }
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
