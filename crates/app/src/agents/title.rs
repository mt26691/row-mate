//! How agents are, at the right of the title bar. It is a button and leads to where one is connected.

use super::seen;
use crate::{
    desk::Desk,
    errors::foreign,
    strings::{agents as text, tabs::ago_in_words},
    tabs::{Tabs, ago},
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    Context, Div, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled,
    Subscription, Task, Window,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        h_flex,
    },
    div, px,
};
use std::time::{Duration, SystemTime};
use tandem_core::{AgentsState, Client, Event, Timestamp};

/// How often it looks whether the words about a call still hold.
const SLOWLY: Duration = Duration::from_secs(30);

pub(crate) struct Title {
    desk: Entity<Desk>,
    tabs: Entity<Tabs>,
    /// Nobody knows what was called before.
    started: Timestamp,
    /// While there is a time in it.
    clock: Option<Task<()>>,
    _changes: Subscription,
}

/// What it says now.
struct Says {
    /// An agent of this name, and then what is so.
    agent: Option<String>,
    what: String,
    /// Nobody has to know it at once.
    is_quiet: bool,
}

impl Title {
    pub fn new(desk: Entity<Desk>, tabs: Entity<Tabs>, cx: &mut Context<Self>) -> Self {
        let changes = cx.subscribe(&desk, |title: &mut Self, _, event, cx| {
            if matches!(
                event,
                // The mode of a source is a change of the source.
                Event::AgentsChanged | Event::SourceChanged(_) | Event::SourceRemoved(_)
            ) {
                title.follow(cx);
                cx.notify();
            }
        });
        Self {
            desk,
            tabs,
            started: SystemTime::now().into(),
            clock: None,
            _changes: changes,
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let mut clients = workspace.clients();
        let has_time = clients.any(|client| workspace.last_call(client.id).is_some());
        if !has_time {
            self.clock = None;
        } else if self.clock.is_none() {
            self.clock = Some(cx.spawn(async move |title, cx| {
                loop {
                    cx.background_executor().timer(SLOWLY).await;
                    if title.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    /// `None` as long as no agent could ever call.
    fn says(&self, cx: &Context<Self>) -> Option<Says> {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        let clients: Vec<_> = workspace.clients().collect();
        if clients.is_empty() && desk.for_agents().is_none() {
            return None;
        }
        let all = |what: &str| {
            Some(Says {
                agent: None,
                what: what.to_owned(),
                is_quiet: false,
            })
        };
        match workspace.agents_state() {
            AgentsState::Stopped(_) => return all(text::STOPPED),
            AgentsState::Paused => return all(text::PAUSED),
            AgentsState::Allowed if desk.for_agents().is_none() => {
                return all(text::CANNOT_CONNECT);
            }
            AgentsState::Allowed => {}
        }
        // The one that called last, and before any call the one that was connected last.
        let last = clients
            .iter()
            .max_by_key(|client| (workspace.last_call(client.id), client.token_since));
        let Some(last) = last else {
            return Some(Says {
                agent: None,
                what: text::NONE.into(),
                is_quiet: true,
            });
        };
        let mut what = self.about(last, cx);
        if clients.len() > 1 {
            what.push_str(&text::of_agents(clients.len()));
        }
        Some(Says {
            agent: Some(foreign::name(&last.name)),
            what,
            is_quiet: false,
        })
    }

    fn about(&self, client: &Client, cx: &Context<Self>) -> String {
        let workspace = self.desk.read(cx).workspace();
        let call = workspace.last_call(client.id);
        let is_new = client.token_since >= self.started;
        match call {
            None if is_new => text::NO_CALL_YET.into(),
            _ if seen(workspace).next().is_none() => text::SEES_NOTHING.into(),
            None => text::NO_CALL_SINCE.into(),
            Some(call) => text::last_call(&ago_in_words(ago(call))),
        }
    }
}

/// An agent is square, and a person round.
fn mark(name: &str, palette: &Palette) -> Option<Div> {
    let first = name.chars().next()?.to_uppercase().to_string();
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(15.))
        .rounded(px(2.))
        .bg(palette.agent)
        .text_color(palette.on_agent)
        .text_size(px(9.))
        .font_weight(FontWeight::SEMIBOLD);
    Some(mark.child(first))
}

impl Render for Title {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let place = div().flex_none();
        let Some(says) = self.says(cx) else {
            return place;
        };
        let whole = match &says.agent {
            Some(agent) => format!("{agent} {}", says.what),
            None => says.what.clone(),
        };
        let what = div().child(SharedString::from(says.what));
        let words = h_flex().gap(px(4.)).text_size(tokens::size::BODY);
        let words = match &says.agent {
            Some(agent) => words
                .child(
                    div()
                        .max_w(px(240.))
                        .truncate()
                        .text_color(palette.text)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(agent.clone()),
                )
                .child(what.text_color(palette.text_2)),
            None if says.is_quiet => words.child(what.text_color(palette.text_2)),
            None => words.child(
                what.text_color(palette.text)
                    .font_weight(FontWeight::SEMIBOLD),
            ),
        };
        let mark = says.agent.as_deref().and_then(|agent| mark(agent, palette));
        let open = Button::new("agents-state")
            .ghost()
            .small()
            .px(px(8.))
            .accessibility_label(whole)
            .tooltip(text::CONNECT)
            .child(h_flex().gap(px(6.)).children(mark).child(words))
            .on_click(cx.listener(|title, _, window, cx| {
                let tabs = title.tabs.clone();
                tabs.update(cx, |tabs, cx| tabs.connect_agent(window, cx));
            }));
        place.child(open)
    }
}
