//! How long the grid takes: a frame while somebody scrolls, a key while a million rows arrive, and the first rows. And
//! how long a key takes in a text of 50,000 lines. And a frame while somebody resizes the window or what is in it. And
//! the tree in the sidebar with 5,000 tables.
//!
//! ```bash
//! cargo run --release -p tandem-app --example measure
//! cargo run --release -p tandem-app --example measure -- resizing
//! cargo run --release -p tandem-app --example measure -- tree
//! ```
//!
//! The others do only the part that they name.
//! It needs a display, and prints the median, the 95th percentile and the longest time. A frame is built as the window
//! does it, without the time that the graphics card takes for it, and without the wait for the next refresh of the
//! screen.

#[path = "../tests/ui/support/store.rs"]
#[expect(dead_code, reason = "nothing goes wrong in here")]
mod store;

use arrow::array::StringArray;
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Entity, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent, Window, point, px, size,
};
use std::{
    cell::RefCell,
    env,
    error::Error,
    future::ready,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use store::MemoryStore;
use tandem_app::{
    desk::{Desk, Wiring},
    shell::{Shell, window_options},
};
use tandem_core::{
    Command, Environment, PasswordState, PostgresConfig, RunLimits, RunState, RunTarget, Source,
    SourceConfig, SourceId, TabId, TextEdit, TextRange, TlsMode, Workspace,
};
use tandem_runtime::{ColumnKind, Ids, Parts, Runtime, Schema, Workers};
use tandem_testkit::{
    FakeConnector, Script, column, policy::Gate, records, schema_list, script, table as relation,
};

const SELECT_ALL: &str = if cfg!(target_os = "macos") {
    "cmd-a"
} else {
    "ctrl-a"
};
const NEW_TAB: &str = if cfg!(target_os = "macos") {
    "cmd-t"
} else {
    "ctrl-t"
};
const LAST_ROW: &str = if cfg!(target_os = "macos") {
    "cmd-end"
} else {
    "ctrl-end"
};

const SIDEBAR: &str = if cfg!(target_os = "macos") {
    "cmd-1"
} else {
    "ctrl-1"
};
const TO_OTHER_SIDE: &str = if cfg!(target_os = "macos") {
    "cmd-\\"
} else {
    "ctrl-\\"
};
const OTHER_SIDE: &str = if cfg!(target_os = "macos") {
    "alt-cmd-\\"
} else {
    "ctrl-alt-\\"
};

const FIRST_LINE: &str = if cfg!(target_os = "macos") {
    "cmd-up"
} else {
    "ctrl-home"
};

type Outcome<T> = Result<T, Box<dyn Error>>;

/// When the connector made its newest rows.
static MADE: Mutex<Option<Instant>> = Mutex::new(None);

fn main() -> Outcome<()> {
    let connector = FakeConnector::new();
    large(&connector);
    connector.on_any(|statement| {
        Some(match statement.trim_end_matches('x') {
            "50" => table(50, 100_000),
            "20" => table(20, 1_000_000),
            _ => table(50, 500),
        })
    });
    let workers = Workers::start()?;
    let ids = Ids::unsaved();
    let parts = Parts {
        postgres: Arc::new(connector),
        store: Arc::new(MemoryStore::default()),
        ids: ids.clone(),
    };
    let (runtime, answers) = Runtime::start(workers.handle(), parts);
    runtime.keep_results_within(4 << 30);
    let wiring = Wiring {
        stored: vec![source()].into(),
        runtime,
        answers,
        ids,
        gate: Box::new(Gate),
        account: Box::new(|source| format!("3f00c9/{source}")),
        for_agents: None,
    };
    let failure: Rc<RefCell<Option<Box<dyn Error>>>> = Rc::default();
    gpui_kit::application().run({
        let failure = failure.clone();
        move |cx: &mut App| {
            cx.spawn(async move |cx| {
                if let Err(error) = measure(wiring, cx).await {
                    failure.replace(Some(error));
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
    });
    failure.take().map_or(Ok(()), Err)
}

/// Rows of short text, as most columns have them.
fn table(count: usize, rows: u64) -> Script {
    let columns = (0..count).map(|at| match at % 3 {
        0 => column("amount", "numeric(14,2)", ColumnKind::Number),
        1 => column("created_at", "timestamptz", ColumnKind::TimestampTz),
        _ => column("customer", "text", ColumnKind::Text),
    });
    script().made(columns.collect(), rows, move |rows| {
        let text = |at: usize| {
            StringArray::from_iter_values(rows.clone().map(|row| match at % 3 {
                0 => format!("{row}.50"),
                1 => format!(
                    "2027-01-01 10:{:02}:{:02}.123456+07",
                    row / 60 % 60,
                    row % 60
                ),
                _ => format!("Nguyễn Thị Hằng {}", row % 1_000),
            }))
        };
        let made = records((0..count).map(|at| Arc::new(text(at)) as _).collect());
        if let Ok(mut last) = MADE.lock() {
            *last = Some(Instant::now());
        }
        made
    })
}

async fn measure(wiring: Wiring, cx: &mut AsyncApp) -> Outcome<()> {
    cx.update(tandem_app::init)?;
    let window = cx.update(|cx| {
        gpui_kit::open_window(window_options(None, cx), cx, |window, cx| {
            Shell::open(ready(Ok(wiring)), window, cx)
        })
    });
    let (window, shell) = window.await?;
    let mut hand = Hand {
        window,
        desk: desk(&shell, cx).await?,
        cx: cx.clone(),
    };
    let only = env::args().nth(1);
    if only.as_deref() == Some("tree") {
        return tree(&mut hand).await;
    }
    // The only source in the sidebar, which opens a tab.
    hand.key(SIDEBAR)?;
    hand.draw()?;
    hand.key("enter")?;
    hand.pause(Duration::from_millis(300)).await;
    if only.as_deref() == Some("resizing") {
        return resizing(&mut hand).await;
    }
    typing(&mut hand).await?;

    let mut first = Vec::new();
    for _ in 0..40 {
        hand.run("1", 10_000)?;
        while hand.rows() == 0 {
            hand.pause(Duration::from_micros(100)).await;
        }
        hand.draw()?;
        let made = MADE.lock().ok().and_then(|made| *made);
        first.extend(made.map(|made| made.elapsed()));
        hand.pause(Duration::from_millis(50)).await;
    }
    say("the first rows of 50 columns, until they are drawn", first);

    for (statement, rows) in [("50", 100_000), ("20", 1_000_000)] {
        arriving(&mut hand, statement, rows).await?;
        scrolling(&mut hand).await?;
    }
    resizing(&mut hand).await?;
    tree(&mut hand).await
}

/// Two schemas, and 5,000 tables of 20 columns in the first one.
fn large(connector: &FakeConnector) {
    let names: Vec<_> = (0..20).map(|at| format!("column_{at}")).collect();
    let columns: Vec<_> = names
        .iter()
        .map(|name| (&**name, "numeric(14,2)"))
        .collect();
    let schema = |name: &str, tables: usize| {
        let tables = (0..tables).map(|at| {
            let mut table = relation(name, &format!("customer_orders_{at:04}"), &columns);
            table.rows = Some(at as u64 * 1_000);
            Arc::new(table)
        });
        Schema {
            relations: tables.collect(),
            ..Schema::new(name)
        }
    };
    let all = vec![schema("public", 5_000), schema("sales", 20)];
    connector.set_catalog(schema_list(&all), all);
}

async fn tree(hand: &mut Hand) -> Outcome<()> {
    println!("\na tree with 5,000 tables of 20 columns, without the wait for a core");
    hand.key(SIDEBAR)?;
    hand.draw()?;
    // The source, and then its first schema.
    hand.key("home")?;
    for key in ["right", "down", "right"] {
        hand.key(key)?;
        hand.draw()?;
        hand.pause(Duration::from_secs(1)).await;
    }
    hand.draw()?;
    let mut frames = Vec::new();
    for _ in 0..100 {
        frames.push(hand.whole_frame()?);
    }
    say("a whole frame", frames);

    let mut frames = Vec::new();
    for at in 0..360_u32 {
        let by = if at / 60 % 2 == 0 { -900. } else { 900. };
        let begun = Watch::start();
        hand.scroll_at(100., 400., by)?;
        hand.draw()?;
        frames.push(begun.elapsed());
        hand.pause(Duration::from_millis(1)).await;
    }
    say("it scrolls by 37 rows, and the frame", frames);

    for (what, keys) in [
        ("the next row, and the frame", ["down", "down"]),
        ("the last row and the first one", ["end", "home"]),
    ] {
        let mut times = Vec::new();
        for key in keys.into_iter().cycle().take(200) {
            let begun = Watch::start();
            hand.key(key)?;
            hand.draw()?;
            times.push(begun.elapsed());
            hand.pause(Duration::from_millis(1)).await;
        }
        say(what, times);
    }

    for key in ["home", "down"] {
        hand.key(key)?;
    }
    let mut times = Vec::new();
    for key in ["left", "right"].into_iter().cycle().take(200) {
        let begun = Watch::start();
        hand.key(key)?;
        hand.draw()?;
        times.push(begun.elapsed());
        hand.pause(Duration::from_millis(1)).await;
    }
    say("a schema folds or unfolds, and the frame", times);

    // Everything is read again while somebody scrolls.
    let catalogs = hand.desk.read_with(&hand.cx, |desk, _| {
        let source = desk.workspace().sources().next().cloned();
        source.map(|source| (desk.runtime().catalogs().clone(), source))
    });
    let (catalogs, source) = catalogs.ok_or("there is no source")?;
    let (mut work, mut frames) = (Vec::new(), Vec::new());
    let mut due = Instant::now();
    for at in 0..300_u32 {
        if at % 30 == 0 {
            catalogs.read_all_again(&source);
        }
        due += Duration::from_millis(16);
        let pause = Watch::start();
        hand.pause(due.saturating_duration_since(Instant::now()))
            .await;
        work.push(pause.worked());
        let begun = Watch::start();
        hand.scroll_at(100., 400., if at / 60 % 2 == 0 { -90. } else { 90. })?;
        hand.draw()?;
        frames.push(begun.elapsed());
        due = due.max(Instant::now());
    }
    say("the wheel while it is read again, and the frame", frames);
    say("what the thread does between two of these", work);

    let (mut keys, mut work, mut frames) = (Vec::new(), Vec::new(), Vec::new());
    for letter in "orders 12".split_inclusive(|_| true).cycle().take(90) {
        let begun = Watch::start();
        hand.key(if letter == " " { "space" } else { letter })?;
        hand.draw()?;
        keys.push(begun.elapsed());
        for _ in 0..6 {
            let pause = Watch::start();
            hand.pause(Duration::from_millis(10)).await;
            work.push(pause.worked());
            let begun = Watch::start();
            hand.draw()?;
            frames.push(begun.elapsed());
        }
        if letter == "2" {
            hand.key(SELECT_ALL)?;
            hand.key("backspace")?;
        }
    }
    say("a letter in the filter, and the frame", keys);
    say("a frame while it searches and finds", frames);
    say("what the thread does between two of these", work);
    Ok(())
}

/// On the first line, with the statements below it, and then with a comment that opens there and closes again.
async fn typing(hand: &mut Hand) -> Outcome<()> {
    let statement = "SELECT o.id, o.status, count(*)\nFROM orders o\nWHERE o.status = 'paid' -- chưa giao\n  AND \
        o.total > 1000\nGROUP BY o.id;\n";
    hand.write(statement.repeat(10_000))?;
    hand.key(FIRST_LINE)?;
    hand.draw()?;
    hand.pause(Duration::from_millis(500)).await;
    for (what, keys) in [
        ("a key in 50,000 lines, and its frame", ["x", "backspace"]),
        (
            "the same, and it opens a comment or closes it",
            ["*", "backspace"],
        ),
        ("the same, with 60 tabs", ["x", "backspace"]),
    ] {
        match what {
            _ if keys[0] == "*" => hand.key("/")?,
            "the same, with 60 tabs" => {
                hand.key("backspace")?;
                for _ in 1..60 {
                    hand.key(NEW_TAB)?;
                }
                // From the last one to the first.
                hand.key("ctrl-tab")?;
                hand.draw()?;
                hand.pause(Duration::from_millis(500)).await;
            }
            _ => {}
        }
        let mut times = Vec::new();
        for key in keys.into_iter().cycle().take(200) {
            let begun = Instant::now();
            hand.key(key)?;
            hand.draw()?;
            times.push(begun.elapsed());
            hand.pause(Duration::from_millis(33)).await;
        }
        say(what, times);
    }
    Ok(())
}

async fn arriving(hand: &mut Hand, statement: &'static str, rows: u64) -> Outcome<()> {
    let started = Instant::now();
    hand.run(statement, RunLimits::MOST_ROWS)?;
    let (mut keys, mut waits) = (Vec::new(), Vec::new());
    let mut due = Instant::now();
    while hand.rows() < rows {
        due += Duration::from_millis(33);
        hand.pause(due.saturating_duration_since(Instant::now()))
            .await;
        let begun = Instant::now();
        waits.push(begun.duration_since(due));
        hand.key("x")?;
        hand.draw()?;
        keys.push(begun.elapsed());
        due = due.max(Instant::now());
    }
    println!(
        "\n{rows} rows of {statement} columns in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    say("a key waits for its turn while they arrive", waits);
    say("a key and the frame with it", keys);
    hand.pause(Duration::from_millis(500)).await;
    Ok(())
}

async fn scrolling(hand: &mut Hand) -> Outcome<()> {
    hand.key("f6")?;
    hand.key(LAST_ROW)?;
    hand.draw()?;
    for (how, x, y) in [("still", 0., 0.), ("down", 0., 60.), ("sideways", -45., 0.)] {
        let mut frames = Vec::new();
        for at in 0..360_u32 {
            // To and fro, because at the end nothing moves any more.
            let by = if at / 60 % 2 == 0 { 1. } else { -1. };
            hand.scroll(x * by, y * by)?;
            let begun = Instant::now();
            hand.draw()?;
            frames.push(begun.elapsed());
            hand.pause(Duration::from_millis(1)).await;
        }
        say(
            &format!("a frame near the last row, {how}"),
            frames.split_off(60),
        );
    }
    hand.key("f6")
}

/// With rows on both sides and 60 tabs, which is more than most people have.
async fn resizing(hand: &mut Hand) -> Outcome<()> {
    while hand.tabs() < 60 {
        hand.key(NEW_TAB)?;
    }
    hand.resize(1_800., 1_000.).await?;
    hand.run_here("50", 10_000)?;
    while hand.works() {
        hand.pause(Duration::from_millis(5)).await;
    }
    hand.whole_frames("a frame with one side, drawn anew")
        .await?;
    // The same rows here and there.
    for other_side in [OTHER_SIDE, TO_OTHER_SIDE] {
        hand.key(other_side)?;
        hand.draw()?;
    }
    for _ in 0..2 {
        hand.run_here("50", 10_000)?;
        while hand.works() {
            hand.pause(Duration::from_millis(5)).await;
        }
        hand.key(OTHER_SIDE)?;
        hand.draw()?;
    }
    hand.whole_frames("the same with two sides").await?;

    for (what, from, to) in [
        ("the edge of the sidebar moves", 256., 220.),
        ("the divider moves", 1_028., 1_100.),
    ] {
        let (mut moves, mut frames) = (Vec::new(), Vec::new());
        hand.button(true, from + 2.)?;
        for at in 0..300_u16 {
            let way = f32::from(at % 100) / 50.;
            let way = if way > 1. { 2. - way } else { way };
            let begun = Instant::now();
            hand.pull(from + (to - from) * way)?;
            moves.push(begun.elapsed());
            hand.draw()?;
            frames.push(begun.elapsed());
            hand.pause(Duration::from_millis(1)).await;
        }
        hand.button(false, from)?;
        say(&format!("{what}, without the frame"), moves);
        say("the same with the frame", frames);
    }

    let mut frames = Vec::new();
    for at in 0..60_u16 {
        hand.resize(1_500. + 4. * f32::from(at), 1_000.).await?;
        frames.push(hand.whole_frame()?);
    }
    say("the window gets wider", frames);
    Ok(())
}

async fn desk(shell: &Entity<Shell>, cx: &mut AsyncApp) -> Outcome<Entity<Desk>> {
    for _ in 0..1_000 {
        if let Some(desk) = shell.read_with(cx, |shell, _| shell.desk().cloned()) {
            return Ok(desk);
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
    }
    Err("the window stays without content".into())
}

/// Does what a person does.
struct Hand {
    window: AnyWindowHandle,
    desk: Entity<Desk>,
    cx: AsyncApp,
}

impl Hand {
    fn with<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> Outcome<R> {
        Ok(self
            .window
            .update(&mut self.cx, |_, window, cx| act(window, cx))?)
    }

    fn draw(&mut self) -> Outcome<()> {
        self.with(|window, cx| window.draw(cx).clear(cx))
    }

    fn key(&mut self, key: &'static str) -> Outcome<()> {
        let key = Keystroke::parse(key)?;
        self.with(|window, cx| window.dispatch_keystroke(key, cx))?;
        Ok(())
    }

    /// On the line that somebody pulls, half way down.
    fn button(&mut self, down: bool, x: f32) -> Outcome<()> {
        let (button, position) = (MouseButton::Left, point(px(x), px(500.)));
        let modifiers = Modifiers::default();
        self.with(|window, cx| {
            let event = match down {
                true => PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }),
                false => PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count: 1,
                }),
            };
            window.dispatch_event(event, cx);
        })
    }

    fn pull(&mut self, x: f32) -> Outcome<()> {
        self.with(|window, cx| {
            let event = MouseMoveEvent {
                position: point(px(x), px(500.)),
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            };
            window.dispatch_event(PlatformInput::MouseMove(event), cx);
        })
    }

    /// As after a change of the size, when nothing of the last frame can be used.
    fn whole_frame(&mut self) -> Outcome<Duration> {
        let begun = Watch::start();
        self.with(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        Ok(begun.elapsed())
    }

    async fn whole_frames(&mut self, what: &str) -> Outcome<()> {
        let mut frames = Vec::new();
        for _ in 0..100 {
            frames.push(self.whole_frame()?);
            self.pause(Duration::from_millis(1)).await;
        }
        say(what, frames);
        Ok(())
    }

    /// Until the system has done it.
    async fn resize(&mut self, width: f32, height: f32) -> Outcome<()> {
        let wanted = size(px(width), px(height));
        self.with(|window, _| window.resize(wanted))?;
        for _ in 0..200 {
            if self.with(|window, _| window.viewport_size() == wanted)? {
                return Ok(());
            }
            self.pause(Duration::from_millis(5)).await;
        }
        Err("the window does not get the size. Is the display large enough?".into())
    }

    fn tabs(&self) -> usize {
        self.desk
            .read_with(&self.cx, |desk, _| desk.workspace().tabs().len())
    }

    fn works(&self) -> bool {
        self.desk.read_with(&self.cx, |desk, _| {
            let workspace = desk.workspace();
            let mut runs = workspace.tabs().iter().filter_map(|tab| tab.run);
            runs.any(|run| {
                let run = workspace.run(run);
                // At the limit it waits for somebody who wants more.
                let rests =
                    |state: &_| matches!(state, RunState::Paused { .. } | RunState::Finished(_));
                run.is_some_and(|run| !rests(&run.state))
            })
        })
    }

    fn scroll(&mut self, x: f32, y: f32) -> Outcome<()> {
        self.wheel((800., 700.), (x, y))
    }

    fn scroll_at(&mut self, x: f32, y: f32, down: f32) -> Outcome<()> {
        self.wheel((x, y), (0., down))
    }

    fn wheel(&mut self, at: (f32, f32), by: (f32, f32)) -> Outcome<()> {
        self.with(|window, cx| {
            let event = ScrollEvent {
                position: point(px(at.0), px(at.1)),
                delta: ScrollDelta::Pixels(point(px(by.0), px(by.1))),
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::Scroll(event), cx);
        })
    }

    fn write(&mut self, text: String) -> Outcome<()> {
        let desk = self.desk.clone();
        self.with(|_, cx| {
            desk.update(cx, |desk, cx| {
                let tab = desk.workspace().tabs().first().ok_or("there is no tab")?;
                let command = Command::EditTab {
                    tab: tab.id,
                    base_revision: tab.revision,
                    edits: vec![TextEdit {
                        range: TextRange::new(0, tab.text.len()),
                        text: text.into(),
                    }],
                };
                let sent = desk.send(command, cx);
                sent.map(|_| ())
                    .map_err(|refused| format!("{refused:?}").into())
            })
        })?
    }

    /// Types this over the whole text and runs it, with more rows than the button asks for.
    fn run(&mut self, statement: &'static str, most: u64) -> Outcome<()> {
        let first = |workspace: &Workspace| workspace.tabs().first().map(|tab| tab.id);
        self.run_in(first, statement, most)
    }

    /// The same where the keyboard is.
    fn run_here(&mut self, statement: &'static str, most: u64) -> Outcome<()> {
        let here = |workspace: &Workspace| {
            let layout = workspace.layout();
            layout.on_top(layout.focused)
        };
        self.run_in(here, statement, most)
    }

    fn run_in(
        &mut self,
        tab: impl FnOnce(&Workspace) -> Option<TabId>,
        statement: &'static str,
        most: u64,
    ) -> Outcome<()> {
        self.key(SELECT_ALL)?;
        for letter in statement.split_inclusive(|_| true) {
            self.key(letter)?;
        }
        let desk = self.desk.clone();
        self.with(|_, cx| {
            desk.update(cx, |desk, cx| {
                let tab = tab(desk.workspace()).and_then(|tab| desk.workspace().tab(tab));
                let (tab, revision) = tab
                    .map(|tab| (tab.id, tab.revision))
                    .ok_or("there is no tab")?;
                let command = Command::RunTab {
                    tab,
                    revision,
                    target: RunTarget::All,
                    limits: RunLimits::rows(most),
                    reason: None,
                };
                let sent = desk.send(command, cx);
                sent.map(|_| ())
                    .map_err(|refused| format!("{refused:?}").into())
            })
        })?
    }

    fn rows(&self) -> u64 {
        self.desk.read_with(&self.cx, |desk, _| {
            let workspace = desk.workspace();
            let run = workspace.tabs().first().and_then(|tab| tab.run);
            run.and_then(|run| workspace.run(run))
                .map_or(0, |run| run.tally.rows)
        })
    }

    /// Lets the app work in the meantime, so never zero.
    async fn pause(&self, time: Duration) {
        self.cx.background_executor().timer(time).await;
    }
}

/// The time of this thread. What it waits for a core that others have is left out, or a busy machine would be measured
/// and not Tandem. Only Linux counts that.
struct Watch {
    begun: Instant,
    worked: Duration,
    waited: Duration,
}

impl Watch {
    fn start() -> Self {
        // The system brings the first number up to date when a thread gives its core away.
        std::thread::yield_now();
        let begun = Instant::now();
        // After the clock here and before it in `elapsed`, so that no wait is left out that was not in the time.
        let (worked, waited) = Self::counted();
        Self {
            begun,
            worked,
            waited,
        }
    }

    /// How long this thread has had a core and how long it has waited for one.
    fn counted() -> (Duration, Duration) {
        let counted = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
        let mut numbers = counted.split(' ').map(|number| {
            let number = number.parse().unwrap_or_default();
            Duration::from_nanos(number)
        });
        let mut next = || numbers.next().unwrap_or_default();
        (next(), next())
    }

    fn elapsed(&self) -> Duration {
        let waited = Self::counted().1.saturating_sub(self.waited);
        self.begun.elapsed().saturating_sub(waited)
    }

    fn worked(&self) -> Duration {
        std::thread::yield_now();
        Self::counted().0.saturating_sub(self.worked)
    }
}

fn say(what: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    let at = |part: usize| {
        let at = (times.len() * part / 100).min(times.len().saturating_sub(1));
        times.get(at).copied().unwrap_or_default().as_secs_f64() * 1e3
    };
    println!(
        "{:>6.1} {:>6.1} {:>6.1} ms  {what}, {} times",
        at(50),
        at(95),
        at(100),
        times.len(),
    );
}

fn source() -> Source {
    Source {
        id: SourceId::new(1),
        name: "orders-dev".into(),
        environment: Environment::Development,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "localhost".into(),
            port: 5432,
            database: "orders".into(),
            role: "tester".into(),
            schema: None,
            tls: TlsMode::at_first("localhost"),
            authority: None,
        }),
        password: PasswordState::NotGiven,
        group: None,
    }
}
