//! Plays an agent that calls. Nothing of it is real: no port is open.

use gpui_kit::{App, Entity};
use std::time::{Duration, SystemTime};
use tandem_app::desk::Desk;
use tandem_core::{Caller, Command, Event};

#[derive(Clone, Copy)]
pub enum Who {
    TheAgent,
    Stranger,
}

impl Who {
    pub fn asked_for(asked: &impl Fn(&str) -> bool) -> Option<Self> {
        match (asked("calls"), asked("stranger")) {
            (true, _) => Some(Self::TheAgent),
            (_, true) => Some(Self::Stranger),
            (false, false) => None,
        }
    }
}

/// Three seconds after an agent was connected, somebody calls.
pub fn follow(who: Who, desk: &Entity<Desk>, cx: &mut App) {
    let call = move |desk: Entity<Desk>, event: &Event, cx: &mut App| {
        if *event != Event::AgentsChanged {
            return;
        }
        let waiting: Vec<_> = desk.read(cx).workspace().clients().cloned().collect();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            desk.update(cx, |desk, cx| {
                for client in waiting {
                    let workspace = desk.workspace();
                    let now = workspace.client(client.id);
                    if now.is_none_or(|now| now.token != client.token) {
                        // There is a new token, and it has a call of its own.
                        continue;
                    }
                    let at = SystemTime::now().into();
                    let caller = match who {
                        Who::TheAgent if !workspace.has_called(client.id) => Caller::Client {
                            id: client.id,
                            token: client.token,
                            at,
                        },
                        Who::Stranger if workspace.strangers().is_none() => {
                            Caller::Strangers { times: 1, at }
                        }
                        _ => continue,
                    };
                    // Refused if the human has done something about it in this moment.
                    let _ = desk.hear(Command::ClientSeen(caller), cx);
                }
            });
        })
        .detach();
    };
    cx.subscribe(desk, call).detach();
}
