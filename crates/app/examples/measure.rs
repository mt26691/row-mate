//! How long the grid takes: a frame while somebody scrolls, a key while a million rows arrive, and the first rows. And
//! how long a key takes in a text of 50,000 lines.
//!
//! ```bash
//! cargo run --release -p tandem-app --example measure
//! ```
//!
//! It needs a display, and prints the median, the 95th percentile and the longest time. A frame is built as the window
//! does it, without the time that the graphics card takes for it, and without the wait for the next refresh of the
//! screen.

#[path = "../tests/ui/support/store.rs"]
#[expect(dead_code, reason = "nothing goes wrong in here")]
mod store;

use arrow::array::StringArray;
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Entity, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent, Window, point, px,
};
use std::{
    cell::RefCell,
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
    Command, Environment, PasswordState, PostgresConfig, RunLimits, RunTarget, Source,
    SourceConfig, SourceId, TextEdit, TextRange, TlsMode,
};
use tandem_runtime::{ColumnKind, Ids, Parts, Runtime, Workers};
use tandem_testkit::{FakeConnector, Script, column, records, script};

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
    // The only source in the sidebar, which opens a tab.
    hand.click(70., 90.)?;
    hand.pause(Duration::from_millis(300)).await;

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

    fn click(&mut self, x: f32, y: f32) -> Outcome<()> {
        let (button, position) = (MouseButton::Left, point(px(x), px(y)));
        let modifiers = Modifiers::default();
        self.with(|window, cx| {
            let down = MouseDownEvent {
                button,
                position,
                modifiers,
                click_count: 1,
                first_mouse: false,
            };
            window.dispatch_event(PlatformInput::MouseDown(down), cx);
            let up = MouseUpEvent {
                button,
                position,
                modifiers,
                click_count: 1,
            };
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
        })
    }

    fn scroll(&mut self, x: f32, y: f32) -> Outcome<()> {
        self.with(|window, cx| {
            let event = ScrollEvent {
                position: point(px(800.), px(700.)),
                delta: ScrollDelta::Pixels(point(px(x), px(y))),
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
        self.key(SELECT_ALL)?;
        for letter in statement.split_inclusive(|_| true) {
            self.key(letter)?;
        }
        let desk = self.desk.clone();
        self.with(|_, cx| {
            desk.update(cx, |desk, cx| {
                let tab = desk.workspace().tabs().first();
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
