//! What every screen's tests need: the whole window on a fake connector and a store in memory.
//!
//! ```ignore
//! let opened = Given::new().source("orders-dev").open(cx);
//! opened.look(cx, |window, cx| window.click("tab-new", cx));
//! ```
//!
//! No time passes and no other thread is waited for. [`Opened::look`] first lets happen whatever can happen now, on
//! both sides: what the interface has to do, and the runtime, whose tokio runs only then. So no test sleeps. Hold
//! things back with a [`Gate`](tandem_testkit::Gate), and let time go by with [`Opened::pass`].

mod store;

pub use store::MemoryStore;

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Decorations, ElementId, Entity, KeyDownEvent, KeyUpEvent,
    Keystroke, Modifiers, Render, Role, TestAppContext, Tiling, VisualTestContext, Window,
    test::{ElementSnapshot, TestQueryExt, TestWindowExt},
};
use std::{
    cell::Cell,
    future::ready,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tandem_app::{
    desk::{Desk, ForAgents, NoWiring, Wiring},
    shell::{Shell, window_options},
};
use tandem_core::{
    Client, ClientId, ClosedTab, Command, Environment, GroupName, InstanceLink, Layout, NoRun,
    PasswordState, PostgresConfig, Rejection, Reply, Revision, RunId, SetAside, Side, Source,
    SourceConfig, SourceId, StoreError, Stored, StoredAgents, StoredSources, StoredWorkspace, Tab,
    TabId, TlsMode, TokenHash, Unreadable, UnreadableSource, WindowPlace,
};
use tandem_runtime::{Ids, Parts, Runtime};
use tandem_testkit::{FakeConnector, policy::Gate};

/// What is there before the window opens.
pub struct Given {
    pub connector: FakeConnector,
    pub store: MemoryStore,
    sources: Vec<Source>,
    unreadable: Vec<UnreadableSource>,
    stored: StoredWorkspace,
    set_aside: Option<SetAside>,
    agents: Result<StoredAgents, StoreError>,
    for_agents: Option<ForAgents>,
}

impl Given {
    pub fn new() -> Self {
        Self {
            connector: FakeConnector::new(),
            store: MemoryStore::default(),
            sources: Vec::new(),
            unreadable: Vec::new(),
            stored: StoredWorkspace::default(),
            set_aside: None,
            agents: Ok(StoredAgents::default()),
            for_agents: None,
        }
    }

    /// The file says something about agents that this version does not understand.
    pub fn agents_not_readable(mut self) -> Self {
        self.agents = Err(StoreError::NotReadable);
        self.store.damage_agents();
        self
    }

    /// These were connected an hour before the start, one after the other.
    pub fn agents(mut self, names: &[&str]) -> Self {
        let an_hour_ago = SystemTime::now() - Duration::from_secs(3600);
        let clients = names.iter().zip(1_u8..).map(|(name, number)| {
            let id = ClientId::new(number.into());
            let client = Client {
                id,
                name: (*name).into(),
                token: TokenHash::new([number; 32]),
                token_since: an_hour_ago.into(),
            };
            (id, Arc::new(client))
        });
        self.agents = Ok(StoredAgents {
            clients: clients.collect(),
            ..StoredAgents::default()
        });
        self
    }

    /// Agents can call, and there is a program for those that cannot call an address.
    pub fn listens(mut self, port: u16) -> Self {
        self.for_agents = Some(ForAgents {
            port,
            program: Some("/opt/tandem/bin/tandem".into()),
        });
        self
    }

    /// A stored source. The first one has the id 1, the next one 2.
    pub fn source(self, name: &str) -> Self {
        self.source_of(name, Environment::Development)
    }

    pub fn source_of(mut self, name: &str, environment: Environment) -> Self {
        self.sources.push(Source {
            id: self.next_source(),
            name: name.into(),
            environment,
            config: SourceConfig::Postgres(config("localhost")),
            password: PasswordState::NotGiven,
            group: None,
        });
        self
    }

    /// The source that was given last is this instance of Google.
    pub fn instance(mut self, link: InstanceLink) -> Self {
        match &mut self.sources.last_mut().unwrap().config {
            SourceConfig::Postgres(config) => config.instance = Some(link.into()),
            SourceConfig::BigQuery(_) => panic!("not PostgreSQL"),
        }
        self
    }

    /// The source that was given last stands in this group.
    pub fn in_group(mut self, group: &str) -> Self {
        let group = Some(GroupName::new(group).unwrap());
        let last = SourceId::new(self.next_source().number() - 1);
        match self.unreadable.last_mut().filter(|one| one.id == last) {
            Some(source) => source.group = group,
            None => self.sources.last_mut().unwrap().group = group,
        }
        self
    }

    /// One that a newer version has stored. It counts like any other.
    pub fn unreadable(mut self, name: &str, environment: Option<Environment>) -> Self {
        self.unreadable.push(UnreadableSource {
            id: self.next_source(),
            name: name.to_owned().into(),
            environment,
            group: None,
            why: Unreadable::Config,
        });
        self
    }

    fn next_source(&self) -> SourceId {
        SourceId::new((self.sources.len() + self.unreadable.len()) as u64 + 1)
    }

    /// The keychain has the password of the source that was given last.
    pub fn password(mut self, password: &str) -> Self {
        let source = self.sources.last_mut().unwrap();
        source.password = PasswordState::InKeychain;
        self.store.keep_password(source.id, password);
        self
    }

    /// A tab from before the start, in which something had run. The first one has the id 1001 and is on top.
    pub fn tab(mut self, source: u64, name: &str, text: &str) -> Self {
        let tab = self.stored_tab(source, name, text);
        self.stored.layout.left.get_or_insert(tab.id);
        self.stored.tabs.push(tab);
        self
    }

    /// The same, closed so long ago. The one that was closed last comes first.
    pub fn closed_tab(mut self, source: u64, name: &str, text: &str, ago: Duration) -> Self {
        self.stored.closed.push(ClosedTab {
            tab: self.stored_tab(source, name, text),
            closed_at: (SystemTime::now() - ago).into(),
            index: 0,
        });
        self
    }

    /// The first of the [`Self::agents`] has opened the tab that was given last.
    pub fn opened_by_agent(mut self) -> Self {
        let tab = self.stored.tabs.last_mut().unwrap();
        Arc::make_mut(tab).opened_by = Some(ClientId::new(1));
        self
    }

    /// The tab that was given last was on the right side. The first one there is on top.
    pub fn on_the_right(mut self) -> Self {
        let tab = self.stored.tabs.last_mut().unwrap();
        Arc::make_mut(tab).side = Side::Right;
        let layout = &mut self.stored.layout;
        layout.left = layout.left.filter(|left| *left != tab.id);
        layout.right.get_or_insert(tab.id);
        self
    }

    /// The file of the last session was damaged.
    pub fn set_aside(mut self, file: SetAside) -> Self {
        self.set_aside = Some(file);
        self
    }

    /// How the window was left.
    pub fn layout(mut self, change: impl FnOnce(&mut Layout)) -> Self {
        change(&mut self.stored.layout);
        self
    }

    fn stored_tab(&self, source: u64, name: &str, text: &str) -> Arc<Tab> {
        let number = 1001 + (self.stored.tabs.len() + self.stored.closed.len()) as u64;
        let tab = Tab {
            id: TabId::new(number),
            source: SourceId::new(source),
            title: (!name.is_empty()).then(|| name.into()),
            from_text: None,
            side: Side::Left,
            text: text.into(),
            revision: Revision::FIRST,
            run: Some(RunId::new(1_000 + number)),
            no_run: NoRun::Never,
            opened_by: None,
        };
        tab.into()
    }

    /// What `desktop` hands over, and the tokio in which its runtime works.
    pub fn wiring(&self) -> (Wiring, tokio::runtime::Runtime) {
        // Stopped, so that its time only passes when a test says so.
        let tokio = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap();
        let ids = Ids::unsaved();
        let parts = Parts {
            postgres: Arc::new(self.connector.clone()),
            store: Arc::new(self.store.clone()),
            ids: ids.clone(),
        };
        let (runtime, answers) = Runtime::start(tokio.handle(), parts);
        let wiring = Wiring {
            stored: Stored {
                sources: StoredSources {
                    readable: self.sources.clone(),
                    unreadable: self.unreadable.clone(),
                },
                workspace: self.stored.clone(),
                set_aside: self.set_aside.clone(),
                agents: self.agents.clone(),
                ..Stored::default()
            },
            runtime,
            answers,
            ids,
            gate: Box::new(Gate),
            account: Box::new(|source| format!("3f00c9/{source}")),
            for_agents: self.for_agents.clone(),
        };
        (wiring, tokio)
    }

    /// Opens the window as after a start.
    pub fn open(self, cx: &mut TestAppContext) -> Opened {
        let (wiring, tokio) = self.wiring();
        let place = self.stored.layout.window.clone();
        let (window, shell) = open_window_at(place, ready(Ok(wiring)), cx);
        let desk = shell.read_with(cx, |shell, _| shell.desk().unwrap().clone());
        self.opened(window, desk, tokio, cx)
    }

    /// Opens a window with something else in it, such as a single view.
    #[allow(dead_code, reason = "only the tests inside of the crate need it")]
    pub fn open_with<V: 'static + Render>(
        self,
        cx: &mut TestAppContext,
        view: impl FnOnce(Entity<Desk>, &mut Window, &mut App) -> Entity<V> + 'static,
    ) -> Opened {
        let (wiring, tokio) = self.wiring();
        cx.update(tandem_app::init).unwrap();
        let desk = cx.update(|cx| Desk::new(wiring, cx));
        let shown = desk.clone();
        let (window, _) = place(None, cx, |window, cx| view(shown, window, cx));
        self.opened(window, desk, tokio, cx)
    }

    fn opened(
        self,
        window: AnyWindowHandle,
        desk: Entity<Desk>,
        tokio: tokio::runtime::Runtime,
        cx: &mut TestAppContext,
    ) -> Opened {
        cx.update_window(window, |_, window, _| window.activate_window())
            .unwrap();
        Opened {
            window,
            desk,
            connector: self.connector,
            store: self.store,
            tokio,
            stuck: Cell::new(false),
        }
    }
}

