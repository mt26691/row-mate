//! What agents can do with a source, as a part of its menu.

use crate::{
    masks::Known,
    parts::menu::{foot, heading, line, with_end},
    schema::Tree,
    strings::{agents as text, masks::in_menu},
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Window,
    assets::IconName,
    component::{Icon, Sizable, Size, menu::PopupMenuItem},
    div,
    prelude::FluentBuilder,
    px,
};
use tandem_core::{AgentMode, AgentsState, Command, SourceId, StoreError};

impl Tree {
    /// Nothing while no agent can ever come. Otherwise a person would have to understand words about something that they do
    /// not have.
    pub(super) fn agents_part(&self, source: SourceId, cx: &Context<Self>) -> Vec<PopupMenuItem> {
        let desk = self.desk.read(cx);
        let workspace = desk.workspace();
        let mode = workspace.agent_mode(source);
        let can_come = desk.for_agents().is_some() || workspace.clients().next().is_some();
        if !can_come && mode == AgentMode::Off {
            return Vec::new();
        }
        let mut items = vec![heading(text::IN_MENU)];
        if workspace.agents_state() == AgentsState::Stopped(StoreError::NotReadable) {
            let (what, then) = text::not_readable();
            items.push(foot(what));
            items.push(foot(then));
            return items;
        }

        let this = cx.weak_entity();
        let item =
            |item: PopupMenuItem, act: fn(&mut Self, SourceId, &mut Window, &mut Context<Self>)| {
                let this = this.clone();
                item.on_click(move |_, window, cx| {
                    // Otherwise the window is going.
                    let _ = this.update(cx, |tree, cx| act(tree, source, window, cx));
                })
            };
        items.push(item(
            choice(AgentMode::Off, mode),
            |tree, source, window, cx| tree.set_mode(source, AgentMode::Off, window, cx),
        ));
        items.push(item(
            choice(AgentMode::Draft, mode),
            |tree, source, window, cx| tree.set_mode(source, AgentMode::Draft, window, cx),
        ));
        let shares = workspace.policy(source).shares_work;
        // Each does what the person has seen in front of it, also if that has changed since.
        let hide: fn(&mut Self, SourceId, &mut Window, &mut Context<Self>) = match shares {
            true => |tree, source, _, cx| tree.share(source, false, cx),
            false => |tree, source, _, cx| tree.share(source, true, cx),
        };
        items.push(item(
            hide_work(!shares).disabled(mode == AgentMode::Off),
            hide,
        ));
        // Hiding does not reach these, so it is said beside it.
        let mut tabs = workspace.tabs().iter();
        if tabs.any(|tab| tab.source == source && tab.opened_by.is_some()) {
            items.push(foot(text::THEIR_TABS));
        }
        let known = Known::of(source, workspace);
        let masked = known.masked();
        let end = masked.map(|masked| in_menu(masked.len(), known.new_tables()));
        items.push(item(
            with_end(text::SHOW_MASKED, end),
            |tree, source, window, cx| {
                tree.tabs
                    .update(cx, |tabs, cx| tabs.show_masked(source, window, cx));
            },
        ));
        items
    }

    fn set_mode(
        &mut self,
        source: SourceId,
        mode: AgentMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let back = Some(self.focus.clone());
        self.tabs.update(cx, |tabs, cx| {
            tabs.set_agent_mode(source, mode, back, window, cx);
        });
    }

    fn share(&mut self, source: SourceId, shares_work: bool, cx: &mut Context<Self>) {
        let command = Command::SetSharing {
            source,
            shares_work,
        };
        // Refused only if the source goes.
        let _ = self.desk.update(cx, |desk, cx| desk.send(command, cx));
    }
}

/// The sign in front of an entry is drawn here. The one of the kit would make the menu open with this entry as if somebody
/// had gone there, and would move all others to the right.
fn choice(of: AgentMode, now: AgentMode) -> PopupMenuItem {
    let (name, means) = text::mode(of);
    let is_on = of == now;
    let says = match is_on {
        true => text::is(&format!("{name}. {means}"), text::CHOSEN),
        false => format!("{name}. {means}"),
    };
    PopupMenuItem::element(move |_, cx| {
        let palette = theme::palette(cx);
        line()
            .child(radio(is_on, palette))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(palette.text_2)
                    .child(means),
            )
    })
    .accessibility_label(says)
}

fn hide_work(is_on: bool) -> PopupMenuItem {
    let says = format!("{}, {}", text::HIDE_WORK, text::LEAVES_SCHEMA);
    let says = match is_on {
        true => text::is(&says, text::ON),
        false => says,
    };
    PopupMenuItem::element(move |_, cx: &mut App| {
        let palette = theme::palette(cx);
        line()
            .child(tick(is_on, palette))
            .child(div().flex_1().min_w_0().truncate().child(text::HIDE_WORK))
            .child(
                div()
                    .text_size(tokens::size::META)
                    .text_color(palette.text_3)
                    .child(text::LEAVES_SCHEMA),
            )
    })
    .accessibility_label(SharedString::from(says))
}

fn sign(is_on: bool, palette: &Palette) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(14.))
        .border_1()
        .border_color(match is_on {
            true => palette.human,
            false => palette.line_strong,
        })
}

fn radio(is_on: bool, palette: &Palette) -> AnyElement {
    let dot = is_on.then(|| div().size(px(6.)).rounded_full().bg(palette.human));
    sign(is_on, palette)
        .rounded_full()
        .children(dot)
        .into_any_element()
}

fn tick(is_on: bool, palette: &Palette) -> AnyElement {
    let sign = sign(is_on, palette).rounded(px(3.));
    sign.when(is_on, |sign| {
        let check = Icon::new(IconName::Check).with_size(Size::Size(px(10.)));
        sign.bg(palette.human)
            .child(check.text_color(palette.on_human))
    })
    .into_any_element()
}
