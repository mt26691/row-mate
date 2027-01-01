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
    AnyWindowHandle, App, AppContext, ElementId, Entity, Render, TestAppContext, VisualTestContext,
    Window, test::TestWindowExt,
};
use std::{cell::Cell, sync::Arc, time::Duration};
use tandem_app::{
    desk::{Desk, Wiring},
    shell::{Shell, window_options},
};
use tandem_core::{
    Command, Environment, PasswordState, PostgresConfig, Rejection, Reply, Source, SourceConfig,
    SourceId, TlsMode,
};
use tandem_runtime::{Ids, Parts, Runtime};
use tandem_testkit::FakeConnector;

/// What is there before the window opens.
pub struct Given {
    pub connector: FakeConnector,
    pub store: MemoryStore,
    sources: Vec<Source>,
}

impl Given {
    pub fn new() -> Self {
        Self {
            connector: FakeConnector::new(),
            store: MemoryStore::default(),
            sources: Vec::new(),
        }
    }

    /// A stored source. The first one has the id 1, the next one 2.
    pub fn source(self, name: &str) -> Self {
        self.source_of(name, Environment::Development)
    }

    pub fn source_of(mut self, name: &str, environment: Environment) -> Self {
        self.sources.push(Source {
            id: SourceId::new(self.sources.len() as u64 + 1),
            name: name.into(),
            environment,
            config: SourceConfig::Postgres(config("localhost")),
            password: PasswordState::NotGiven,
        });
        self
    }

    /// Opens the window as after a start.
    pub fn open(self, cx: &mut TestAppContext) -> Opened {
        self.open_with(cx, |desk, window, cx| Shell::open(Some(desk), window, cx))
    }

    /// Opens a window with something else in it, such as a single view.
    pub fn open_with<V: 'static + Render>(
        self,
        cx: &mut TestAppContext,
        view: impl FnOnce(Entity<Desk>, &mut Window, &mut App) -> Entity<V> + 'static,
    ) -> Opened {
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
            sources: self.sources,
            runtime,
            answers,
            ids,
        };
        cx.update(tandem_app::init).unwrap();
        let desk = cx.update(|cx| Desk::new(wiring, cx));
        let shown = desk.clone();
        let window = cx.update(|cx| {
            gpui_kit::open_window(window_options(cx), cx, |window, cx| view(shown, window, cx))
        });
        cx.run_until_parked();
        let (window, _) = cx.foreground_executor().block_test(window).unwrap();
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

    /// As if the human had gone to the window of another program.
    pub fn leave_window(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.window, cx).deactivate_window();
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
    }
}

/// Whether the next key goes to this element.
pub fn has_focus(window: &Window, id: impl Into<ElementId>) -> bool {
    window.find(id).focused() == Some(true)
}