/// The app's own window, as `tandem_app::run_with` opens it when the data takes its time.
pub fn open_window(
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<Shell>) {
    open_window_at(None, wiring, cx)
}

fn open_window_at(
    at: Option<WindowPlace>,
    wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<Shell>) {
    cx.update(tandem_app::init).unwrap();
    place(at, cx, |window, cx| Shell::open(wiring, window, cx))
}

fn place<V: 'static + Render>(
    at: Option<WindowPlace>,
    cx: &mut TestAppContext,
    view: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> (AnyWindowHandle, Entity<V>) {
    let window = cx.update(|cx| gpui_kit::open_window(window_options(at.as_ref(), cx), cx, view));
    cx.run_until_parked();
    cx.foreground_executor().block_test(window).unwrap()
}

/// The app's own window, and what is behind it.
pub struct Opened {
    window: AnyWindowHandle,
    pub desk: Entity<Desk>,
    pub connector: FakeConnector,
    pub store: MemoryStore,
    tokio: tokio::runtime::Runtime,
    stuck: Cell<bool>,
}

impl Opened {
    /// Draws the window when all is quiet and hands it over, to look for elements and press keys.
    pub fn look<R>(
        &self,
        cx: &mut TestAppContext,
        look: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> R {
        self.settle(cx);
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            look(window, cx)
        })
        .unwrap()
    }

    /// Presses keys as the window gets them from the system. The kit's own way draws before anybody has heard what a key
    /// did, and then the focus can be on something that is gone already.
    pub fn press(&self, keys: &str, cx: &mut TestAppContext) {
        self.look(cx, |_, _| ());
        let os = cx.read(|cx| cx.platform_info().os);
        let mut window = VisualTestContext::from_window(self.window, cx);
        for key in keys.split(' ') {
            let keystroke = Keystroke::parse_with_os(key, os).unwrap();
            window.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            // A button acts when its key goes up again.
            window.simulate_event(KeyUpEvent { keystroke });
        }
        self.settle(cx);
    }

    /// Clicks on the middle of an element, in the same way.
    pub fn click(&self, id: impl Into<ElementId>, cx: &mut TestAppContext) {
        let at = self.look(cx, |window, _| window.find(id).bounds().center());
        VisualTestContext::from_window(self.window, cx).simulate_click(at, Modifiers::none());
        self.settle(cx);
    }

    /// A command of the human that has no button yet.
    pub fn send(&self, cx: &mut TestAppContext, command: Command) -> Result<Reply, Rejection> {
        self.desk.update(cx, |desk, cx| desk.send(command, cx))
    }

    /// Lets this much time go by, for the interface and for the runtime.
    pub fn pass(&self, cx: &mut TestAppContext, time: Duration) {
        self.settle(cx);
        self.sleep(time);
        cx.executor().advance_clock(time);
        self.settle(cx);
    }

    /// As if the thread of the runtime were stuck: whatever is asked in here gets no answer until it is over.
    pub fn without_runtime<R>(
        &self,
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut TestAppContext, &Self) -> R,
    ) -> R {
        self.stuck.set(true);
        let result = act(cx, self);
        self.stuck.set(false);
        result
    }

    /// So many steps of the runtime and no more, and the interface hears nothing of it yet. This is how something comes
    /// between the beginning of a save and its end.
    pub fn begin(&self, steps: usize) {
        self.tokio.block_on(async {
            for _ in 0..steps {
                tokio::task::yield_now().await;
            }
        });
    }

    /// Both go on until this is so, while a save may hang. No time passes for them, but some can for a busy machine.
    pub fn until(
        &self,
        cx: &mut TestAppContext,
        what: &str,
        mut is_so: impl FnMut(&mut TestAppContext) -> bool,
    ) {
        for _ in 0..5_000 {
            if is_so(cx) {
                return;
            }
            self.begin(4);
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("{what} does not happen");
    }

    /// As if the human had pulled at the edge of the window.
    pub fn resize(&self, cx: &mut TestAppContext, width: f32, height: f32) {
        let size = gpui_kit::size(gpui_kit::px(width), gpui_kit::px(height));
        VisualTestContext::from_window(self.window, cx).simulate_resize(size);
        self.settle(cx);
    }

    /// What a screen reader gets: `nodes` by a short id, and the id of the one it is on as `active_descendant_focus`.
    pub fn for_screen_reader(&self, cx: &mut TestAppContext) -> serde_json::Value {
        VisualTestContext::from_window(self.window, cx).simulate_accessibility_activation();
        let tree = self.look(cx, |window, _| window.debug_a11y_tree_json());
        serde_json::from_str(&tree.unwrap()).unwrap()
    }

    /// As if the human had closed it.
    pub fn close_window(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, _| window.remove_window())
            .unwrap();
        self.settle(cx);
    }

    /// As if the human had pressed the button of the window manager. Returns whether the window lets go.
    pub fn wants_to_close(&self, cx: &mut TestAppContext) -> bool {
        self.look(cx, |_, _| ());
        let lets_go = VisualTestContext::from_window(self.window, cx).simulate_close();
        self.settle(cx);
        lets_go
    }

    /// As on a desktop that leaves the title bar with its buttons to us.
    pub fn draw_own_buttons(&self, cx: &mut TestAppContext) {
        let client = Decorations::Client {
            tiling: Tiling::default(),
        };
        cx.simulate_window_decorations_change(self.window, client);
    }

    pub fn is_open(&self, cx: &mut TestAppContext) -> bool {
        self.settle(cx);
        cx.update_window(self.window, |_, _, _| ()).is_ok()
    }

    /// As if the human had gone to the window of another program.
    pub fn leave_window(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.window, cx).deactivate_window();
    }

    pub fn come_back(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, _| window.activate_window())
            .unwrap();
    }

    /// Lets happen whatever can happen without waiting. An answer can lead to the next question, so more than once.
    pub fn settle(&self, cx: &mut TestAppContext) {
        for _ in 0..5 {
            cx.run_until_parked();
            if self.stuck.get() {
                return;
            }
            // Stopped time jumps to the end of a sleep only when no task has anything left to do, and none that
            // blocks is at work. So this is the shortest way to say: until all is quiet.
            self.sleep(Duration::from_millis(1));
        }
        cx.run_until_parked();
    }

    fn sleep(&self, time: Duration) {
        // Inside, because a sleep looks for its clock where it is created.
        self.tokio
            .block_on(async { tokio::time::sleep(time).await });
    }
}

/// What the form makes of this host while nobody chooses anything else.
pub fn config(host: &str) -> PostgresConfig {
    PostgresConfig {
        host: host.into(),
        port: 5432,
        database: "orders".into(),
        role: "tester".into(),
        schema: None,
        tls: TlsMode::at_first(host),
        authority: None,
        instance: None,
    }
}

/// Whether the next key goes to this element. Of a frame the kit says so too if something in it has the focus.
pub fn has_focus(window: &Window, id: impl Into<ElementId>) -> bool {
    let this = window.find(id);
    let is_frame = matches!(
        this.role(),
        Some(Role::Group | Role::Form | Role::Dialog | Role::AlertDialog)
    );
    let elements = window.elements();
    let mut others = elements.iter().filter(|other| {
        other.path().len() > this.path().len() && other.path().starts_with(this.path())
    });
    let is_in = |other: &ElementSnapshot| other.try_focused() == Ok(Some(true));
    this.focused() == Some(true) && !(is_frame && others.any(is_in))
}

/// Whether the next key goes to this row of the schema tree. The tree has the focus, and a row in it is selected.
pub fn is_on(window: &Window, id: impl Into<ElementId>) -> bool {
    has_focus(window, "sources") && window.find(id).selected() == Some(true)
}
